//! Saved outputs for Quarto and R Markdown files.
//!
//! A `.qmd` has no place for outputs, so they are kept next to it:
//!
//! ```text
//! analysis.qmd
//! .analysis.qmd.out/
//!   index.json      cell id -> code, status and nbformat outputs
//!   blobs/<sha256>  plots, other large results, and saved document text
//! ```
//!
//! The daemon updates the sidecar whenever a run from such a file finishes,
//! so the outputs on disk are current even if no app was connected.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result};
use sandhill_proto::{BLOB_KEY, ChunkPart};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::blobs::BlobStore;
use crate::journal::{CellRun, Journal};

mod moves;
mod renames;

pub use moves::{let_go_outputs, move_outputs};
pub use renames::{opened, rename};

pub const FORMAT_VERSION: u32 = 1;

/// Serializes read-modify-write cycles; runs from an R and a Python session
/// can finish at the same moment for the same file.
static WRITE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Index {
    pub sandhill_outputs: u32,
    pub document: String,
    pub cells: BTreeMap<String, SavedCell>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SavedCell {
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quarto_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quarto_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<ChunkPart>,
    pub language: String,
    pub kernel: String,
    pub run: String,
    pub started_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_count: Option<u64>,
    pub outputs: Vec<Value>,
}

/// Whether outputs for `document` are kept in a sidecar.
pub fn applies_to(document: &Path) -> bool {
    document
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("qmd") || e.eq_ignore_ascii_case("rmd"))
}

pub fn dir_for(document: &Path) -> Option<PathBuf> {
    let name = document.file_name()?.to_string_lossy();
    Some(document.parent()?.join(format!(".{name}.out")))
}

/// Where the sidecar of `document` keeps the blob `hash`, if it is a valid hash.
pub fn blob_path(document: &Path, hash: &str) -> Option<PathBuf> {
    if !is_blob_hash(hash) {
        return None;
    }
    Some(dir_for(document)?.join("blobs").join(hash))
}

fn is_blob_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The Quarto document a run is from: its text in the editor, and which
/// lines of its chunk's code the run sends, when not all of them.
#[derive(Debug, Default)]
pub struct QuartoRun {
    pub text: Option<String>,
    pub lines: Option<(u32, u32)>,
}

/// What a run's document says of it.
pub(crate) struct ChunkSource {
    /// The blob that keeps the document's text.
    pub text: String,
    /// The chunk's whole code, when the run sends only some lines.
    pub part: Option<ChunkPart>,
    /// The size its plots are asked to have (`qmd::figure_size`).
    pub figure: Option<crate::qmd::Asked>,
}

/// Capture the source before the kernel starts. Use the editor's unsaved
/// text when supplied, or the file for a run requested directly from the
/// daemon. The ID and code must agree before this text can identify the
/// run. `session` is where it is about to run.
pub(crate) fn source_for_run(
    journal: &Journal,
    session: &str,
    cell: &sandhill_proto::CellRef,
    code: &str,
    document: Option<QuartoRun>,
) -> Option<ChunkSource> {
    let path = Path::new(&cell.file);
    if !path.is_absolute() || !applies_to(path) {
        return None;
    }
    let QuartoRun { text, lines } = document.unwrap_or_default();
    let text = text.or_else(|| std::fs::read_to_string(path).ok())?;
    let end = ['\n', '\r'];
    let chunks = crate::qmd::parse_chunks(&text);
    let chunk = chunks.iter().find(|c| c.cell_id == cell.cell_id)?;
    let whole = chunk.code.trim_end_matches(end);
    let part = if whole == code.trim_end_matches(end) {
        None
    } else {
        let lines = lines.filter(|lines| holds(whole, *lines, code))?;
        let code = whole.to_owned();
        Some(ChunkPart { lines, code })
    };
    // Sizes for all plots that knitr was given there.
    let set = journal.code_with(session, &cell.file, "opts_chunk");
    let set = set.unwrap_or_else(|err| {
        tracing::warn!(file = %path.display(), "could not look for figure sizes: {err}");
        Vec::new()
    });
    match journal.blobs().put(text.as_bytes()) {
        Ok(hash) => Some(ChunkSource {
            text: hash,
            part,
            figure: crate::qmd::figure_size(&text, chunk, &set),
        }),
        Err(err) => {
            tracing::warn!(file = %path.display(), "could not keep Quarto source: {err}");
            None
        }
    }
}

