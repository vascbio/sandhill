//! A page's results stay with their own chunks, in the daemon's own
//! journal, whatever is typed, run, saved and closed in between
//! (`docs/design/quarto-page-plan.md`, phase 2).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use proptest::prelude::*;
use sandhill_daemon::blobs::BlobStore;
use sandhill_daemon::journal::{Journal, NewRun, SessionRecord};
use sandhill_daemon::{outputs, sidecar};
use sandhill_proto::{CellOutputs, CellRef, ChunkPart, DELETED_CHUNK, SessionStatus};
use serde_json::json;

use super::chunks::{self, Chunk, Grave};
use super::stored::{Closed, Shown, Stored, Written, aside};
use crate::workbench::RunView;

/// A chunk in the text: which one it is, and its code now.
#[derive(Clone, Debug, PartialEq)]
struct Typed {
    name: usize,
    labelled: bool,
    code: String,
}

/// The chunk that made `outputs`.
fn made_by(outputs: &[serde_json::Value]) -> usize {
    let name = outputs[0]["data"]["text/plain"].as_str();
    name.and_then(|name| name.parse().ok()).unwrap()
}

fn text(chunks: &[Typed]) -> String {
    let mut text = String::from("---\ntitle: QC\n---\n\n");
    for chunk in chunks {
        let label = chunk.labelled.then(|| format!(" qc-{}", chunk.name));
        let label = label.unwrap_or_default();
        text.push_str(&format!(
            "```{{r{label}}}\n{}\n```\n\nText.\n\n",
            chunk.code
        ));
    }
    text
}

#[derive(Clone, Debug)]
enum Step {
    Insert(prop::sample::Index, bool),
    Edit(prop::sample::Index),
    Delete(prop::sample::Index),
    Move(prop::sample::Index, prop::sample::Index),
    Undo,
    /// All of it, or only its first line.
    Run(prop::sample::Index, bool),
    Clear(prop::sample::Index),
    Save,
    /// Closed as saved, or its changes discarded; and opened again.
    Close {
        save: bool,
    },
    /// Sandhill ended without closing it.
    Ended,
}

fn step() -> impl Strategy<Value = Step> {
    let at = any::<prop::sample::Index>;
    prop_oneof![
        3 => (at(), any::<bool>()).prop_map(|(at, labelled)| Step::Insert(at, labelled)),
        1 => at().prop_map(Step::Edit),
        2 => at().prop_map(Step::Delete),
        1 => (at(), at()).prop_map(|(from, to)| Step::Move(from, to)),
        2 => Just(Step::Undo),
        4 => (at(), any::<bool>()).prop_map(|(at, whole)| Step::Run(at, whole)),
        1 => at().prop_map(Step::Clear),
        2 => Just(Step::Save),
        2 => any::<bool>().prop_map(|save| Step::Close { save }),
        1 => Just(Step::Ended),
    ]
}

struct Page<'a> {
    journal: &'a Journal,
    file: String,
    typed: Vec<Typed>,
    undo: Vec<Vec<Typed>>,
    saved: Vec<Typed>,
    chunks: Vec<Chunk>,
    graves: Vec<Grave>,
    results: HashMap<String, RunView>,
    stored: Stored,
    next: usize,
    runs: usize,
    /// The code of each chunk's latest run, by its name.
    ran: HashMap<usize, String>,
}

