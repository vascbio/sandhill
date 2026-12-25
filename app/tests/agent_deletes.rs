//! Chunks and cells an agent deleted, in the conversation (Juanjose,
//! 2026-12-24), with Codex's stand-in and Sandhill's real tools:
//!
//! - a turn that only deleted a chunk or a cell says which file it changed
//!   and counts the lines, on its card, in its steps and in Review;
//! - the lines are those really taken away: with others added and changed in
//!   the same turn, a second time after Undo, and what was typed in a
//!   notebook's cell a moment before;
//! - the question about taking the turn back says that a deleted chunk stays
//!   away, and it does.
//!
//! The counts are made up and name human genes. Skips (with a message)
//! without `sandhilld` or a Python for the stand-in.

#![cfg(target_os = "macos")]

use std::time::{Duration, Instant};

use serde_json::{Value, json};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::left::LONG;
use support::quarto_agent::{self, COUNTS, Page, REPORT, TOP};

const NOTEBOOK: &str = "genes.ipynb";

fn notebook() -> String {
    let cell = |id: &str, source: &str| {
        json!({"cell_type": "code", "id": id, "metadata": {}, "outputs": [],
               "execution_count": null, "source": source})
    };
    json!({"cells": [cell("load", "genes = [\"TP53\", \"EGFR\"]\n\nlen(genes)"),
                     cell("last", "genes[-1]")],
           "metadata": {"kernelspec": {"name": "python3", "display_name": "Python 3",
                                       "language": "python"}},
           "nbformat": 4, "nbformat_minor": 5})
    .to_string()
}

/// The last thing in the conversation with this id.
fn last(page: &Page, id: &str) -> String {
    let n = page.s.app.screen().count(&format!("id:{id}")).unwrap();
    format!("id:{id} >> nth={}", n.max(1) - 1)
}

/// The turn's card, the `turns`-th, names `file` with those lines.
fn counted(page: &mut Page, turns: usize, file: &str, added: usize, removed: usize) {
    let end = Instant::now() + LONG;
    loop {
        let screen = page.s.app.screen();
        let cards = screen.count("id:agent-made-file").unwrap();
        let card = format!("id:agent-made-file >> nth={}", turns - 1);
        let parts = [file.into(), format!("+{added}"), format!("−{removed}")];
        let shows = |part: &String| screen.matches(&format!("{card} >> text:{part}")).unwrap();
        if cards == turns && parts.iter().all(shows) {
            return;
        }
        let texts = screen.texts();
        assert!(
            Instant::now() < end,
            "{cards} cards, not {parts:?}: {texts:?}"
        );
        page.s.app.wait(Duration::from_millis(100)).unwrap();
    }
}

fn done(page: &mut Page, tool: &str, with: Value) {
    let answer = page.call(tool, &with);
    assert!(!answer.error, "{tool}: {}", answer.text);
}

fn chunks(page: &mut Page) {
    // Only a chunk deleted: its three lines, and none added.
    let counts = json!({"file": "report.qmd", "cell": "counts", "old_code": COUNTS});
    done(page, "delete_cell", counts.clone());
    counted(page, 1, "report.qmd", 0, 3);
    let work = last(page, "agent-work");
    page.press(&work);
    page.s
        .wait_for("id:agent-steps >> text:Deleted counts from report.qmd");
    page.s.wait_for("id:agent-steps >> text:−3");
    let review = last(page, "agent-made-review");
    page.press(&review);
    page.s.wait_for("id:diff-body >> text:/#\\| label: counts/");
    page.press("id:diff-close");
    page.gone("id:diff-body");

    // Undo where it was brings it back; deleted again, it counts again.
    page.press("id:agent-deleted-undo");
    page.becomes("the chunk back", REPORT);
    done(page, "delete_cell", counts);
    counted(page, 2, "report.qmd", 0, 3);
    page.press("id:agent-deleted-undo");
    page.becomes("the chunk back again", REPORT);

    // One added, one changed and one deleted in one turn.
    let answers = page.calls(&[
        (
            "add_cell",
            json!({"file": "report.qmd", "after": "counts", "code": "a = 1\nb = 2",
                   "run": false}),
        ),
        (
            "edit_cell",
            json!({"file": "report.qmd", "cell": "chunk-3", "old_code": TOP,
                   "code": format!("{TOP}\nmin(counts)"), "run": false}),
        ),
        (
            "delete_cell",
            json!({"file": "report.qmd", "cell": "chunk-2", "old_code": "a = 1\nb = 2"}),
        ),
        (
            "delete_cell",
            json!({"file": "report.qmd", "cell": "counts", "old_code": COUNTS}),
        ),
    ]);
    assert!(answers.iter().all(|answer| !answer.error), "{answers:?}");
    counted(page, 3, "report.qmd", 3, 5);
}