/// Whether lines `first` to `last` of `chunk` hold `code`, which can be a
/// selection inside them, or have lost its indentation.
fn holds(chunk: &str, (first, last): (u32, u32), code: &str) -> bool {
    let squashed = |text: &str| -> String { text.split_whitespace().collect() };
    let count = (last.saturating_sub(first) as usize).saturating_add(1);
    let lines: Vec<&str> = chunk.lines().skip(first as usize).take(count).collect();
    first <= last && lines.len() == count && squashed(&lines.join("\n")).contains(&squashed(code))
}

/// Writes the outputs of a finished run into its document's sidecar.
/// Does nothing for runs that didn't come from a Quarto or R Markdown cell.
pub fn record_run(journal: &Journal, run_id: &str) -> Result<()> {
    // Its chunk can have another id since it started (`move_outputs`), and
    // its document another name (`rename`): neither changes from here on.
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(run) = journal.cell_run(run_id)? else {
        return Ok(());
    };
    let document = PathBuf::from(&run.cell_file);
    if !document.is_absolute() || !applies_to(&document) {
        return Ok(());
    }
    // Writes for runs of one cell can finish out of order; only the cell's
    // most recent run belongs in the sidecar.
    let latest = journal
        .latest_cell_runs(&run.cell_file)?
        .into_iter()
        .any(|r| r.run_id == run.run_id);
    if !latest {
        return Ok(());
    }
    let outputs = crate::outputs::run_outputs(journal, run_id, i64::MAX)?;
    record(journal.blobs(), &document, &run, outputs)
}

fn record(store: &BlobStore, document: &Path, run: &CellRun, outputs: Vec<Value>) -> Result<()> {
    let dir = dir_for(document).context("document has no directory")?;
    let index_path = dir.join("index.json");
    let mut index = load_index(&index_path)?.unwrap_or_default();
    let previous_blobs = referenced_blobs(&index);
    index.sandhill_outputs = FORMAT_VERSION;
    index.document = document
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    // A run replaces the result for its own id. Different chunks can run
    // identical code and produce different results.
    index.cells.insert(
        run.cell_id.clone(),
        SavedCell {
            code: run.code.clone(),
            quarto_source: run.quarto_source.clone(),
            quarto_id: run.quarto_id.clone(),
            part: run.part.clone(),
            language: run.language.clone(),
            kernel: run.kernel.clone(),
            run: run.run_id.clone(),
            started_ms: run.started_ms,
            finished_ms: run.finished_ms,
            status: run.status.clone(),
            execution_count: run.execution_count,
            outputs,
        },
    );
    write_index(store, &dir, &index, &previous_blobs)
}

/// Clears Quarto and R Markdown outputs in both stores. Hold the sidecar
/// lock until the journal is cleared so a finishing run cannot restore them.
pub fn clear_outputs(journal: &Journal, file: &str, cell_ids: &[String]) -> Result<usize> {
    let document = Path::new(file);
    let lock = applies_to(document).then(|| WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner()));
    if lock.is_some()
        && let Some(dir) = dir_for(document)
        && let Some(mut index) = read_index(&dir.join("index.json"))
    {
        let before = index.cells.len();
        let previous_blobs = referenced_blobs(&index);
        for id in cell_ids {
            index.cells.remove(id);
        }
        if index.cells.len() != before {
            write_index(journal.blobs(), &dir, &index, &previous_blobs)?;
        }
    }
    Ok(journal.clear_cell_outputs(file, cell_ids)?)
}

