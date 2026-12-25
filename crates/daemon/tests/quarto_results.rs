//! A Quarto page's results and its chunks, with a real kernel
//! (`docs/design/done/quarto-page-plan.md`, phase 2): moved with their chunks,
//! let go with deleted ones, cleared for good, kept with the lines that ran,
//! gone along with a file or folder that is renamed, and pictures with their
//! size.

use crate::common;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use common::daemon::{TestDaemon, have_kernel};
use sandhill_daemon::{qmd, ties};
use sandhill_proto::client::Client;
use sandhill_proto::{
    AWAY_CHUNK, Call, CellMove, CellRef, ChunkPart, DELETED_CHUNK, EVENT_RUN_FINISHED, FileOutputs,
    FileWritten, RunStarted, SavedChunks,
};

const TWO: &str = "Counts of two genes.\n\n\
    ```{python}\nprint('TP53', 8)\n```\n\n\
    ```{python}\nprint('GAPDH', 13)\n```\n";

struct Page {
    client: Client,
    session: String,
    file: String,
}

impl Page {
    async fn open(daemon: &TestDaemon, file: &Path, text: &str) -> Page {
        std::fs::write(file, text).unwrap();
        let client = daemon.client().await;
        let folder = file.parent().unwrap().to_str();
        let session = client.start_session("python3", folder).await.unwrap().id;
        Page {
            client,
            session,
            file: file.to_str().unwrap().into(),
        }
    }

    /// Runs chunk `id` of the page as it is, `text`, or `lines` of it.
    async fn run(&mut self, text: &str, id: &str, lines: Option<(u32, u32)>) {
        let run = self.start(text, id, lines).await;
        self.ends(&run).await;
    }

    /// Asks for the run [`Self::ends`] waits for.
    async fn start(&mut self, text: &str, id: &str, lines: Option<(u32, u32)>) -> String {
        let chunks = sandhill_daemon::qmd::parse_chunks(text);
        let chunk = chunks.iter().find(|c| c.cell_id == id);
        assert_eq!(chunk.is_none(), id.starts_with("console-"));
        let code = chunk.map_or(text, |c| &c.code);
        let code = match lines {
            Some((first, last)) => {
                let lines: Vec<&str> = code.lines().collect();
                lines[first as usize..=last as usize].join("\n")
            }
            None => code.to_string(),
        };
        self.client.subscribe(&self.session, None).await.unwrap();
        let started: RunStarted = self
            .client
            .call(Call::Execute {
                session: self.session.clone(),
                code,
                cell: Some(CellRef {
                    file: self.file.clone(),
                    cell_id: id.into(),
                }),
                quiet: false,
                by: None,
                quarto_text: chunk.map(|_| text.into()),
                chunk_lines: lines,
            })
            .await
            .unwrap();
        started.run
    }

    async fn ends(&mut self, run: &str) {
        loop {
            let event = tokio::time::timeout(Duration::from_secs(90), self.client.next_event())
                .await
                .expect("timed out waiting for the run")
                .expect("connection closed");
            if event.run.as_deref() == Some(run) && event.msg_type == EVENT_RUN_FINISHED {
                assert_eq!(event.content["status"], "ok");
                return;
            }
        }
    }

    async fn outputs(&self) -> FileOutputs {
        self.client.file_outputs(&self.file).await.unwrap()
    }

    /// What each id shows, by the daemon.
    async fn shown(&self) -> BTreeMap<String, String> {
        (self.outputs().await.cells.into_iter())
            .map(|c| (c.cell_id, said(&c.outputs)))
            .collect()
    }

    /// Renames the page's file, or the folder it is in, in Files.
    async fn rename(&mut self, from: &Path, to: &Path) {
        let path = |path: &Path| path.to_str().unwrap().to_string();
        let (from, to) = (path(from), path(to));
        let call = Call::MovePath {
            from: from.clone(),
            to: to.clone(),
        };
        let written: FileWritten = self.client.call(call).await.unwrap();
        assert_eq!((&written.path, written.earlier), (&to, None));
        self.file = self.file.replacen(&from, &to, 1);
    }