impl Page<'_> {
    fn known(&mut self) -> (&mut Stored, Shown<'_>) {
        let shown = Shown {
            chunks: &self.chunks,
            graves: &self.graves,
            results: &self.results,
        };
        (&mut self.stored, shown)
    }

    /// As `Page::reread` and `Workbench::rename_cells`.
    fn typed(&mut self, now: Vec<Typed>) {
        self.typed = now;
        let found = chunks::read(&text(&self.typed));
        let next = &mut self.next;
        let fresh = || {
            *next += 1;
            *next as u64
        };
        let graves = std::mem::take(&mut self.graves);
        let none = HashMap::new();
        let again = chunks::read_again(&self.chunks, graves, &found, &none, fresh, aside);
        let renames: HashMap<&str, &str> = (again.renames.iter())
            .map(|(old, new)| (&**old, &**new))
            .collect();
        let has = |id: &str| self.results.contains_key(id);
        self.stored.rename(&renames, has);
        let results = std::mem::take(&mut self.results).into_iter();
        self.results = results
            .map(|(id, run)| match renames.get(&*id) {
                Some(new) => ((*new).to_owned(), run),
                None => (id, run),
            })
            .collect();
        self.chunks = chunks::keyed(&found, &again.keys);
        self.graves = again.graves;
    }

    fn change(&mut self, now: Vec<Typed>) {
        self.undo.push(self.typed.clone());
        self.typed(now);
    }

    fn told(&self, closed: Closed) {
        sidecar::move_outputs(self.journal, &self.file, &closed.moves, None).unwrap();
        sidecar::let_go_outputs(self.journal, &self.file, &closed.let_go).unwrap();
    }

    fn settle(&mut self) {
        let (stored, shown) = self.known();
        let moves = stored.settle_page(&shown);
        sidecar::move_outputs(self.journal, &self.file, &moves, None).unwrap();
    }

    /// Closed as saved, and opened again.
    fn close_and_open(&mut self) {
        let (stored, shown) = self.known();
        let closed = stored.close(&shown, false);
        self.told(closed);
        self.open();
    }

    /// The chunks whose results the daemon keeps set aside.
    fn set_aside(&self) -> HashSet<usize> {
        let kept = outputs::file_outputs(self.journal, &self.file).unwrap();
        let aside = |cell: &&CellOutputs| cell.cell_id.starts_with(DELETED_CHUNK);
        let aside = kept.cells.iter().filter(aside);
        aside.map(|cell| made_by(&cell.outputs)).collect()
    }

    fn save(&mut self) {
        let written = Written::new(&text(&self.typed), &self.chunks);
        let (stored, shown) = self.known();
        let (moves, saved) = stored.saved(&shown, &written).unwrap();
        sidecar::move_outputs(self.journal, &self.file, &moves, Some(&saved)).unwrap();
        self.saved = self.typed.clone();
    }

    fn run(&mut self, at: usize, whole: bool) {
        self.settle();
        let id = self.chunks[at].id.clone();
        let Typed { name, code, .. } = self.typed[at].clone();
        self.stored.ran(&id);
        self.runs += 1;
        let run = format!("{}-{}", self.file, self.runs);
        let source = (self.journal.blobs())
            .put(text(&self.typed).as_bytes())
            .unwrap();
        let cell = CellRef {
            file: self.file.clone(),
            cell_id: id.clone(),
        };
        let part = (!whole).then(|| ChunkPart {
            lines: (0, 0),
            code: code.clone(),
        });
        let new = NewRun {
            cell: Some(&cell),
            quarto_source: Some(&source),
            part: part.as_ref(),
            ..NewRun::default()
        };
        let sent = match whole {
            true => &*code,
            false => code.lines().next().unwrap(),
        };
        let shows = json!({"data": {"text/plain": name.to_string()}, "metadata": {}});
        let journal = self.journal;
        journal.insert_run(&run, "s", &run, sent, new).unwrap();
        journal
            .append("s", Some(&run), "display_data", shows)
            .unwrap();
        journal.finish_run(&run, "ok", Some(1)).unwrap();
        sidecar::record_run(journal, &run).unwrap();
        let view = RunView {
            outputs: vec![json!({"data": {"text/plain": name.to_string()}})],
            ..RunView::default()
        };
        self.results.insert(id, view);
        self.ran.insert(name, code);
    }

    fn clear(&mut self, at: usize) {
        self.settle();
        let id = self.chunks[at].id.clone();
        let in_use: HashSet<String> = self.chunks.iter().map(|c| c.id.clone()).collect();
        let ids = self.stored.clear_ids(std::slice::from_ref(&id), &in_use);
        self.stored.cleared(std::slice::from_ref(&id));
        sidecar::clear_outputs(self.journal, &self.file, &ids).unwrap();
        self.results.remove(&id);
        self.ran.remove(&self.typed[at].name);
    }

    fn open(&mut self) {
        self.typed = self.saved.clone();
        self.undo.clear();
        let text = text(&self.typed);
        let found = chunks::read(&text);
        let saved = outputs::file_outputs(self.journal, &self.file).unwrap();
        let ties = chunks::tie_saved(&text, &found, &saved.cells, &saved.quarto_sources);
        self.stored = Stored::opened(&found, &saved.cells, &ties, true);
        let shown = ties.runs.iter().zip(&found);
        self.results = shown
            .filter_map(|(run, chunk)| {
                let view = RunView {
                    outputs: saved.cells[(*run)?].outputs.clone(),
                    ..RunView::default()
                };
                Some((chunk.cell_id.clone(), view))
            })
            .collect();
        let keys: Vec<u64> = (1..)
            .map(|key| (self.next + key) as u64)
            .take(found.len())
            .collect();
        self.next += found.len();
        self.graves = Vec::new();
        self.chunks = chunks::keyed(&found, &keys);
        self.stored.read_anew(&self.chunks, false);
    }

    /// The chunks that show a result, which is each one's own.
    fn shows(&self) -> Result<HashSet<usize>, TestCaseError> {
        let mut shows = HashSet::new();
        for (typed, chunk) in self.typed.iter().zip(&self.chunks) {
            if let Some(run) = self.results.get(&chunk.id) {
                prop_assert_eq!(made_by(&run.outputs), typed.name);
                shows.insert(typed.name);
            }
        }
        Ok(shows)
    }

    fn step(&mut self, step: &Step) -> Result<(), TestCaseError> {
        let mut now = self.typed.clone();
        let some = !now.is_empty();
        match step {
            Step::Insert(at, labelled) => {
                self.next += 1;
                let name = self.next;
                let code = format!("TP53_{name} <- {name}\nplot(TP53_{name})");
                let labelled = *labelled;
                let chunk = Typed {
                    name,
                    labelled,
                    code,
                };
                now.insert(at.index(now.len() + 1), chunk);
                self.change(now);
            }
            Step::Edit(at) if some => {
                self.next += 1;
                let chunk = &mut now[at.index(self.typed.len())];
                chunk.code = format!("GAPDH_{0} <- {0}\nhist(GAPDH_{0})", self.next);
                self.change(now);
            }
            Step::Delete(at) if some => {
                now.remove(at.index(now.len()));
                self.change(now);
            }
            Step::Move(from, to) if some => {
                let chunk = now.remove(from.index(now.len()));
                now.insert(to.index(now.len() + 1), chunk);
                self.change(now);
            }
            Step::Undo => {
                if let Some(before) = self.undo.pop() {
                    self.typed(before);
                }
            }
            Step::Run(at, whole) if some => self.run(at.index(now.len()), *whole),
            Step::Clear(at) if some => self.clear(at.index(now.len())),
            Step::Save => self.save(),
            Step::Close { save: true } => {
                self.save();
                let before = self.shows()?;
                let deleted: HashSet<usize> = (self.graves.iter())
                    .filter_map(|grave| Some(made_by(&self.results.get(&grave.id)?.outputs)))
                    .filter(|name| !before.contains(name))
                    .collect();
                self.close_and_open();
                prop_assert_eq!(self.shows()?, before.clone());
                let left = self.set_aside();
                prop_assert!(left.is_disjoint(&deleted), "{left:?} of {deleted:?} kept");
                // One that was only in another's way goes at the next close,
                // once an opening has looked for its chunk.
                self.close_and_open();
                prop_assert_eq!(self.shows()?, before);
                prop_assert_eq!(self.set_aside(), HashSet::new());
                // One gone from the text is let go, also if typed again.
                let typed: HashSet<usize> = self.typed.iter().map(|c| c.name).collect();
                self.ran.retain(|name, _| typed.contains(name));
            }
            Step::Close { save: false } | Step::Ended => {
                if matches!(step, Step::Close { .. }) {
                    let discarded = self.typed != self.saved;
                    let (stored, shown) = self.known();
                    let closed = stored.close(&shown, discarded);
                    self.told(closed);
                    if !discarded {
                        let typed: HashSet<usize> = self.typed.iter().map(|c| c.name).collect();
                        self.ran.retain(|name, _| typed.contains(name));
                    }
                }
                self.open();
                // Each chunk as it last ran shows what that made.
                let shows = self.shows()?;
                for chunk in &self.typed {
                    if self.ran.get(&chunk.name) == Some(&chunk.code) {
                        prop_assert!(shows.contains(&chunk.name), "{} lost", chunk.name);
                    }
                }
            }
            _ => {}
        }
        self.shows()?;
        Ok(())
    }
}