fn write_index(
    store: &BlobStore,
    dir: &Path,
    index: &Index,
    previous_blobs: &BTreeSet<String>,
) -> Result<()> {
    let referenced = referenced_blobs(index);
    let blobs_dir = dir.join("blobs");
    std::fs::create_dir_all(&blobs_dir)
        .with_context(|| format!("cannot create {}", blobs_dir.display()))?;
    for hash in &referenced {
        let target = blobs_dir.join(hash);
        if !target.exists()
            && let Ok(bytes) = store.get(hash)
        {
            crate::files::write_atomic(&target, &bytes)?;
        }
    }
    let mut text = serde_json::to_string_pretty(index)?;
    text.push('\n');
    crate::files::write_atomic(&dir.join("index.json"), text.as_bytes())?;

    // The old index needed these blobs until the new one was installed.
    // Leave any file the old index could not account for alone.
    for hash in previous_blobs.difference(&referenced) {
        let _ = std::fs::remove_file(blobs_dir.join(hash));
    }
    Ok(())
}

pub fn read_index(path: &Path) -> Option<Index> {
    match load_index(path) {
        Ok(index) => index,
        Err(err) => {
            tracing::warn!("{err:#}");
            None
        }
    }
}

fn load_index(path: &Path) -> Result<Option<Index>> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err).with_context(|| format!("cannot read {}", path.display())),
    };
    let index: Index =
        serde_json::from_str(&text).with_context(|| format!("cannot parse {}", path.display()))?;
    anyhow::ensure!(
        index.sandhill_outputs == FORMAT_VERSION,
        "unsupported results format {} in {}",
        index.sandhill_outputs,
        path.display()
    );
    Ok(Some(index))
}