    async fn call(&self, call: Call) -> usize {
        self.client.call(call).await.unwrap()
    }
}

fn said(outputs: &[serde_json::Value]) -> String {
    let text = outputs.iter().filter_map(|o| o["text"].as_str());
    text.collect::<String>().trim_end().to_owned()
}

/// What the results folder has, once it is `wanted` (it is written a moment
/// after a run ends).
async fn folder_has(file: &str, wanted: &[(&str, &str)]) {
    let wanted: BTreeMap<String, String> = pairs(wanted);
    let index = sandhill_daemon::sidecar::dir_for(Path::new(file))
        .unwrap()
        .join("index.json");
    let mut has = BTreeMap::new();
    for _ in 0..250 {
        if let Some(index) = sandhill_daemon::sidecar::read_index(&index) {
            has = (index.cells.into_iter())
                .map(|(id, c)| (id, said(&c.outputs)))
                .collect();
            if has == wanted {
                return;
            }
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the results folder has {has:?}, not {wanted:?}");
}

fn pairs(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    (pairs.iter())
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

fn moves(all: &[(&str, &str)]) -> Vec<CellMove> {
    (all.iter())
        .map(|(from, to)| CellMove {
            from: from.to_string(),
            to: to.to_string(),
        })
        .collect()
}

#[tokio::test]
async fn results_follow_their_chunks_and_come_back_after_a_restart() {
    if !have_kernel("python3").await {
        return;
    }
    for name in ["genes.qmd", "genes.Rmd"] {
        let dir = common::tempdir().unwrap();
        let state = dir.path().join("state");
        let daemon = TestDaemon::start(&state).await;
        let mut page = Page::open(&daemon, &dir.path().join(name), TWO).await;
        page.run(TWO, "chunk-1", None).await;
        page.run(TWO, "chunk-2", None).await;
        folder_has(
            &page.file,
            &[("chunk-1", "TP53 8"), ("chunk-2", "GAPDH 13")],
        )
        .await;

        // A chunk typed above them, and the page saved: both have moved on.
        let text = TWO.replacen("```{python}", "```{python}\nx = 1\n```\n\n```{python}", 1);
        std::fs::write(&page.file, &text).unwrap();
        let moved = page
            .call(Call::MoveCellOutputs {
                file: page.file.clone(),
                moves: moves(&[("chunk-1", "chunk-2"), ("chunk-2", "chunk-3")]),
                saved: Some(SavedChunks {
                    text: text.clone(),
                    cell_ids: vec!["chunk-2".into(), "chunk-3".into()],
                }),
            })
            .await;
        assert_eq!(moved, 2);
        let after = [("chunk-2", "TP53 8"), ("chunk-3", "GAPDH 13")];
        assert_eq!(page.shown().await, pairs(&after));
        folder_has(&page.file, &after).await;

        // Cleared, and still cleared by the next daemon.
        let cleared = page
            .client
            .clear_cell_outputs(&page.file, &["chunk-3"])
            .await;
        assert_eq!(cleared.unwrap(), 1);
        page.client.shutdown(&page.session).await.unwrap();
        drop(page.client);
        drop(daemon);
        let again = TestDaemon::start(&state).await;
        let client = again.client().await;
        let kept = client.file_outputs(&page.file).await.unwrap();
        assert_eq!(kept.cells.len(), 1);
        assert_eq!(kept.cells[0].cell_id, "chunk-2");
        assert_eq!(said(&kept.cells[0].outputs), "TP53 8");
        folder_has(&page.file, &after[..1]).await;
        assert_eq!(std::fs::read_to_string(&page.file).unwrap(), text);
    }
}

#[tokio::test]
async fn a_deleted_chunks_result_waits_aside_and_is_let_go_on_close() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(&dir.path().join("state")).await;
    let mut page = Page::open(&daemon, &dir.path().join("genes.qmd"), TWO).await;
    page.run(TWO, "chunk-1", None).await;
    page.run(TWO, "chunk-2", None).await;
    let aside = format!("{DELETED_CHUNK}1");
    let file = page.file.clone();
    let delete = |moves| Call::MoveCellOutputs {
        file: file.clone(),
        moves,
        saved: None,
    };
    let gone = moves(&[("chunk-1", &aside), ("chunk-2", "chunk-1")]);
    page.call(delete(gone.clone())).await;
    let after = [("chunk-1", "GAPDH 13"), (&*aside, "TP53 8")];
    assert_eq!(page.shown().await, pairs(&after));
    folder_has(&page.file, &after).await;

    // ⌘Z: both are where they were.
    let back = gone.iter().map(|m| CellMove {
        from: m.to.clone(),
        to: m.from.clone(),
    });
    page.call(delete(back.collect())).await;
    let before = [("chunk-1", "TP53 8"), ("chunk-2", "GAPDH 13")];
    assert_eq!(page.shown().await, pairs(&before));

    // Deleted again, and the document closed. Only a deleted chunk's
    // result can go.
    page.call(delete(gone)).await;
    let let_go = |id: &str| Call::LetGoCellOutputs {
        file: file.clone(),
        cell_ids: vec![id.into()],
    };
    let refused = page.client.call::<usize>(let_go("chunk-1")).await;
    assert!(refused.is_err());
    assert_eq!(page.call(let_go(&aside)).await, 1);
    assert_eq!(page.shown().await, pairs(&after[..1]));
    folder_has(&page.file, &after[..1]).await;
    // The Console's history has both runs, as the chunks they were.
    let history = page.client.session_runs(&page.session, None).await.unwrap();
    let ran: Vec<String> = (history.runs.iter())
        .map(|run| said(&run.outputs))
        .collect();
    assert_eq!(ran, ["TP53 8", "GAPDH 13"]);
    page.client.shutdown(&page.session).await.unwrap();
}

#[tokio::test]
async fn the_result_of_a_chunk_gone_on_disk_waits_for_it() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(&dir.path().join("state")).await;
    let mut page = Page::open(&daemon, &dir.path().join("genes.qmd"), TWO).await;
    page.run(TWO, "chunk-1", None).await;
    page.run(TWO, "chunk-2", None).await;
    let file = page.file.clone();
    let away = format!("{AWAY_CHUNK}1");
    let gone = Call::MoveCellOutputs {
        file: file.clone(),
        moves: moves(&[("chunk-1", &away), ("chunk-2", "chunk-1")]),
        saved: None,
    };
    page.call(gone).await;
    let after = [("chunk-1", "GAPDH 13"), (&*away, "TP53 8")];
    assert_eq!(page.shown().await, pairs(&after));
    // Closing the document lets a deleted chunk's go, not this one.
    let let_go = Call::LetGoCellOutputs {
        file: file.clone(),
        cell_ids: vec![away.clone()],
    };
    assert!(page.client.call::<usize>(let_go).await.is_err());
    assert_eq!(page.shown().await, pairs(&after));
    folder_has(&file, &after).await;

    // Another daemon, another day: shown again with the same chunk, wherever
    // that is, and under no other one in its place.
    page.client.shutdown(&page.session).await.unwrap();
    drop(page.client);
    drop(daemon);
    let again = TestDaemon::start(&dir.path().join("state")).await;
    let kept = again.client().await.file_outputs(&file).await.unwrap();
    let ties = |text: &str| {
        let found = qmd::parse_chunks(text);
        let tied = ties::tie_saved(text, &found, &kept.cells, &kept.quarto_sources);
        assert!(tied.left_over.is_empty());
        let said = |run: Option<usize>| run.map(|run| said(&kept.cells[run].outputs));
        tied.runs.into_iter().map(said).collect::<Vec<_>>()
    };
    let (tp53, gapdh) = (Some("TP53 8".into()), Some("GAPDH 13".into()));
    assert_eq!(ties(TWO), [tp53.clone(), gapdh.clone()]);
    let chunks = qmd::parse_chunks(TWO);
    let other = TWO.replace(&chunks[0].code, "import math\nmath.pi");
    assert_eq!(ties(&other), [None, gapdh]);
    // With a line more it could be another one: nothing is shown.
    let edited = TWO.replace(&chunks[0].code, &format!("{}\n1 + 1", chunks[0].code));
    assert_eq!(ties(&edited)[0], None);
    let last = format!("{}\n```{{python}}\n{}\n```\n", other, chunks[0].code);
    assert_eq!(ties(&last)[2], tp53);
}

#[tokio::test]
async fn some_lines_of_a_chunk_are_kept_under_it_with_the_whole_chunk() {
    if !have_kernel("python3").await {
        return;
    }
    let text = "```{python}\n#| label: genes\ncounts = {\n    'TP53': 8,\n}\n\
                print(counts)\nprint('done')\n```\n";
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(&dir.path().join("state")).await;
    let mut page = Page::open(&daemon, &dir.path().join("genes.qmd"), text).await;
    let whole = "#| label: genes\ncounts = {\n    'TP53': 8,\n}\nprint(counts)\nprint('done')";
    for (lines, code, shown) in [
        ((1, 3), "counts = {\n    'TP53': 8,\n}", ""),
        ((4, 4), "print(counts)", "{'TP53': 8}"),
    ] {
        page.run(text, "genes", Some(lines)).await;
        let saved = page.outputs().await;
        assert_eq!(saved.cells.len(), 1);
        let cell = &saved.cells[0];
        assert_eq!(cell.code.as_deref(), Some(code));
        let part = ChunkPart {
            lines,
            code: whole.into(),
        };
        assert_eq!(cell.part.as_ref(), Some(&part));
        assert_eq!(said(&cell.outputs), shown);
        assert_eq!(saved.quarto_sources.len(), 1);
        folder_has(&page.file, &[("genes", shown)]).await;
    }
    // The whole chunk again: no lines to name.
    page.run(text, "genes", None).await;
    assert_eq!(page.outputs().await.cells[0].part, None);
    page.client.shutdown(&page.session).await.unwrap();
}

#[tokio::test]
async fn results_go_with_a_renamed_file_and_folder() {
    if !have_kernel("python3").await {
        return;
    }
    let slow = TWO.replace(
        "print('GAPDH'",
        "import time; time.sleep(1.5); print('GAPDH'",
    );
    let both = [("chunk-1", "TP53 8"), ("chunk-2", "GAPDH 13")];
    let myc = [("console-0", "MYC 3")];
    let dir = common::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name);
    let state = at("state");
    std::fs::create_dir(at("one_")).unwrap();
    let daemon = TestDaemon::start(&state).await;
    let mut page = Page::open(&daemon, &at("one_/genes.qmd"), &slow).await;
    page.run(&slow, "chunk-1", None).await;

    // Renamed while its second chunk runs.
    let run = page.start(&slow, "chunk-2", None).await;
    page.rename(&at("one_/genes.qmd"), &at("one_/counts.Rmd"))
        .await;
    page.ends(&run).await;
    assert_eq!(page.shown().await, pairs(&both));
    folder_has(&page.file, &both).await;
    // A new file with the old name has no results, and leaves these alone.
    let new = Page::open(&daemon, &at("one_/genes.qmd"), &slow).await;
    assert_eq!(new.shown().await, BTreeMap::new());
    new.client.shutdown(&new.session).await.unwrap();
    assert!(!at("one_/.genes.qmd.out").exists());

    // Its folder, with a script, and a sibling whose name is the same to
    // `LIKE`.
    let code = "print('MYC', 3)";
    let mut script = Page::open(&daemon, &at("one_/de.py"), code).await;
    script.run(code, "console-0", None).await;
    std::fs::create_dir(at("one2")).unwrap();
    let mut other = Page::open(&daemon, &at("one2/genes.ipynb"), "{}").await;
    other.run(TWO, "chunk-2", None).await;
    page.rename(&at("one_"), &at("two")).await;
    script.file = at("two/de.py").to_str().unwrap().into();
    assert_eq!(page.shown().await, pairs(&both));
    assert_eq!(script.shown().await, pairs(&myc));
    assert_eq!(other.shown().await, pairs(&both[1..]));
    // A notebook's runs since it was last saved go with it too.
    other
        .rename(&at("one2/genes.ipynb"), &at("two/other.ipynb"))
        .await;
    script.rename(&at("two/de.py"), &at("two/myc.py")).await;
    assert_eq!(other.shown().await, pairs(&both[1..]));

    // They run on under their new names, and are there after a restart.
    page.run(TWO, "chunk-1", None).await;
    folder_has(&page.file, &both).await;
    let pages = [page, other, script];
    for page in &pages {
        page.client.shutdown(&page.session).await.unwrap();
    }
    let files = pages.each_ref().map(|page| page.file.clone());
    drop((pages, new, daemon));
    let again = TestDaemon::start(&state).await;
    let client = again.client().await;
    let mut now = Vec::new();
    let wanted = [&both[..], &both[1..], &myc[..]];
    for (n, (file, wanted)) in files.iter().zip(wanted).enumerate() {
        // As they were, renamed by another program, and asked for again.
        let new = at(["finder.qmd", "finder.ipynb", "finder.py"][n]);
        for (path, old) in [(Path::new(file), None), (&new, Some(file)), (&new, None)] {
            if old.is_some() {
                std::fs::rename(file, &new).unwrap();
            }
            let kept = client.file_outputs(path.to_str().unwrap()).await.unwrap();
            assert_eq!(kept.renamed_from.as_ref(), old);
            let kept: BTreeMap<String, String> = (kept.cells.into_iter())
                .map(|c| (c.cell_id, said(&c.outputs)))
                .collect();
            assert_eq!(kept, pairs(wanted), "{path:?}");
        }
        now.push(new);
    }
    folder_has(now[0].to_str().unwrap(), &both).await;
}

