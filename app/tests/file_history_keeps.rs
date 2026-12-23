//! Opening a file's history, looking around in it and closing it leaves the
//! document as it was (Juanjose, 2026-12-23): on nsh's headless driver with
//! a daemon and home of the test's own, for an R script, Markdown, a Quarto
//! page and a notebook:
//!
//! - its unsaved text, caret, selection, folded code, scrolling and undo,
//!   also with another tab picked while the history shows (it closes), and
//!   after another file's history;
//! - no key typed over the history reaches the document behind it;
//! - saved from the menu with the history in front, what is written is the
//!   text last typed; "Save over?" is asked where it can be seen;
//! - a file changed on disk meanwhile follows the rules for that
//!   (`open_file_on_disk.rs`);
//! - a version restored over unsaved text is one step of undo, which brings
//!   that text back, for the shown document and for one behind another tab.
//!
//! What was lost is gathered and told together at the end. Skips (with a
//! message) when sandhilld isn't built.

#![cfg(target_os = "macos")]

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use nsh_core::geometry::px;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::document::{document_until, unsaved, write_later};
use support::left::{self, KINDS, Kind, LONG, SOON, Screen, contents, goes_on, work_in};

const CLOSE: &str = "id:history-close";
const DIFF: &str = "id:history-diff";

/// The kinds of file looked at: the four whose editors differ.
fn kinds() -> impl Iterator<Item = &'static Kind> {
    const FILES: [&str; 4] = ["de.R", "notes.md", "report.qmd", "cells.ipynb"];
    KINDS.iter().filter(|kind| FILES.contains(&kind.file))
}

/// Whether `selector` comes on screen soon.
fn comes(s: &mut Screen, selector: &str) -> bool {
    s.app.wait_for_within(selector, SOON).is_ok()
}

/// The shown document's history, by its button.
fn open_history(s: &mut Screen) {
    s.app.press("id:jump-history").unwrap();
    s.wait_for(&format!("{DIFF} >> text:/row|same/i >> nth=0"));
}

fn close_history(s: &mut Screen, editor: &str) {
    s.app.press(CLOSE).unwrap();
    s.wait_for(editor);
}

/// Types `text` at the end of `kind`'s first row.
fn type_at_first_row(s: &mut Screen, kind: &Kind, text: &str) {
    let row = format!("{} >> text:/row TP53 1/", kind.editor);
    s.app.press(&row).unwrap();
    s.keys("cmd+right", 1);
    s.app.type_text(kind.editor, text).unwrap();
}

/// Closes `file`'s tab, its edits dropped.
fn done_with(s: &mut Screen, file: &str) {
    let asks = unsaved(&s.checks, &mut s.sent, file);
    s.say(&format!("close-tab {file}"));
    if asks {
        s.say("close-answer discard");
    }
    let tab = format!("id:file-tab-{file}");
    s.app.wait_for_gone(&tab, LONG).unwrap();
}

/// Works in `kind`'s document and looks into its history.
fn look_around(s: &mut Screen, kind: &Kind, lost: &mut Vec<String>) {
    let Kind { file, editor, .. } = *kind;
    let work = work_in(s, kind);
    let left = &work.stands;

    // Twice, each time with keys pressed over it and its versions looked at.
    for round in 1..=2 {
        open_history(s);
        for keys in ["x", "backspace", "enter", "cmd+z", "cmd+a", "delete"] {
            s.keys(keys, 1);
        }
        s.app.press("text:Opened >> nth=0").unwrap();
        s.wait_for(DIFF);
        s.app.press("id:history-expand").unwrap();
        s.app.scroll(DIFF, px(200.0)).unwrap();
        s.keys("x", 1);
        close_history(s, editor);
        s.compare(kind, left, &format!("after its history, {round}"), lost);
    }

    // Another tab picked with the history open: the history closes.
    let tab = format!("id:file-tab-{file}");
    for (pick, on_screen) in [
        ("id:file-tab-other.txt", "text:/^nothing here$/"),
        (tab.as_str(), editor),
    ] {
        open_history(s);
        s.app.press(pick).unwrap();
        if !comes(s, on_screen) || s.shows(CLOSE) {
            lost.push(format!("{file}: {pick} behind its history"));
            s.say("history-close");
            s.wait_for(on_screen);
        }
        s.app.press(&tab).unwrap();
        s.compare(kind, left, &format!("after its history and {pick}"), lost);
    }

    // Another file's history, as Files opens it.
    s.say("history other.txt");
    s.wait_for("text:/^History: other.txt$/");
    close_history(s, editor);
    s.compare(kind, left, "after another file's history", lost);

    goes_on(s, kind, &work, lost);
    done_with(s, file);
}

