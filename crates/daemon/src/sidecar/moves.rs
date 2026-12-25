//! A Quarto document's results follow its chunks: moved to the ids the
//! chunks have now, kept so that the next opening finds them again, and
//! let go with the chunks deleted
//! (`docs/design/done/quarto-page-plan.md`, "Tying results to chunks").

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{Context, Result};
use sandhill_proto::{CellMove, DELETED_CHUNK, SavedChunks};

use super::{
    WRITE_LOCK, applies_to, blob_path, dir_for, read_index, referenced_blobs, write_index,
};
use crate::blobs::BlobStore;
use crate::journal::Journal;
use crate::qmd::{self, Chunk};

/// How many copies of a document its results may name before a save keeps
/// them all with the saved text: opening compares it with each of them.
const MAX_SOURCES: usize = 8;

/// Moves the results of a Quarto document's chunks to the chunks' new ids
/// in both stores ([`sandhill_proto::Call::MoveCellOutputs`]).
pub fn move_outputs(
    journal: &Journal,
    file: &str,
    moves: &[CellMove],
    saved: Option<&SavedChunks>,
) -> Result<usize> {
    let document = Path::new(file);
    anyhow::ensure!(applies_to(document), "{file} is not a Quarto document");
    let mut moves: Vec<CellMove> = moves.iter().filter(|m| m.from != m.to).cloned().collect();
    let from: HashSet<&str> = moves.iter().map(|m| m.from.as_str()).collect();
    let to: HashSet<&str> = moves.iter().map(|m| m.to.as_str()).collect();
    anyhow::ensure!(
        from.len() == moves.len() && to.len() == moves.len(),
        "two results cannot move to one chunk"
    );
    let in_the_way: Vec<CellMove> = to
        .difference(&from)
        .map(|id| CellMove {
            from: (*id).to_owned(),
            to: format!("{DELETED_CHUNK}{}", uuid::Uuid::new_v4().simple()),
        })
        .collect();
    moves.extend(in_the_way);

    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = dir_for(document).context("document has no directory")?;
    let mut index = read_index(&dir.join("index.json"));
    let previous_blobs = index.as_ref().map(referenced_blobs).unwrap_or_default();
    let mut changed = false;
    if let Some(index) = &mut index {
        let taken: Vec<_> = moves
            .iter()
            .filter_map(|m| Some((m, index.cells.remove(&m.from)?)))
            .collect();
        changed = !taken.is_empty();
        for (CellMove { from, to }, mut cell) in taken {
            cell.quarto_id = cell.quarto_id.or(Some(from.clone())).filter(|id| id != to);
            index.cells.insert(to.clone(), cell);
        }
    }
    let moved = journal.move_cell_runs(file, &moves)?;
    if let Some(saved) = saved {
        let chunks = qmd::parse_chunks(&saved.text);
        let ids: Vec<&str> = chunks
            .iter()
            .map(|c| c.cell_id.as_str())
            .filter(|id| saved.cell_ids.iter().any(|kept| kept == id))
            .collect();
        let latest = journal.latest_cell_runs(file)?;
        let kept: Vec<KeptAs> = latest
            .iter()
            .map(|run| (&run.cell_id, &run.quarto_source, &run.quarto_id))
            .chain(index.iter().flat_map(|index| {
                let cells = index.cells.iter();
                cells.map(|(id, cell)| (id, &cell.quarto_source, &cell.quarto_id))
            }))
            .filter(|(id, _, _)| ids.contains(&id.as_str()))
            .map(|(id, source, old)| KeptAs {
                id,
                source: source.as_deref(),
                old_id: old.as_deref().unwrap_or(id),
            })
            .collect();
        if !all_found(journal.blobs(), document, &chunks, &kept) {
            let hash = journal.blobs().put(saved.text.as_bytes())?;
            journal.keep_with_source(file, &ids, &hash)?;
            for id in ids {
                if let Some(cell) = index.as_mut().and_then(|index| index.cells.get_mut(id)) {
                    cell.quarto_source = Some(hash.clone());
                    cell.quarto_id = None;
                    changed = true;
                }
            }
        }
    }
    if let Some(index) = index.filter(|_| changed) {
        write_index(journal.blobs(), &dir, &index, &previous_blobs)?;
    }
    Ok(moved)
}

/// A result, and the copy of its document that it is kept with.
struct KeptAs<'a> {
    id: &'a str,
    source: Option<&'a str>,
    /// Its chunk's id in that copy.
    old_id: &'a str,
}

