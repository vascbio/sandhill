//! What an agent does to a notebook, and taking it back, leaves each result
//! under its own cell, those of cells run since too (2026-12-25), with
//! Codex's stand-in, Sandhill's real tools and a real Python kernel:
//!
//! - an edit that the agent runs, one it doesn't, and a deleted cell put
//!   back with Undo;
//! - the turn that changed a cell taken back with its message edited: the
//!   code is as before, the result made since stays and says so.
//!
//! The results are made up and name human genes. Skips (with a message)
//! without `sandhilld` or a Python for the stand-in and the kernel.

#![cfg(target_os = "macos")]

use std::time::Duration;

use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::quarto_agent::{self, Page, REPORT};

const NOTEBOOK: &str = "genes.ipynb";

/// Prints "ran `gene` `n`", one more with each run in the session.
fn code(gene: &str) -> String {
    format!("{gene} = globals().get('{gene}', 0) + 1; print('ran', '{gene}', {gene})")
}

fn notebook() -> String {
    let cell = |id: &str, source: &str| {
        json!({"cell_type": "code", "id": id, "metadata": {}, "outputs": [],
               "execution_count": null, "source": source})
    };
    json!({"cells": [cell("one", &code("TP53")), cell("two", &code("EGFR"))],
           "metadata": {"kernelspec": {"name": "python3", "display_name": "Python 3",
                                       "language": "python"}},
           "nbformat": 4, "nbformat_minor": 5})
    .to_string()
}

fn run(page: &mut Page, index: usize, result: &str) {
    let cell = format!("id:cell-{index}");
    page.s.app.type_text(&cell, "").unwrap();
    page.s.keys("shift+enter", 1);
    page.ran(&format!("text:ran {result}"));
}

/// The results on screen, in order, and how many are of earlier code.
fn results(page: &mut Page) -> (Vec<String>, usize) {
    page.s.app.wait(Duration::from_millis(300)).unwrap();
    let screen = page.s.app.screen();
    let mut ran: Vec<(f32, String)> = screen
        .texts()
        .iter()
        .flat_map(|text| text.lines())
        .filter_map(|text| text.strip_prefix("ran "))
        .filter_map(|text| Some((page.s.at(&format!("text:ran {text}"))?[0], text.to_owned())))
        .collect();
    ran.sort_by(|a, b| a.0.total_cmp(&b.0));
    let edited = screen.count("id:edited-since-run").unwrap();
    (ran.into_iter().map(|(_, text)| text).collect(), edited)
}

fn shown(results: &[&str], edited: usize) -> (Vec<String>, usize) {
    (results.iter().map(|&text| text.into()).collect(), edited)
}

#[test]
fn results_stay_through_an_agents_edits_and_their_undo() {
    let dir = common::tempdir().unwrap();
    let notebook = notebook();
    let documents = [("report.qmd", REPORT), (NOTEBOOK, notebook.as_str())];
    let page = quarto_agent::start(&dir, "codex", &documents, |_| Some(()));
    let Some(mut page) = page else { return };
    page.s.say(&format!("open {NOTEBOOK}"));
    page.s.wait_for("id:cell-1");
    run(&mut page, 0, "TP53 1");
    run(&mut page, 1, "EGFR 1");

    // Edited and run by the agent; the other cell run after that.
    let edit = |cell: &str, gene: &str, run: bool| json!({"file": NOTEBOOK, "cell": cell, "code": code(gene), "run": run});
    let answer = page.call("edit_cell", &edit("one", "KLK3", true));
    assert!(!answer.error, "{}", answer.text);
    page.ran("text:ran KLK3 1");
    run(&mut page, 1, "EGFR 2");
    assert_eq!(results(&mut page), shown(&["KLK3 1", "EGFR 2"], 0));

    // Taken back.
    page.s.say("agent edit 1");
    page.s.wait_for("id:agent-versions-edit-files");
    page.s.app.clear("id:agent-versions-edit-text").unwrap();
    let text = "id:agent-versions-edit-text";
    page.s.app.type_text(text, "Leave it as it was").unwrap();
    page.press("id:agent-versions-edit-send");
    page.s
        .wait_for(&format!("id:cell-0 >> text:{}", code("TP53")));
    assert_eq!(results(&mut page), shown(&["KLK3 1", "EGFR 2"], 1));

    // Edited and not run, then deleted and put back.
    let answer = page.call("edit_cell", &edit("two", "MYC", false));
    assert!(!answer.error, "{}", answer.text);
    page.s
        .wait_for(&format!("id:cell-1 >> text:{}", code("MYC")));
    assert_eq!(results(&mut page), shown(&["KLK3 1", "EGFR 2"], 2));
    let two = json!({"file": NOTEBOOK, "cell": "two"});
    let answer = page.call("delete_cell", &two);
    assert!(!answer.error, "{}", answer.text);
    page.gone("id:cell-1");
    assert_eq!(results(&mut page), shown(&["KLK3 1"], 1));
    page.press("id:agent-deleted-undo");
    page.s.wait_for("id:cell-1");
    assert_eq!(results(&mut page), shown(&["KLK3 1", "EGFR 2"], 2));
}