fn referenced_blobs(index: &Index) -> BTreeSet<String> {
    index
        .cells
        .values()
        .flat_map(|cell| &cell.outputs)
        .filter_map(|o| o["data"].as_object())
        .flat_map(|data| data.values())
        .filter_map(|v| v[BLOB_KEY].as_str())
        .chain(
            index
                .cells
                .values()
                .filter_map(|c| c.quarto_source.as_deref()),
        )
        .filter(|hash| is_blob_hash(hash))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::SessionRecord;
    use sandhill_proto::{CellRef, SessionStatus, skips};
    use serde_json::json;

    pub(super) struct Setup {
        pub(super) dir: tempfile::TempDir,
        pub(super) journal: Journal,
        pub(super) doc: PathBuf,
    }

    pub(super) fn setup() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let journal = Journal::open(
            &dir.path().join("j.sqlite"),
            BlobStore::new(dir.path().join("store")),
        )
        .unwrap();
        journal
            .insert_session(&SessionRecord {
                id: "s".into(),
                kernel: "ir".into(),
                language: "R".into(),
                cwd: "/".into(),
                connection_file: "/k.json".into(),
                client_session: "c".into(),
                pid: None,
                interrupt_mode: "signal".into(),
                status: SessionStatus::Running,
                created_ms: 0,
                ended_ms: None,
                project: None,
                language_version: None,
            })
            .unwrap();
        let doc = dir.path().join("analysis.qmd");
        Setup { dir, journal, doc }
    }

    pub(super) fn finish_run(s: &Setup, run_id: &str, cell_id: &str, code: &str, png: &str) {
        let cell = CellRef {
            file: s.doc.to_string_lossy().into_owned(),
            cell_id: cell_id.into(),
        };
        let msg_id = format!("m-{run_id}");
        s.journal
            .insert_run(
                run_id,
                "s",
                &msg_id,
                code,
                crate::journal::NewRun {
                    cell: Some(&cell),
                    ..Default::default()
                },
            )
            .unwrap();
        s.journal
            .append(
                "s",
                Some(run_id),
                "display_data",
                json!({"data": {"image/png": png, "text/plain": "plot"}, "metadata": {}}),
            )
            .unwrap();
        s.journal.finish_run(run_id, "ok", Some(1)).unwrap();
    }

    pub(super) fn run(s: &Setup, run_id: &str, cell_id: &str, code: &str, png: &str) {
        finish_run(s, run_id, cell_id, code, png);
        record_run(&s.journal, run_id).unwrap();
    }

    fn index(s: &Setup) -> Index {
        read_index(&dir_for(&s.doc).unwrap().join("index.json")).unwrap()
    }

    fn saved_plot(s: &Setup, cell_id: &str) -> PathBuf {
        let index = index(s);
        let hash = index.cells[cell_id].outputs[0]["data"]["image/png"][BLOB_KEY]
            .as_str()
            .unwrap();
        blob_path(&s.doc, hash).unwrap()
    }

    #[test]
    fn outputs_and_their_blobs_are_saved_next_to_the_document() {
        let s = setup();
        run(&s, "r1", "setup", "plot(1)", "AAAA");
        let index = index(&s);
        assert_eq!(index.document, "analysis.qmd");
        let cell = &index.cells["setup"];
        assert_eq!(cell.code, "plot(1)");
        assert_eq!(cell.status.as_deref(), Some("ok"));
        let hash = cell.outputs[0]["data"]["image/png"][BLOB_KEY]
            .as_str()
            .unwrap();
        let saved = std::fs::read(blob_path(&s.doc, hash).unwrap()).unwrap();
        assert_eq!(saved, b"AAAA");
    }

    #[test]
    fn replaced_plots_are_pruned() {
        let s = setup();
        run(&s, "r1", "setup", "plot(1)", "AAAA");
        run(&s, "r2", "setup", "plot(2)", "BBBB");
        let blobs = std::fs::read_dir(dir_for(&s.doc).unwrap().join("blobs")).unwrap();
        assert_eq!(blobs.count(), 1);
        assert_eq!(index(&s).cells["setup"].code, "plot(2)");
    }

    #[test]
    fn identical_unlabelled_chunks_keep_both_saved_results() {
        let s = setup();
        let code = "summary(TP53_counts)";
        run(&s, "r1", "chunk-1", code, "AAAA");
        let first_plot = saved_plot(&s, "chunk-1");
        run(&s, "r2", "chunk-2", code, "BBBB");
        let index = index(&s);
        assert_eq!(index.cells.len(), 2);
        assert_eq!(index.cells["chunk-1"].run, "r1");
        assert_eq!(index.cells["chunk-2"].run, "r2");
        assert_eq!(std::fs::read(first_plot).unwrap(), b"AAAA");
        assert_eq!(std::fs::read(saved_plot(&s, "chunk-2")).unwrap(), b"BBBB");
    }

    #[test]
    fn a_conflicted_index_and_its_pictures_survive_a_new_run() {
        let s = setup();
        run(&s, "r1", "TP53", "plot(TP53_counts)", "AAAA");
        let first_plot = saved_plot(&s, "TP53");
        let index_path = dir_for(&s.doc).unwrap().join("index.json");
        let conflict = "<<<<<<< HEAD\n{\n=======\n}\n>>>>>>> other\n";
        std::fs::write(&index_path, conflict).unwrap();

        finish_run(&s, "r2", "GAPDH", "plot(GAPDH_counts)", "BBBB");
        let result = record_run(&s.journal, "r2");

        assert_eq!(std::fs::read(first_plot).unwrap(), b"AAAA");
        assert_eq!(std::fs::read_to_string(index_path).unwrap(), conflict);
        assert!(result.is_err());
        let results = crate::outputs::file_outputs(&s.journal, s.doc.to_str().unwrap()).unwrap();
        assert!(results.cells.iter().any(|cell| cell.run == "r2"));
    }

    #[test]
    fn pictures_missing_from_the_index_are_left_alone() {
        let s = setup();
        let dir = dir_for(&s.doc).unwrap();
        let unknown = dir.join("blobs").join("a".repeat(64));
        std::fs::create_dir_all(unknown.parent().unwrap()).unwrap();
        std::fs::write(&unknown, b"AAAA").unwrap();
        run(&s, "r1", "TP53", "plot(TP53_counts)", "BBBB");
        run(&s, "r2", "TP53", "plot(TP53_counts + 1)", "CCCC");

        assert_eq!(std::fs::read(unknown).unwrap(), b"AAAA");
        assert_eq!(std::fs::read(saved_plot(&s, "TP53")).unwrap(), b"CCCC");
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_index_write_keeps_the_plot_the_index_still_names() {
        use std::fs::{self, Permissions};
        use std::os::unix::fs::PermissionsExt;

        let s = setup();
        run(&s, "r1", "TP53", "plot(TP53_counts)", "AAAA");
        let first_plot = saved_plot(&s, "TP53");
        let dir = dir_for(&s.doc).unwrap();
        finish_run(&s, "r2", "TP53", "plot(TP53_counts + 1)", "BBBB");
        // The index directory cannot accept a replacement file, but its
        // blobs subdirectory can still be written to.
        fs::set_permissions(&dir, Permissions::from_mode(0o555)).unwrap();
        if fs::File::create(dir.join("write-probe")).is_ok() {
            fs::set_permissions(&dir, Permissions::from_mode(0o755)).unwrap();
            skips::test("the tests run as root");
            return;
        }
        let result = record_run(&s.journal, "r2");
        fs::set_permissions(&dir, Permissions::from_mode(0o755)).unwrap();

        assert!(result.is_err());
        assert_eq!(index(&s).cells["TP53"].run, "r1");
        assert_eq!(fs::read(first_plot).unwrap(), b"AAAA");
    }

    #[test]
    fn only_quarto_and_r_markdown_get_a_sidecar() {
        assert!(applies_to(Path::new("/w/a.qmd")));
        assert!(applies_to(Path::new("/w/a.Rmd")));
        assert!(!applies_to(Path::new("/w/a.ipynb")));
        assert!(blob_path(Path::new("/w/a.qmd"), "../x").is_none());
    }
}

