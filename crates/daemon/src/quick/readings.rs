//! Which tables `steps.R` has read, so that it names each reading once
//! (Juanjose, 2026-12-23): every opening of a project reads its tables
//! again, and each time added the same lines. A reading is named again when
//! what is read has changed: another file, new contents, other options, or
//! a step that put something else in the table's place.
//!
//! The script stays whole: before a step's line, a table that the step
//! names is in the script as R had it. What is known is kept beside the
//! script; once the script was changed by hand or by an older Sandhill, its
//! tables are not known any more, and the readings are named once more.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use anyhow::Result;
use sandhill_proto::{GUIDED_RECORD, GeneIds, QuickRequest, QuickResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{record, run};
use crate::files::write_atomic;
use crate::projects::settings;

pub(crate) const FILE: &str = ".sandhill/steps-tables.json";
const NAME: &str = "steps-tables.json";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Readings {
    /// `steps.R` as it was then, by its digest.
    steps: String,
    tables: BTreeMap<String, Table>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Table {
    /// What R has under the table's name.
    now: Reading,
    /// What the script has there, when that is known.
    script: Option<Reading>,
}

/// How a table came to be what it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Reading {
    load: QuickRequest,
    held: Vec<Held>,
    /// Gene symbols added to it since, in order.
    symbols: Vec<QuickRequest>,
}

/// A file as it was read.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Held {
    file: String,
    digest: String,
    /// With the same two, it isn't read through again.
    size: u64,
    changed_ns: i128,
}

impl PartialEq for Held {
    fn eq(&self, other: &Self) -> bool {
        self.file == other.file && self.digest == other.digest
    }
}

impl Table {
    /// Whether the script needs nothing more to have the table as it is
    /// now, whose symbols may still be on their way.
    fn covered(&self) -> bool {
        let now = &self.now;
        self.script.as_ref().is_some_and(|there| {
            there.load == now.load
                && there.held == now.held
                && there.symbols.starts_with(&now.symbols)
        })
    }

    fn the_same(&self) -> bool {
        self.script.as_ref() == Some(&self.now)
    }

    fn written(&mut self) {
        self.script = Some(self.now.clone());
    }
}

impl Reading {
    fn lines(&self) -> Result<String> {
        let requests = std::iter::once(&self.load).chain(&self.symbols);
        requests
            .map(|request| Ok(run::recorded_line(request)? + "\n"))
            .collect()
    }
}

impl Readings {
    /// What is known of the script in `root`.
    pub(crate) fn of(root: &Path) -> Self {
        let known = || -> Result<Self> {
            let mut known: Self = serde_json::from_slice(&fs::read(root.join(FILE))?)?;
            if known.steps != steps(root)? {
                known.tables.values_mut().for_each(|t| t.script = None);
            }
            Ok(known)
        };
        known().unwrap_or_default()
    }

    /// The script's lines for `step`, which R has just done with `result`:
    /// its `own`, under `note`, without a reading that is there already.
    pub(crate) fn lines(
        &mut self,
        root: &Path,
        step: &QuickRequest,
        result: &QuickResult,
        own: Option<String>,
        note: Option<&str>,
    ) -> Result<Option<String>> {
        let Some(own) = own else {
            return Ok(None);
        };
        // The note stands above the step that follows.
        let there = || note.map(|note| format!("# {note}\n"));
        match step {
            QuickRequest::Load { name, .. } | QuickRequest::LoadGeoCounts { name, .. } => {
                let before = self.tables.get(name);
                let Some(now) = reading(root, step, result, before) else {
                    self.tables.remove(name);
                    return Ok(Some(own));
                };
                let script = self.tables.remove(name).and_then(|table| table.script);
                let mut table = Table { now, script };
                let covered = table.covered();
                if !covered {
                    table.written();
                }
                self.tables.insert(name.clone(), table);
                Ok(if covered { there() } else { Some(own) })
            }
            QuickRequest::Symbols { table, output, .. } => {
                let Some(known) = self.tables.get_mut(table) else {
                    return Ok(Some(own));
                };
                let mut symbols = step.clone();
                if let QuickRequest::Symbols { output: made, .. } = &mut symbols {
                    let column = || result.facts["column"].as_str().map(str::to_owned);
                    *made = output.clone().or_else(column);
                }
                let same = known.the_same();
                known.now.symbols.push(symbols);
                if known.covered() {
                    return Ok(there());
                }
                known.written();
                if same {
                    return Ok(Some(own));
                }
                Ok(Some(there().unwrap_or_default() + &known.now.lines()?))
            }
            _ => {
                let asked = serde_json::to_value(step)?;
                let mut lines = String::new();
                for (name, table) in &mut self.tables {
                    if !table.the_same() && names(&asked, name) {
                        lines.push_str(&table.now.lines()?);
                        table.written();
                    }
                }
                self.tables.retain(|name, _| !makes(&asked, result, name));
                Ok(Some(lines + &own))
            }
        }
    }