fn journal(dir: &std::path::Path) -> Journal {
    let store = BlobStore::new(dir.join("store"));
    let journal = Journal::open(&dir.join("journal.sqlite"), store).unwrap();
    let session = SessionRecord {
        id: "s".into(),
        kernel: "ir".into(),
        language: "R".into(),
        cwd: "/".into(),
        connection_file: "/kernel.json".into(),
        client_session: "c".into(),
        pid: None,
        interrupt_mode: "signal".into(),
        status: SessionStatus::Running,
        created_ms: 0,
        ended_ms: None,
        project: None,
        language_version: None,
    };
    journal.insert_session(&session).unwrap();
    journal
}

/// A document with no chunks yet, open.
fn opened<'a>(journal: &'a Journal, file: &Path) -> Page<'a> {
    let mut page = Page {
        journal,
        file: file.to_string_lossy().into_owned(),
        typed: Vec::new(),
        undo: Vec::new(),
        saved: Vec::new(),
        chunks: Vec::new(),
        graves: Vec::new(),
        results: HashMap::new(),
        stored: Stored::default(),
        next: 0,
        runs: 0,
        ran: HashMap::new(),
    };
    page.open();
    page
}

/// What the property below found: Sandhill ended with a chunk run above the
/// first and not saved. Its result is where the first one's belongs. That
/// one shows, takes its place back, and the other goes at the second close.
#[test]
fn a_result_in_anothers_way_goes_once_its_chunk_was_looked_for() {
    let dir = tempfile::tempdir().unwrap();
    let journal = journal(dir.path());
    let mut page = opened(&journal, &dir.path().join("counts.qmd"));
    let chunk = |name: usize| Typed {
        name,
        labelled: false,
        code: format!("TP53_{name}\nplot(TP53_{name})"),
    };
    page.change(vec![chunk(1)]);
    page.save();
    page.run(0, false);
    page.change(vec![chunk(2), chunk(1)]);
    page.run(0, false);
    // Ended, and opened again.
    page.open();
    let first = HashSet::from([1]);
    assert_eq!(page.shows().unwrap(), first);
    page.save();
    page.close_and_open();
    assert_eq!(page.shows().unwrap(), first);
    assert_eq!(page.set_aside(), HashSet::from([2]));
    page.close_and_open();
    assert_eq!(page.shows().unwrap(), first);
    assert_eq!(page.set_aside(), HashSet::new());
}

#[test]
fn a_result_is_never_shown_under_another_chunk() {
    let dir = tempfile::tempdir().unwrap();
    let journal = journal(dir.path());
    let pages = RefCell::new(0);
    proptest!(|(steps in prop::collection::vec(step(), 1..24))| {
        *pages.borrow_mut() += 1;
        let file = dir.path().join(format!("counts-{}.qmd", pages.borrow()));
        let mut page = opened(&journal, &file);
        for step in &steps {
            page.step(step)?;
        }
    });
}