/// The rule the property test tries (`docs/design/property-tests-plan.md`,
/// sections 3.2 and 3.8), as for the blob store's own names
/// (`blobs::rules`). Kani's proof of it, for ASCII names of 63 to 65
/// characters, was removed on 2026-12-06: it ran out of memory, though
/// the blob store's own proof fits.
#[cfg(test)]
mod rules {
    use super::*;
    use crate::blobs::rules::sha256_name;

    /// A picture's name read from a results folder's `index.json`, which
    /// travels with the project, never reaches outside its `blobs/`
    /// folder: only 64 lowercase hex digits make a path, and that path is
    /// the name inside `blobs/`. The path is compared as bytes, the
    /// folder's then `/` then the name's.
    pub(super) fn results_folder_names_stay_in_blobs(name: &str) {
        let document = Path::new("/project/TP53.qmd");
        match blob_path(document, name) {
            None => assert!(!sha256_name(name)),
            Some(path) => {
                assert!(sha256_name(name));
                let blobs = dir_for(document).unwrap().join("blobs");
                let inside = path
                    .as_os_str()
                    .as_encoded_bytes()
                    .strip_prefix(blobs.as_os_str().as_encoded_bytes())
                    .and_then(|rest| rest.strip_prefix(b"/"));
                assert_eq!(inside, Some(name.as_bytes()));
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn a_results_folder_name_never_reaches_outside_blobs(
                name in crate::blobs::rules::tests::name(),
            ) {
                results_folder_names_stay_in_blobs(&name);
                if let Some(path) = blob_path(Path::new("/project/TP53.qmd"), &name) {
                    prop_assert_eq!(path.file_name(), Some(name.as_ref()));
                }
            }
        }
    }
}