/// A turn that changed one chunk and deleted another: taken back, the
/// change goes and the chunk stays away, as the question says.
fn takes_back(page: &mut Page) {
    let before = page.text();
    let top = format!("{TOP}\nmin(counts)");
    let answers = page.calls(&[
        (
            "edit_cell",
            json!({"file": "report.qmd", "cell": "chunk-1", "old_code": top,
                   "code": "len(counts)", "run": false}),
        ),
        (
            "delete_cell",
            json!({"file": "report.qmd", "cell": "chunk-2", "old_code": "x = 1",
                   "line": 18}),
        ),
    ]);
    assert!(answers.iter().all(|answer| !answer.error), "{answers:?}");
    counted(page, 4, "report.qmd", 1, 3);
    let after = page.text();
    page.s.say("agent edit 4");
    page.s.wait_for(
        "id:agent-versions-edit-files >> text:Also put back report.qmd as it was before this message (+1 −2), except the deleted cell",
    );
    page.s.app.clear("id:agent-versions-edit-text").unwrap();
    let text = "id:agent-versions-edit-text";
    page.s.app.type_text(text, "Leave it as it was").unwrap();
    page.press("id:agent-versions-edit-send");
    page.message(&["Leave it as it was"]);
    let back = after.replace("len(counts)", &top);
    assert!(back != before && back != after);
    page.becomes("the change taken back", &back);
}

fn cells(page: &mut Page) {
    page.s.say(&format!("open {NOTEBOOK}"));
    page.s.wait_for("id:cell-0");
    page.s.say("agent new");
    // Typed a moment before: the lines that go are those in the window.
    page.s.app.type_text("id:cell-0", "\n# typed").unwrap();
    let load = json!({"file": NOTEBOOK, "cell": "load"});
    done(page, "delete_cell", load);
    counted(page, 1, NOTEBOOK, 0, 4);
    let work = last(page, "agent-work");
    page.press(&work);
    page.s.wait_for(&format!(
        "id:agent-steps >> text:Deleted load from {NOTEBOOK}"
    ));
    let review = last(page, "agent-made-review");
    page.press(&review);
    page.s.wait_for("id:diff-body >> text:/# typed/");
    page.press("id:diff-close");
    page.gone("id:diff-body");
    page.press("id:agent-deleted-undo");
    page.s.wait_for("id:cell-1");

    // Added, changed and deleted in one turn, the changed one among them.
    let answers = page.calls(&[
        (
            "edit_cell",
            json!({"file": NOTEBOOK, "cell": "last", "code": "a\nb\nc", "run": false}),
        ),
        (
            "add_cell",
            json!({"file": NOTEBOOK, "after": "last", "code": "len(genes)", "run": false}),
        ),
        ("delete_cell", json!({"file": NOTEBOOK, "cell": "last"})),
    ]);
    assert!(answers.iter().all(|answer| !answer.error), "{answers:?}");
    // +3 −1 changed, +1 added, −3 deleted.
    counted(page, 2, NOTEBOOK, 4, 4);
}

#[test]
fn deleted_chunks_and_cells_are_counted() {
    let dir = common::tempdir().unwrap();
    let notebook = notebook();
    let documents = [("report.qmd", REPORT), (NOTEBOOK, notebook.as_str())];
    let page = quarto_agent::start(&dir, "codex", &documents, |_| Some(()));
    let Some(mut page) = page else { return };
    page.s.wait_for("id:run-line-counts");
    chunks(&mut page);
    takes_back(&mut page);
    cells(&mut page);
}
