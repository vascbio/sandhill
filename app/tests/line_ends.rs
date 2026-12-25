//! A script or a text file with Windows line ends, or a mixture, keeps them
//! byte for byte (Juanjose, 2026-12-24), on nsh's headless driver with a
//! daemon and home of the test's own, for an R script, plain text, Markdown
//! and a CSV:
//!
//! - typed in and saved, only the new lines get an end, the file's usual
//!   one; typed back as it was, the file is not unsaved;
//! - changed on disk (an agent's own edit), then typed in and saved, and
//!   with Keep Mine;
//! - an earlier version restored and saved is that version;
//! - an agent's lines added through Sandhill get the script's ends.
//!
//! A notebook's cell keeps its own too, and a chunk of a Quarto document
//! shown as cells. Skips (with a message) without `sandhilld` or a Python
//! for the agent's stand-in.

#![cfg(target_os = "macos")]

use std::fs;
use std::time::{Duration, Instant, SystemTime};

use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::document::{document_until, write_later};
use support::left::SOON;
use support::quarto_agent::{self, Page, REPORT};

const EDITOR: &str = "id:document";

/// Each file's lines; `~` stands for a Windows line end, and `|` for one
/// of the Mac.
const FILES: [(&str, &str); 4] = [
    ("de.R", "one <- \"TP53\"~two <- \"MYC\"~three <- \"KRAS\"~"),
    ("sizes.txt", "one TP53~two MYC|three KRAS~four EGFR~"),
    ("notes.md", "one TP53~two MYC|three KRAS~four EGFR"),
    ("table.csv", "one,TP53~two,MYC~three,KRAS~"),
];

fn text(marked: &str) -> String {
    marked.replace('~', "\r\n").replace('|', "\n")
}

/// `file` on disk becomes `wanted`, bytes and all.
fn on_disk(page: &mut Page, file: &str, what: &str, wanted: &str) {
    let end = Instant::now() + SOON;
    while page.on_disk(file) != wanted {
        let now = page.on_disk(file);
        assert!(
            Instant::now() < end,
            "{file}, {what}: {now:?}, not {wanted:?}"
        );
        page.s.app.wait(Duration::from_millis(100)).unwrap();
    }
    document_until(&page.s.checks, &mut page.s.sent, what, |d| !d.dirty);
}

/// Types `typed` at the end of the line that starts with `line`.
fn type_after(page: &mut Page, line: &str, typed: &[&str]) {
    page.s
        .app
        .press(&format!("{EDITOR} >> text:/^{line}/"))
        .unwrap();
    page.s.keys("cmd+right", 1);
    for (i, typed) in typed.iter().enumerate() {
        if i > 0 {
            page.s.keys("enter", 1);
        }
        page.s.app.type_text(EDITOR, typed).unwrap();
    }
}

fn keeps_its_line_ends(page: &mut Page, file: &str, marked: &str, at: &mut SystemTime) {
    let path = page.project.join(file);
    let opened = text(marked);
    page.s.say(&format!("open {file}"));
    if file.ends_with(".csv") {
        support::open_csv_as_text(&mut page.s.app, SOON);
    }
    page.s.wait_for(&format!("{EDITOR} >> text:/^three/"));

    // A letter typed and taken away again: not unsaved.
    type_after(page, "two", &["X"]);
    assert!(page.s.doc().dirty);
    page.s.keys("backspace", 1);
    assert!(!page.s.doc().dirty, "{file} is unsaved as it was");
    // A line changed and one added after it.
    type_after(page, "two", &["X", "new"]);
    page.s.say("save");
    let (_, rest) = marked.split_once("MYC").unwrap();
    let end = if rest.starts_with("\"~") { "\"" } else { "" };
    let old = marked.replace(&format!("MYC{end}"), &format!("MYC{end}X"));
    // The line changed keeps its own end, the new one has the usual one.
    let typed = old.replace("X~", "X~new~").replace("X|", "X|new~");
    on_disk(page, file, "typed in", &text(&typed));

    // An agent's own edit, on disk.
    let theirs = typed.replace("TP53", "TP53 GAPDH");
    write_later(&path, &text(&theirs), at);
    let wanted = text(&theirs).replace("\r\n", "\n");
    document_until(&page.s.checks, &mut page.s.sent, "taken up", |d| {
        d.text == wanted
    });
    type_after(page, "three", &["Y"]);
    page.s.say("save");
    let end = if theirs.contains("KRAS\"") { "\"" } else { "" };
    let both = theirs.replace(&format!("KRAS{end}"), &format!("KRAS{end}Y"));
    on_disk(page, file, "typed in after an edit on disk", &text(&both));

    // Mine kept over another change.
    type_after(page, "one", &["Z"]);
    write_later(&path, "elsewhere\n", at);
    page.press("id:on-disk-keep");
    page.gone("id:on-disk");
    page.s.say("save");
    let end = if both.contains("GAPDH\"") { "\"" } else { "" };
    let mine = both.replace(&format!("GAPDH{end}"), &format!("GAPDH{end}Z"));
    on_disk(page, file, "Keep Mine", &text(&mine));

    // The version it was opened with.
    page.s.say(&format!("history {file}"));
    page.s.wait_for(&format!("text:/^History: {file}$/"));
    // The oldest: what was on disk later was read too.
    page.s.wait_for("text:Opened >> nth=0");
    page.s.app.wait(Duration::from_millis(300)).unwrap();
    let opened_at = page.s.app.screen().count("text:Opened").unwrap() - 1;
    page.press(&format!("text:Opened >> nth={opened_at}"));
    page.s.app.wait(Duration::from_millis(500)).unwrap();
    page.press("id:history-restore");
    page.s.wait_for(EDITOR);
    let wanted = opened.replace("\r\n", "\n");
    document_until(&page.s.checks, &mut page.s.sent, "the version", |d| {
        d.text == wanted
    });
    page.s.say("save");
    on_disk(page, file, "the version it was opened with", &opened);
}