/// Whether opening a document with `chunks` finds each of `kept` under the
/// chunk whose id it has, from the copies they are kept with.
fn all_found(store: &BlobStore, document: &Path, chunks: &[Chunk], kept: &[KeptAs]) -> bool {
    let sources: HashSet<&str> = kept.iter().filter_map(|k| k.source).collect();
    if sources.len() > MAX_SOURCES {
        return false;
    }
    let now_as: HashMap<&str, HashMap<String, &str>> = sources
        .into_iter()
        .filter_map(|hash| {
            let bytes = (store.get(hash).ok())
                .or_else(|| std::fs::read(blob_path(document, hash)?).ok())?;
            let old = qmd::parse_chunks(&String::from_utf8(bytes).ok()?);
            let ids = qmd::match_edited_chunks(&old, chunks)
                .into_iter()
                .zip(chunks)
                .filter_map(|(old_i, chunk)| {
                    Some((old[old_i?].cell_id.clone(), chunk.cell_id.as_str()))
                })
                .collect();
            Some((hash, ids))
        })
        .collect();
    kept.iter().all(|k| {
        let ids = k.source.and_then(|hash| now_as.get(hash));
        ids.and_then(|ids| ids.get(k.old_id)) == Some(&k.id)
    })
}

/// Lets the results of deleted chunks go
/// ([`sandhill_proto::Call::LetGoCellOutputs`]).
pub fn let_go_outputs(journal: &Journal, file: &str, cell_ids: &[String]) -> Result<usize> {
    let document = Path::new(file);
    anyhow::ensure!(applies_to(document), "{file} is not a Quarto document");
    anyhow::ensure!(
        cell_ids.iter().all(|id| id.starts_with(DELETED_CHUNK)),
        "only a deleted chunk's result can be let go"
    );
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    journal.let_go_cell_runs(file, cell_ids)?;
    let dir = dir_for(document).context("document has no directory")?;
    let Some(mut index) = read_index(&dir.join("index.json")) else {
        return Ok(0);
    };
    let previous_blobs = referenced_blobs(&index);
    let before = index.cells.len();
    index.cells.retain(|id, _| !cell_ids.contains(id));
    let gone = before - index.cells.len();
    if gone > 0 {
        write_index(journal.blobs(), &dir, &index, &previous_blobs)?;
    }
    Ok(gone)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use proptest::prelude::*;
    use sandhill_proto::{CellRef, ChunkPart, SessionStatus};
    use serde_json::json;

    use super::super::{Index, QuartoRun, record_run, source_for_run};
    use super::*;
    use crate::journal::{NewRun, SessionRecord};

    struct Doc {
        _dir: tempfile::TempDir,
        journal: Journal,
        path: PathBuf,
        runs: usize,
    }

    impl Doc {
        fn new() -> Doc {
            let dir = tempfile::tempdir().unwrap();
            let store = BlobStore::new(dir.path().join("store"));
            let journal = Journal::open(&dir.path().join("j.sqlite"), store).unwrap();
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
            Doc {
                path: dir.path().join("counts.qmd"),
                _dir: dir,
                journal,
                runs: 0,
            }
        }

        fn file(&self) -> &str {
            self.path.to_str().unwrap()
        }

        /// Runs chunk `id` of `text`, or `lines` of it; its result is `shown`.
        fn start(&mut self, text: &str, id: &str, lines: Option<(u32, u32)>, code: &str) -> String {
            let cell = CellRef {
                file: self.file().into(),
                cell_id: id.into(),
            };
            let document = QuartoRun {
                text: Some(text.into()),
                lines,
            };
            let (source, part) =
                source_for_run(self.journal.blobs(), &cell, code, Some(document)).unzip();
            let part = part.flatten();
            self.runs += 1;
            let run = format!("r{}", self.runs);
            let new = NewRun {
                cell: Some(&cell),
                quarto_source: source.as_deref(),
                part: part.as_ref(),
                ..Default::default()
            };
            let msg = format!("m-{run}");
            self.journal.insert_run(&run, "s", &msg, code, new).unwrap();
            run
        }

        fn finish(&self, run: &str, shown: &str) {
            let output = json!({"data": {"text/plain": shown}, "metadata": {}});
            self.journal
                .append("s", Some(run), "display_data", output)
                .unwrap();
            self.journal.finish_run(run, "ok", Some(1)).unwrap();
            record_run(&self.journal, run).unwrap();
        }

        fn run(&mut self, text: &str, id: &str, shown: &str) {
            let chunks = qmd::parse_chunks(text);
            let chunk = chunks.iter().find(|c| c.cell_id == id).unwrap();
            let run = self.start(text, id, None, &chunk.code);
            self.finish(&run, shown);
        }

        fn index(&self) -> Index {
            read_index(&dir_for(&self.path).unwrap().join("index.json")).unwrap()
        }

        /// What each id shows, by the journal and by the folder.
        fn shown(&self) -> [BTreeMap<String, String>; 2] {
            let text = |outputs: &[serde_json::Value]| {
                outputs[0]["data"]["text/plain"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            };
            let saved = crate::outputs::file_outputs(&self.journal, self.file()).unwrap();
            let journal = (saved.cells.iter())
                .map(|c| (c.cell_id.clone(), text(&c.outputs)))
                .collect();
            let folder = (self.index().cells.iter())
                .map(|(id, c)| (id.clone(), text(&c.outputs)))
                .collect();
            [journal, folder]
        }
    }

    fn moves(pairs: &[(&str, &str)]) -> Vec<CellMove> {
        pairs
            .iter()
            .map(|(from, to)| CellMove {
                from: (*from).into(),
                to: (*to).into(),
            })
            .collect()
    }

    const TWO: &str = "```{r}\nplot(TP53)\n```\n\n```{r}\nplot(GAPDH)\n```\n";

    #[test]
    fn results_move_all_at_once_so_two_can_swap() {
        let mut doc = Doc::new();
        doc.run(TWO, "chunk-1", "TP53");
        doc.run(TWO, "chunk-2", "GAPDH");
        let swap = moves(&[("chunk-1", "chunk-2"), ("chunk-2", "chunk-1")]);
        assert_eq!(
            move_outputs(&doc.journal, doc.file(), &swap, None).unwrap(),
            2
        );
        let expected: BTreeMap<_, _> = [("chunk-1", "GAPDH"), ("chunk-2", "TP53")]
            .map(|(id, shown)| (id.to_string(), shown.to_string()))
            .into();
        assert_eq!(doc.shown(), [expected.clone(), expected]);
        // Each still says which chunk it was in the text it ran with.
        assert_eq!(
            doc.index().cells["chunk-1"].quarto_id.as_deref(),
            Some("chunk-2")
        );
        // And back: nothing is left of the moves.
        move_outputs(&doc.journal, doc.file(), &swap, None).unwrap();
        assert_eq!(doc.index().cells["chunk-1"].quarto_id, None);
        let two = moves(&[("chunk-1", "chunk-3"), ("chunk-2", "chunk-3")]);
        assert!(move_outputs(&doc.journal, doc.file(), &two, None).is_err());
    }

    #[test]
    fn a_result_in_the_way_is_set_aside_with_its_older_runs() {
        let mut doc = Doc::new();
        doc.run(TWO, "chunk-2", "old GAPDH");
        doc.run(TWO, "chunk-2", "GAPDH");
        doc.run(TWO, "chunk-1", "TP53");
        move_outputs(
            &doc.journal,
            doc.file(),
            &moves(&[("chunk-1", "chunk-2")]),
            None,
        )
        .unwrap();
        let [journal, folder] = doc.shown();
        assert_eq!(journal, folder);
        assert_eq!(journal["chunk-2"], "TP53");
        // Nothing older shows where the result came from.
        assert!(!journal.contains_key("chunk-1"));
        let aside: Vec<_> = (journal.iter())
            .filter(|(id, _)| id.starts_with(DELETED_CHUNK))
            .collect();
        assert_eq!(aside.len(), 1);
        assert_eq!(aside[0].1, "GAPDH");
    }

    #[test]
    fn a_run_under_way_is_saved_where_its_chunk_is_when_it_ends() {
        let mut doc = Doc::new();
        doc.run(TWO, "chunk-1", "TP53");
        let run = doc.start(TWO, "chunk-2", None, "plot(GAPDH)");
        move_outputs(
            &doc.journal,
            doc.file(),
            &moves(&[("chunk-2", "chunk-3")]),
            None,
        )
        .unwrap();
        doc.finish(&run, "GAPDH");
        assert_eq!(doc.index().cells["chunk-3"].run, run);
        assert!(!doc.index().cells.contains_key("chunk-2"));
    }

    #[test]
    fn a_save_keeps_the_text_only_when_the_old_one_would_not_find_the_results() {
        let mut doc = Doc::new();
        doc.run(TWO, "chunk-1", "TP53");
        let saved = |text: &str| SavedChunks {
            text: text.into(),
            cell_ids: vec!["chunk-1".into(), "chunk-2".into()],
        };
        let source = |doc: &Doc| doc.index().cells["chunk-1"].quarto_source.clone().unwrap();
        let first = source(&doc);
        let settle = |doc: &Doc, text: &str| {
            move_outputs(&doc.journal, doc.file(), &[], Some(&saved(text))).unwrap();
        };
        // Text around it, an argument added: found by the text it ran with.
        settle(
            &doc,
            &format!("Counts.\n\n{}", TWO.replace("TP53)", "TP53, 2)")),
        );
        assert_eq!(source(&doc), first);
        // Other code altogether: only the page knows it is the same chunk.
        let other = TWO.replace("plot(TP53)", "hist(MYC)");
        settle(&doc, &other);
        assert_ne!(source(&doc), first);
        let kept = crate::outputs::file_outputs(&doc.journal, doc.file()).unwrap();
        assert_eq!(kept.quarto_sources[&source(&doc)], other);
        assert_eq!(kept.cells[0].code.as_deref(), Some("plot(TP53)"));
        assert_eq!(doc.shown()[1]["chunk-1"], "TP53");
    }

    #[test]
    fn a_let_go_result_leaves_the_folder_and_its_run_stays_uncleared() {
        let mut doc = Doc::new();
        doc.run(TWO, "chunk-1", "TP53");
        doc.run(TWO, "chunk-2", "GAPDH");
        let id = format!("{DELETED_CHUNK}1");
        move_outputs(&doc.journal, doc.file(), &moves(&[("chunk-2", &id)]), None).unwrap();
        // The Console's history names it as the chunk it was.
        let history = doc.journal.console_runs("s", 10).unwrap();
        assert_eq!(history[1].cell.as_ref().unwrap().cell_id, "chunk-2");
        assert!(let_go_outputs(&doc.journal, doc.file(), &["chunk-1".into()]).is_err());
        assert_eq!(let_go_outputs(&doc.journal, doc.file(), &[id]).unwrap(), 1);
        let [journal, folder] = doc.shown();
        assert_eq!(journal, folder);
        assert_eq!(journal.keys().collect::<Vec<_>>(), ["chunk-1"]);
        let blobs = std::fs::read_dir(dir_for(&doc.path).unwrap().join("blobs")).unwrap();
        assert_eq!(blobs.count(), 1, "the text TP53's chunk is in");
        assert_eq!(doc.journal.console_runs("s", 10).unwrap().len(), 2);
        assert!(doc.journal.cleared_runs(doc.file()).unwrap().is_empty());
    }

    #[test]
    fn some_lines_of_a_chunk_are_kept_with_the_whole_chunk() {
        let mut doc = Doc::new();
        let text = "```{r}\n#| label: qc\nx <- c(1,\n  2)\nplot(x)\n```\n";
        let code = "x <- c(1,\n  2)";
        let run = doc.start(text, "qc", Some((1, 2)), code);
        doc.finish(&run, "TP53");
        let part = ChunkPart {
            lines: (1, 2),
            code: "#| label: qc\nx <- c(1,\n  2)\nplot(x)".into(),
        };
        let saved = crate::outputs::file_outputs(&doc.journal, doc.file()).unwrap();
        assert_eq!(saved.cells[0].code.as_deref(), Some(code));
        assert_eq!(saved.cells[0].part.as_ref(), Some(&part));
        assert_eq!(doc.index().cells["qc"].part.as_ref(), Some(&part));
        // Lines that don't hold the code name nothing.
        let run = doc.start(text, "qc", Some((3, 3)), code);
        doc.finish(&run, "TP53");
        let cell = &doc.index().cells["qc"];
        assert_eq!((&cell.part, &cell.quarto_source), (&None, &None));
    }

    /// Whatever moves, each result shows under the id it moved to, the same
    /// in the journal and in the folder, and none is lost.
    #[test]
    fn each_result_goes_where_it_is_moved() {
        // One journal for every case, a document for each.
        let shared = RefCell::new(Doc::new());
        let text = "```{r}\nplot(TP53)\n```\n".repeat(4);
        let order = Just((1..=4usize).collect::<Vec<_>>()).prop_shuffle();
        proptest!(|(steps in prop::collection::vec((1..=4usize, order, any::<bool>()), 1..4))| {
            let mut doc = shared.borrow_mut();
            let name = format!("counts-{}.qmd", doc.runs);
            doc.path.set_file_name(name);
            let mut now: BTreeMap<String, String> = BTreeMap::new();
            for (n, (ran, order, only_results)) in steps.into_iter().enumerate() {
                let id = format!("chunk-{ran}");
                doc.run(&text, &id, &format!("result {n}"));
                now.insert(id, format!("result {n}"));
                let pairs: Vec<CellMove> = (1..=4)
                    .zip(order)
                    .map(|(from, to)| CellMove {
                        from: format!("chunk-{from}"),
                        to: format!("chunk-{to}"),
                    })
                    .collect();
                let pairs: Vec<CellMove> = if only_results {
                    // As the page sends them; what is in the way goes aside.
                    pairs.into_iter().filter(|m| now.contains_key(&m.from)).collect()
                } else {
                    pairs
                };
                move_outputs(&doc.journal, doc.file(), &pairs, None).unwrap();
                now = now
                    .into_iter()
                    .map(|(id, shown)| {
                        let to = pairs.iter().find(|m| m.from == id).unwrap().to.clone();
                        (to, shown)
                    })
                    .collect();
                prop_assert_eq!(doc.shown(), [now.clone(), now.clone()]);
            }
        });
    }
}