#[tokio::test]
async fn a_picture_says_its_size_before_it_is_fetched() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let state = dir.path().join("state");
    let daemon = TestDaemon::start(&state).await;
    // A PNG of 70 by 50 grey pixels, written by hand.
    let text = "```{python}\nimport base64, struct, zlib\n\
        from IPython.display import display\n\
        def part(name, held):\n    \
            return struct.pack('>I', len(held)) + name + held + struct.pack('>I', zlib.crc32(name + held))\n\
        png = (b'\\x89PNG\\r\\n\\x1a\\n' + part(b'IHDR', struct.pack('>IIBBBBB', 70, 50, 8, 0, 0, 0, 0))\n    \
            + part(b'IDAT', zlib.compress((b'\\0' + b'\\x80' * 70) * 50)) + part(b'IEND', b''))\n\
        display({'image/png': base64.b64encode(png).decode()}, raw=True)\n```\n";
    let file = dir.path().join("umap.qmd");
    let mut page = Page::open(&daemon, &file, text).await;
    page.run(text, "chunk-1", None).await;

    let size = |outputs: &[serde_json::Value]| outputs[0]["data"]["image/png"]["pixels"].clone();
    let now = page.outputs().await;
    assert_eq!(size(&now.cells[0].outputs), serde_json::json!([70, 50]));
    // And in the folder, which the next session reads.
    folder_has(&page.file, &[("chunk-1", "")]).await;
    page.client.shutdown(&page.session).await.unwrap();
    let name = page.file.clone();
    drop((page, daemon));
    let again = TestDaemon::start(&dir.path().join("another")).await;
    let kept = again.client().await.file_outputs(&name).await.unwrap();
    assert_eq!(size(&kept.cells[0].outputs), serde_json::json!([70, 50]));
}