/// Saved from the menu with the history in front: the file holds what was
/// typed, and so does the document, its undo from before the save too.
fn saved_over_it(s: &mut Screen, kind: &Kind, project: &Path, lost: &mut Vec<String>) {
    let Kind { file, editor, .. } = *kind;
    s.say(&format!("open {file}"));
    s.wait_for(&format!("{editor} >> text:/row TP53 1$/"));
    let original = s.doc().text;
    type_at_first_row(s, kind, "TYPED");
    let typed = s.doc().text;
    open_history(s);
    s.say("save");
    let path = project.join(file);
    support::wait_outside(&mut s.app, "the save", SOON, || {
        fs::read_to_string(&path).unwrap().contains("TYPED")
    });
    // Time to show what it wrote.
    s.app.wait(Duration::from_millis(500)).unwrap();
    close_history(s, editor);
    s.app.wait(Duration::from_millis(300)).unwrap();
    let now = s.doc();
    if now.text != typed || now.dirty {
        lost.push(format!("{file}: what was saved with its history open"));
    }
    s.app.type_text(editor, "").unwrap();
    s.keys("cmd+z", 1);
    let back = s.doc();
    if back.text != original || !back.dirty {
        lost.push(format!("{file}: the undo of what was saved so"));
    }
    s.keys("shift+cmd+z", 1);
    done_with(s, file);
}

/// Its file changes on disk while the history shows.
fn changed_behind_it(s: &mut Screen, project: &Path, lost: &mut Vec<String>) {
    let kind = &KINDS[0];
    let Kind { file, editor, .. } = *kind;
    let path = project.join(file);
    let mut at = SystemTime::now();
    s.say(&format!("open {file}"));
    s.wait_for(&format!("{editor} >> text:/row TP53 1/"));
    let first = s.doc().text;

    // Nothing unsaved: taken up, one step of undo.
    open_history(s);
    let theirs = format!("# theirs\n{first}");
    write_later(&path, &theirs, &mut at);
    s.app.wait(Duration::from_millis(1500)).unwrap();
    close_history(s, editor);
    let taken = document_until(&s.checks, &mut s.sent, "the change", |d| d.text == theirs);
    assert!(!taken.dirty && !s.shows("id:on-disk"));
    s.app.type_text(editor, "").unwrap();
    s.keys("cmd+z", 1);
    assert_eq!(s.doc().text, first);
    s.keys("shift+cmd+z", 1);

    // With unsaved text: said, and nothing is overwritten.
    type_at_first_row(s, kind, "MINE");
    let mine = s.doc().text;
    open_history(s);
    let again = format!("# again\n{theirs}");
    write_later(&path, &again, &mut at);
    s.app.wait(Duration::from_millis(1500)).unwrap();
    close_history(s, editor);
    s.wait_for("id:on-disk-reload");
    if s.doc().text != mine {
        lost.push(format!("{file}: unsaved text beside a change on disk"));
    }
    assert!(unsaved(&s.checks, &mut s.sent, file));

    // Saved over the change with the history in front: asked in sight.
    open_history(s);
    s.say("save");
    let asked = "id:on-disk-save-over";
    if !comes(s, asked) {
        lost.push(format!("{file}: \"Save over?\" behind its history"));
        s.say("history-close");
        s.wait_for(asked);
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), again);
    if s.doc().text != mine {
        lost.push(format!("{file}: unsaved text while asked to save over"));
    }
    s.app.press(asked).unwrap();
    s.app.wait_for_gone("id:on-disk", LONG).unwrap();
    support::wait_outside(&mut s.app, "Save Over", SOON, || {
        let written = fs::read_to_string(&path).unwrap();
        written.contains("MINE") || written != again
    });
    if fs::read_to_string(&path).unwrap() != mine {
        lost.push(format!("{file}: what Save Over wrote"));
    }
    done_with(s, file);
}