    /// Kept beside the script as it is now. Without it the readings are
    /// only named once more.
    pub(crate) fn save(&self, root: &Path) {
        let saved = || -> Result<()> {
            let mut known = self.clone();
            known.steps = steps(root)?;
            let bytes = serde_json::to_vec(&known)?;
            let file = root.join(FILE);
            if fs::read(&file).is_ok_and(|there| there == bytes) {
                return Ok(());
            }
            write_atomic(&file, &bytes)?;
            if root.join(GUIDED_RECORD).is_file() {
                settings::ignore(root, NAME)?;
            }
            Ok(())
        };
        if let Err(err) = saved() {
            tracing::warn!("the tables that steps.R reads were not noted: {err:#}");
        }
    }
}

fn steps(root: &Path) -> Result<String> {
    match fs::read(root.join("steps.R")) {
        Ok(script) => Ok(record::digest(&script)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(err) => Err(err.into()),
    }
}

/// `load` as it was read, `None` when its files can't be read now.
fn reading(
    root: &Path,
    load: &QuickRequest,
    result: &QuickResult,
    before: Option<&Table>,
) -> Option<Reading> {
    let mut load = load.clone();
    let mut symbols = Vec::new();
    let files = match &mut load {
        QuickRequest::Load { file, .. } => vec![file.clone()],
        QuickRequest::LoadGeoCounts {
            file,
            annotation,
            name,
            fallback_organism,
        } => {
            // The first reading adds the symbols itself; the later ones are
            // followed by a request for them.
            if let Some(organism) = fallback_organism.take()
                && result.facts["package"].is_string()
            {
                symbols.push(symbols_with(name, organism, result)?);
            }
            std::iter::once(file.clone())
                .chain(annotation.clone())
                .collect()
        }
        _ => return None,
    };
    let known = before.map(|table| &table.now.held[..]).unwrap_or_default();
    let held = files.into_iter().map(|file| held(root, file, known));
    Some(Reading {
        load,
        held: held.collect::<Option<_>>()?,
        symbols,
    })
}

/// What a GEO table's first reading did with its gene IDs.
fn symbols_with(table: &str, organism: String, result: &QuickResult) -> Option<QuickRequest> {
    let columns = &result.table.as_ref()?.columns;
    let (column, ids) = columns.iter().find_map(|column| match &*column.name {
        "GeneID" => Some((column.name.clone(), GeneIds::Entrez)),
        "EnsemblID" => Some((column.name.clone(), GeneIds::Ensembl)),
        _ => None,
    })?;
    Some(QuickRequest::Symbols {
        table: table.to_owned(),
        column,
        ids,
        organism,
        output: result.facts["column"].as_str().map(str::to_owned),
    })
}

fn held(root: &Path, file: String, known: &[Held]) -> Option<Held> {
    let path = root.join(&file);
    let about = fs::metadata(&path).ok()?;
    let size = about.len();
    let changed_ns = i128::from(about.mtime()) * 1_000_000_000 + i128::from(about.mtime_nsec());
    let same = known
        .iter()
        .find(|held| held.file == file && held.size == size && held.changed_ns == changed_ns);
    let digest = match same {
        Some(held) => held.digest.clone(),
        None => record::digest(&fs::read(&path).ok()?),
    };
    Some(Held {
        file,
        digest,
        size,
        changed_ns,
    })
}

/// Whether `asked` says `name` anywhere.
fn names(asked: &Value, name: &str) -> bool {
    match asked {
        Value::String(text) => text == name,
        Value::Array(list) => list.iter().any(|value| names(value, name)),
        Value::Object(map) => map.values().any(|value| names(value, name)),
        _ => false,
    }
}

/// Whether a step put something of its own under `name`.
fn makes(asked: &Value, result: &QuickResult, name: &str) -> bool {
    let tables = result.table.iter().chain(&result.tables);
    let output = |asked: &Value| {
        ["output", "object", "tables"]
            .iter()
            .any(|key| names(&asked[key], name))
    };
    tables.into_iter().any(|table| table.name == name)
        || output(asked)
        || output(&asked["settings"])
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sandhill_proto::QuickPlot;
    use serde_json::json;

    use super::super::answer::{Adds, Whose};
    use super::*;

    const GUIDE: Whose = Whose {
        guide: true,
        python: false,
        python_sheet: false,
        proposed: true,
    };

    fn request(value: Value) -> QuickRequest {
        serde_json::from_value(value).unwrap()
    }

    fn load(table: &str) -> QuickRequest {
        request(json!({"action": "load", "file": format!("{table}.csv"), "name": table}))
    }

    fn symbols(table: &str, organism: &str, output: Option<&str>) -> QuickRequest {
        let mut asked = json!({
            "action": "symbols", "table": table, "column": "gene", "ids": "ensembl",
            "organism": organism,
        });
        if let Some(output) = output {
            asked["output"] = json!(output);
        }
        request(asked)
    }

    fn plot(table: &str, output: Option<&str>) -> QuickRequest {
        request(json!({
            "action": "plot", "plot": QuickPlot::TopGenes, "table": table,
            "settings": sandhill_proto::QuickSettings::default(), "output": output,
        }))
    }

    /// What R's answer to `asked` leaves in `steps.R`.
    fn done(root: &Path, asked: &QuickRequest, facts: Value) {
        let mut result = QuickResult {
            facts,
            ..QuickResult::default()
        };
        let adds = Adds::of(root, asked, GUIDE, &mut result, None, 0).unwrap();
        adds.unwrap().write(root).unwrap();
    }

    fn script(root: &Path) -> Vec<QuickRequest> {
        let text = fs::read_to_string(root.join("steps.R")).unwrap_or_default();
        let lines = text.lines().filter_map(|line| {
            let json = line.strip_prefix("sandhill_quick(jsonlite::fromJSON('")?;
            json.strip_suffix("', simplifyVector = FALSE))")
        });
        lines
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[test]
    fn a_reading_is_named_once_until_what_is_read_changes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("counts.csv"), "gene,a\nENSG1,1\n").unwrap();
        let open = |root: &Path, organism: &str| {
            done(root, &load("counts"), json!({}));
            done(
                root,
                &symbols("counts", organism, Some("gene_symbol")),
                json!({}),
            );
        };
        // Added by hand the first time, under a name that R chose.
        done(root, &load("counts"), json!({}));
        done(
            root,
            &symbols("counts", "human", None),
            json!({"column": "gene_symbol"}),
        );
        assert_eq!(script(root).len(), 2);
        open(root, "human");
        open(root, "human");
        assert_eq!(script(root).len(), 2, "opened twice more");
        done(root, &plot("counts", None), json!({}));
        assert_eq!(script(root).len(), 3);
        open(root, "human");
        assert_eq!(script(root).len(), 3);

        // Written again as it was, then with other numbers.
        fs::write(root.join("counts.csv"), "gene,a\nENSG1,1\n").unwrap();
        open(root, "human");
        assert_eq!(script(root).len(), 3);
        fs::write(root.join("counts.csv"), "gene,a\nENSG1,2\n").unwrap();
        open(root, "human");
        assert_eq!(script(root).len(), 5);
        // Another organism's symbols: on the table as its file has it.
        open(root, "mouse");
        let all = script(root);
        assert_eq!(
            all[5..],
            [
                load("counts"),
                symbols("counts", "mouse", Some("gene_symbol"))
            ]
        );

        // Its symbols taken out: said before the step that goes without.
        done(root, &load("counts"), json!({}));
        assert_eq!(script(root).len(), 7);
        done(root, &plot("counts", None), json!({}));
        assert_eq!(script(root)[7..], [load("counts"), plot("counts", None)]);

        // A script that somebody changed is one not known, also between
        // the opening and the step.
        let mut text = fs::read_to_string(root.join("steps.R")).unwrap();
        text.push_str("counts <- counts[1:10, ]\n");
        fs::write(root.join("steps.R"), &text).unwrap();
        done(root, &load("counts"), json!({}));
        assert_eq!(script(root).len(), 10);
        let now = fs::read_to_string(root.join("steps.R")).unwrap();
        assert!(now.starts_with(&text), "what was there stays");
        done(root, &load("counts"), json!({}));
        assert_eq!(script(root).len(), 10);
        fs::write(root.join("steps.R"), now + "# mine\n").unwrap();
        done(root, &plot("counts", None), json!({}));
        assert_eq!(script(root)[10..], [load("counts"), plot("counts", None)]);
    }

    /// A GEO table's first reading finds the symbols itself; the later ones
    /// ask for them.
    #[test]
    fn a_geo_tables_two_ways_of_reading_are_one() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("counts.tsv"), "GeneID\tGSM1\n1\t5\n").unwrap();
        let geo = |organism: Option<&str>| {
            request(json!({
                "action": "load_geo_counts", "file": "counts.tsv", "name": "counts",
                "fallback_organism": organism,
            }))
        };
        let table = json!({"name": "counts", "file": "counts.tsv", "rows": 1, "columns": [
            {"name": "gene_symbol", "kind": "text", "missing": 0, "distinct": 1},
            {"name": "GeneID", "kind": "text", "missing": 0, "distinct": 1},
        ], "recognition": {"kind": "counts"}});
        let mut result = QuickResult {
            table: serde_json::from_value(table).unwrap(),
            facts: json!({"column": "gene_symbol", "package": "org.Hs.eg.db"}),
            ..QuickResult::default()
        };
        let adds = Adds::of(root, &geo(Some("human")), GUIDE, &mut result, None, 0);
        adds.unwrap().unwrap().write(root).unwrap();
        for _ in 0..2 {
            done(root, &geo(None), json!({}));
            let again = request(json!({
                "action": "symbols", "table": "counts", "column": "GeneID", "ids": "entrez",
                "organism": "human", "output": "gene_symbol",
            }));
            done(root, &again, json!({}));
        }
        assert_eq!(script(root), [geo(Some("human"))]);
    }

    /// The note of an agent's step stands though its table was read before.
    #[test]
    fn a_note_stands_above_the_step() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("counts.csv"), "gene,a\nENSG1,1\n").unwrap();
        done(root, &load("counts"), json!({}));
        let before = fs::read_to_string(root.join("steps.R")).unwrap();
        let author =
            serde_json::from_value(json!({"agent": "Codex", "conversation": "1"})).unwrap();
        let mut result = QuickResult::default();
        let adds = Adds::of(root, &load("counts"), GUIDE, &mut result, Some(&author), 0);
        adds.unwrap().unwrap().write(root).unwrap();
        done(root, &plot("counts", None), json!({}));
        let text = fs::read_to_string(root.join("steps.R")).unwrap();
        let added: Vec<&str> = text.strip_prefix(&before).unwrap().lines().collect();
        assert_eq!(added.len(), 2, "{text}");
        assert!(added[0].starts_with("# ") && added[0].contains("Codex"));
        assert!(added[1].contains(r#""action":"plot""#));
    }

    /// What happens in a project, table by table.
    #[derive(Clone, Copy, Debug)]
    enum Happens {
        Load(usize),
        Symbols(usize, bool),
        Step(usize),
        /// A step that puts its result under a table's name.
        Makes(usize, usize),
        Rewritten(usize, u8),
        /// The script is changed by hand.
        Edited,
    }

    fn happens() -> impl Strategy<Value = Happens> {
        prop_oneof![
            4 => (0..2usize).prop_map(Happens::Load),
            3 => (0..2usize, any::<bool>()).prop_map(|(t, human)| Happens::Symbols(t, human)),
            3 => (0..2usize).prop_map(Happens::Step),
            1 => (0..2usize, 0..2usize).prop_map(|(t, made)| Happens::Makes(t, made)),
            1 => (0..2usize, 0..3u8).prop_map(|(t, held)| Happens::Rewritten(t, held)),
            1 => Just(Happens::Edited),
        ]
    }

    /// How the tables came to be, as R that runs `asked` has them.
    fn runs(tables: &mut BTreeMap<String, Vec<String>>, asked: &QuickRequest) {
        match asked {
            QuickRequest::Load { name, .. } => {
                tables.insert(name.clone(), vec!["read".into()]);
            }
            QuickRequest::Symbols {
                table, organism, ..
            } => {
                // One column, whose last writer counts.
                let made = tables.get_mut(table).unwrap();
                made.truncate(1);
                made.push(organism.clone());
            }
            QuickRequest::Plot {
                table,
                output: Some(output),
                ..
            } => {
                let from = tables[table].join(" ");
                tables.insert(output.clone(), vec![format!("made of {from}")]);
            }
            _ => {}
        }
    }

    proptest! {
        /// Whatever happens, the script run from the top has every step
        /// work on the tables that R had, and opening a project again adds
        /// nothing.
        #[test]
        fn the_script_reads_what_r_had(all in proptest::collection::vec(happens(), 1..24)) {
            const TABLES: [&str; 2] = ["counts", "samples"];
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            for table in TABLES {
                fs::write(root.join(format!("{table}.csv")), "0").unwrap();
                done(root, &load(table), json!({}));
            }
            let mut in_r = BTreeMap::new();
            TABLES.iter().for_each(|table| runs(&mut in_r, &load(table)));
            let mut worked_on = Vec::new();
            for one in all {
                let asked = match one {
                    Happens::Load(t) => load(TABLES[t]),
                    Happens::Symbols(t, human) => {
                        let organism = if human { "human" } else { "mouse" };
                        symbols(TABLES[t], organism, Some("gene_symbol"))
                    }
                    Happens::Step(t) => plot(TABLES[t], None),
                    Happens::Makes(t, made) => plot(TABLES[t], Some(TABLES[made])),
                    Happens::Rewritten(t, held) => {
                        fs::write(root.join(format!("{}.csv", TABLES[t])), held.to_string()).unwrap();
                        continue;
                    }
                    Happens::Edited => {
                        let mut text = fs::read_to_string(root.join("steps.R")).unwrap();
                        text.push_str("# mine\n");
                        fs::write(root.join("steps.R"), text).unwrap();
                        continue;
                    }
                };
                if let QuickRequest::Plot { table, .. } = &asked {
                    worked_on.push(in_r[table].clone());
                }
                runs(&mut in_r, &asked);
                done(root, &asked, json!({}));
            }
            let mut again: BTreeMap<String, Vec<String>> = BTreeMap::new();
            let mut found = Vec::new();
            for asked in script(root) {
                if let QuickRequest::Plot { table, .. } = &asked {
                    found.push(again[table].clone());
                }
                runs(&mut again, &asked);
            }
            prop_assert_eq!(found, worked_on);

            // Opened, and opened once more.
            for table in TABLES {
                done(root, &load(table), json!({}));
            }
            let opened = script(root).len();
            for table in TABLES {
                done(root, &load(table), json!({}));
            }
            prop_assert_eq!(script(root).len(), opened);
        }
    }
}