/// The first cell's code in the notebook on disk.
fn code(page: &Page) -> String {
    let nb: serde_json::Value = serde_json::from_str(&page.on_disk("cells.ipynb")).unwrap();
    match &nb["cells"][0]["source"] {
        serde_json::Value::String(code) => code.clone(),
        lines => (lines.as_array().unwrap().iter())
            .map(|line| line.as_str().unwrap())
            .collect(),
    }
}

fn cells(page: &mut Page) {
    // As some editors on Windows write a notebook.
    page.s.say("open cells.ipynb");
    page.s.wait_for("id:cell-0 >> text:/^two/");
    page.s.app.press("id:cell-0 >> text:/^two/").unwrap();
    page.s.keys("cmd+right", 1);
    page.s.app.type_text("id:cell-0", "0").unwrap();
    page.s.keys("enter", 1);
    page.s.app.type_text("id:cell-0", "new = 4").unwrap();
    let saved = |page: &mut Page, wanted: &str| {
        let end = Instant::now() + SOON;
        while code(page) != wanted {
            let now = code(page);
            assert!(Instant::now() < end, "{now:?}, not {wanted:?}");
            page.s.app.wait(Duration::from_millis(100)).unwrap();
        }
    };
    page.s.say("save");
    saved(page, "one = 1\r\ntwo = 20\r\nnew = 4\r\nthree = 3");
    // An agent's change of it, too.
    let with = json!({"file": "cells.ipynb", "cell": "genes",
                      "code": "one = 1\ntwo = 2\nthree = 30", "run": false});
    let answer = page.call("edit_cell", &with);
    assert!(!answer.error, "{}", answer.text);
    page.s.say("save");
    saved(page, "one = 1\r\ntwo = 2\r\nthree = 30");
}

/// A chunk of one line, changed in the document shown as cells.
fn chunk_as_cell(page: &mut Page) {
    page.s.say("open windows.qmd");
    page.s.wait_for("id:quarto-page >> text:/^x = 1/");
    page.choose("Show as Cells");
    page.s.wait_for("id:cell-1 >> text:/^x = 1/");
    page.s.app.press("id:cell-1 >> text:/^x = 1/").unwrap();
    page.s.keys("cmd+right", 1);
    page.s.keys("enter", 1);
    page.s.app.type_text("id:cell-1", "y = 2").unwrap();
    page.s.say("save");
    let end = Instant::now() + SOON;
    let wanted = WINDOWS.replace("x = 1\r\n", "x = 1\r\ny = 2\r\n");
    while page.on_disk("windows.qmd") != wanted {
        let now = page.on_disk("windows.qmd");
        assert!(Instant::now() < end, "{now:?}, not {wanted:?}");
        page.s.app.wait(Duration::from_millis(100)).unwrap();
    }
}

const WINDOWS: &str = "Counts of TP53.\r\n\r\n```{python}\r\nx = 1\r\n```\r\n\r\nThe end.\r\n";

#[test]
fn files_keep_their_line_ends() {
    let dir = common::tempdir().unwrap();
    let texts = FILES.map(|(file, marked)| (file, text(marked)));
    let notebook = json!({"cells": [{"cell_type": "code", "id": "genes", "metadata": {},
            "outputs": [], "execution_count": null,
            "source": "one = 1\r\ntwo = 2\r\nthree = 3"}],
        "metadata": {"kernelspec": {"name": "python3", "display_name": "Python 3",
                                    "language": "python"}},
        "nbformat": 4, "nbformat_minor": 5});
    let notebook = notebook.to_string();
    let mut documents = vec![("report.qmd", REPORT)];
    documents.extend(texts.iter().map(|(file, text)| (*file, text.as_str())));
    documents.extend([("cells.ipynb", notebook.as_str()), ("windows.qmd", WINDOWS)]);
    let Some(mut page) = quarto_agent::start(&dir, "claude", &documents, |_| Some(())) else {
        return;
    };
    let mut at = SystemTime::now();
    for (file, marked) in FILES {
        keeps_its_line_ends(&mut page, file, marked, &mut at);
    }

    // Lines an agent adds to the script that shows.
    page.s.say("open de.R");
    page.s.wait_for(&format!("{EDITOR} >> text:/^three/"));
    let with = json!({"file": "de.R", "code": "four <- \"EGFR\"\nfive <- \"ACTB\"", "run": false});
    let answer = page.call("add_cell", &with);
    assert!(!answer.error, "{}", answer.text);
    page.s.say("save");
    let added = format!("{}four <- \"EGFR\"~five <- \"ACTB\"~", FILES[0].1);
    on_disk(&mut page, "de.R", "an agent's lines", &text(&added));

    cells(&mut page);
    chunk_as_cell(&mut page);
    let _ = page.serve.kill();
    let _ = page.serve.wait();
    let _ = fs::metadata(dir.path());
}