/// The version `kind`'s document was opened with, restored over unsaved
/// text on a saved edit: ⌘Z brings the unsaved text back, and then the
/// steps from before.
fn restored(s: &mut Screen, kind: &Kind, behind: bool, lost: &mut Vec<String>) {
    let Kind { file, editor, .. } = *kind;
    let how = if behind {
        "behind another tab"
    } else {
        "shown"
    };
    s.say(&format!("open {file}"));
    s.wait_for(&format!("{editor} >> text:/row TP53 1/"));
    let opened = s.doc().text;
    type_at_first_row(s, kind, "SAVED");
    s.say("save");
    let saved = document_until(&s.checks, &mut s.sent, "the save", |d| !d.dirty).text;
    // A step of its own: the caret moves between.
    s.keys("left", 1);
    s.app.type_text(editor, "UNSAVED").unwrap();
    let mine = s.doc();
    assert!(mine.dirty && saved != mine.text && saved != opened);
    if behind {
        s.app.press("id:file-tab-other.txt").unwrap();
        s.wait_for("text:/^nothing here$/");
    }
    s.say(&format!("history {file}"));
    s.wait_for(&format!("text:/^History: {file}$/"));
    s.wait_for("text:Opened >> nth=0");
    s.app.press("text:Opened >> nth=0").unwrap();
    // The version, not the one it showed first.
    s.app.wait(Duration::from_millis(500)).unwrap();
    s.wait_for(&format!("{DIFF} >> text:/row TP53 1/ >> nth=0"));
    s.app.press("id:history-restore").unwrap();
    s.wait_for(editor);
    let version = document_until(&s.checks, &mut s.sent, "the version", |d| d.text == opened);
    assert!(version.dirty && !s.shows(CLOSE));
    s.app.type_text(editor, "").unwrap();
    for (step, wanted) in [("its unsaved text", &mine.text), ("the saved one", &saved)] {
        s.keys("cmd+z", 1);
        s.app.wait(Duration::from_millis(500)).unwrap();
        s.wait_for(editor);
        if s.doc().text != *wanted {
            lost.push(format!("{file} {how}: ⌘Z of a restore to {step}"));
        }
        s.app.type_text(editor, "").unwrap();
    }
    done_with(s, file);
}

/// Rendered Markdown is where it was scrolled after its history.
fn rendered(s: &mut Screen, lost: &mut Vec<String>) {
    const PAGE: &str = "id:markdown-rendered";
    let line = format!("{PAGE} >> text:/^MYC$/ >> nth=0");
    s.say("open notes.md");
    s.wait_for("id:document");
    s.say("rendered");
    s.wait_for(PAGE);
    s.app.wait(Duration::from_millis(300)).unwrap();
    s.app.scroll(PAGE, px(60.0)).unwrap();
    s.app.wait(Duration::from_millis(300)).unwrap();
    let left = s.at(&line).expect("the heading");
    open_history(s);
    s.app.press(CLOSE).unwrap();
    s.wait_for(PAGE);
    s.app.wait(Duration::from_millis(500)).unwrap();
    let now = s.at(&line);
    if now.is_none_or(|now| (now[0] - left[0]).abs() >= 1.0) {
        lost.push(format!("rendered Markdown: MYC at {now:?}, not {left:?}"));
    }
    s.say("rendered");
    done_with(s, "notes.md");
}

#[test]
fn a_document_is_as_it_was_after_its_history() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    // As the daemon names it (/var is /private/var).
    let root = dir.path().canonicalize().unwrap();
    let project = root.join("airway");
    fs::create_dir_all(&project).unwrap();
    for kind in kinds() {
        fs::write(project.join(kind.file), contents(kind.file)).unwrap();
    }
    fs::write(project.join("other.txt"), "nothing here\n").unwrap();
    let (mut s, mut serve) = left::start(&dir, &root, &exe, &project);
    s.say("open other.txt");
    s.wait_for("text:/^nothing here$/");

    let mut lost = Vec::new();
    for kind in kinds() {
        look_around(&mut s, kind, &mut lost);
    }
    rendered(&mut s, &mut lost);
    for kind in kinds() {
        saved_over_it(&mut s, kind, &project, &mut lost);
    }
    changed_behind_it(&mut s, &project, &mut lost);
    for kind in kinds() {
        // Each on its own file as it was at first.
        for behind in [false, true] {
            fs::write(project.join(kind.file), contents(kind.file)).unwrap();
            restored(&mut s, kind, behind, &mut lost);
        }
    }
    assert!(lost.is_empty(), "lost:\n{}", lost.join("\n"));

    drop(s);
    let _ = serve.kill();
    let _ = serve.wait();
}
