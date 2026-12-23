//! A document whose editors are made again, or that something covers, stays
//! as it was (Juanjose, 2026-12-23): its unsaved text, caret, selection,
//! folded code, scrolling and undo, on nsh's headless driver with a daemon
//! and home of the test's own:
//!
//! - a text file coloured as another kind, and a Quarto page shown as cells
//!   and as a page again;
//! - a file renamed, and one in a folder renamed while another tab shows:
//!   the next save writes the new file. With unsaved changes in any tab it
//!   is refused, as deleting it is;
//! - a notebook an agent adds a cell to, or takes one from that Undo brings
//!   back;
//! - a Git diff, its rendered page or another project in front, or its
//!   column hidden: no key typed then reaches the document, which has the
//!   keyboard again after, and "Save over?" brings the document forward.
//!
//! What was lost is gathered and told together at the end. Skips (with a
//! message) when sandhilld isn't built.

#![cfg(target_os = "macos")]

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, SystemTime};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::document::{check, document_until, unsaved, write_later};
use support::left::{self, KINDS, Kind, LONG, SOON, Screen, contents, goes_on, work_in};

const BEHIND: &str = "scripts/deep/de.R";

fn kind(file: &str) -> Kind {
    let kind = KINDS.iter().find(|kind| kind.file == file).unwrap();
    Kind { ..*kind }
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

fn other_tab(s: &mut Screen) {
    s.app.press("id:file-tab-other.txt").unwrap();
    s.wait_for("text:/^nothing here$/");
}

/// Renames `rel` in Files to `name`.
fn rename(s: &mut Screen, rel: &str, name: &str) {
    s.say(&format!("files-rename {rel}"));
    s.say(&format!("files-name {name}"));
    s.say("files-commit");
}

fn coloured(s: &mut Screen, lost: &mut Vec<String>) {
    let kind = kind("sizes.txt");
    let work = work_in(s, &kind);
    s.say("colouring yaml");
    s.app.wait(Duration::from_millis(300)).unwrap();
    s.compare(&kind, &work.stands, "coloured as YAML", lost);
    goes_on(s, &kind, &work, lost);
    s.say("colouring auto");
    done_with(s, kind.file);
}

fn shown_as_cells(s: &mut Screen, lost: &mut Vec<String>) {
    let kind = kind("report.qmd");
    let work = work_in(s, &kind);
    for (item, shows) in [
        ("Show as Cells", "id:cells"),
        ("Show as Page", "id:quarto-page"),
    ] {
        s.app.press("id:jump-more").unwrap();
        s.app.choose_menu_item(item).unwrap();
        s.wait_for(shows);
    }
    s.compare(&kind, &work.stands, "shown as cells and back", lost);
    goes_on(s, &kind, &work, lost);
    done_with(s, kind.file);

    // A change only in a chunk's options, which no cell shows, is unsaved
    // as cells too.
    s.say(&format!("open {}", kind.file));
    s.wait_for("id:quarto-page >> text:/row TP53 1$/");
    s.app.type_text(kind.editor, "").unwrap();
    s.keys("cmd+up", 1);
    s.keys("cmd+right", 1);
    s.keys("left", 1);
    s.app.type_text(kind.editor, ", echo=FALSE").unwrap();
    assert!(s.doc().dirty);
    s.app.press("id:jump-more").unwrap();
    s.app.choose_menu_item("Show as Cells").unwrap();
    s.wait_for("id:cells");
    if !unsaved(&s.checks, &mut s.sent, kind.file) {
        lost.push("report.qmd: a chunk's options unsaved as cells".into());
    }
    done_with(s, kind.file);
}

/// Rendered Markdown, the editor's column hidden and another project in
/// front, with keys pressed meanwhile.
fn out_of_sight(s: &mut Screen, lost: &mut Vec<String>) {
    let kind = kind("notes.md");
    let work = work_in(s, &kind);
    let project = |name: &str| format!("id:project-capsule-{name}");
    for hides in ["rendered", "column editor", "another project"] {
        let toggle = |s: &mut Screen, to: &str| match hides {
            "another project" => s.app.press(&project(to)).unwrap(),
            _ => s.say(hides),
        };
        toggle(s, "elsewhere");
        s.app.wait_for_gone(kind.editor, LONG).unwrap();
        s.app.wait(Duration::from_millis(300)).unwrap();
        for keys in ["x", "backspace", "enter", "cmd+z", "x"] {
            s.keys(keys, 1);
        }
        toggle(s, "airway");
        s.compare(
            &kind,
            &work.stands,
            &format!("after keys with {hides}"),
            lost,
        );
    }
    done_with(s, kind.file);
}

/// An editor with the keyboard has it again after, but never takes it from
/// what has it by then.
fn keyboard(s: &mut Screen, lost: &mut Vec<String>) {
    s.say("open de.R");
    s.wait_for("id:document >> text:/row TP53 1$/");
    s.app.type_text("id:document", "").unwrap();
    s.keys("cmd+up", 1);
    s.say("history de.R");
    s.wait_for("id:history-close");
    s.app.press("id:history-close").unwrap();
    s.app.wait(Duration::from_millis(500)).unwrap();
    s.keys("x", 1);
    if !s.doc().text.starts_with("xcount_") {
        lost.push("de.R: the keyboard after its history".into());
    }
    let before = s.doc().text;
    s.say("history de.R");
    s.wait_for("id:history-close");
    s.say("files-new file");
    s.wait_for("id:name-field");
    s.app.type_text("id:name-field", "q").unwrap();
    s.app.press("id:history-close").unwrap();
    s.app.wait(Duration::from_millis(500)).unwrap();
    s.keys("y", 1);
    if s.doc().text != before {
        lost.push("de.R: took the keyboard from a file's name".into());
    }
    s.say("files-cancel");
    done_with(s, "de.R");

    s.say("open cells.ipynb");
    s.wait_for("id:cell-0 >> text:/row TP53 1$/");
    s.app.type_text("id:cell-0", "").unwrap();
    s.keys("cmd+up", 1);
    let added = "agent-edit nrow(counts)";
    check(&s.checks, &mut s.sent, added, "agent-edit: added");
    s.wait_for("id:cell-10");
    s.app.wait(Duration::from_millis(500)).unwrap();
    s.keys("x", 1);
    if !s.doc().text.starts_with("xcount_") {
        lost.push("cells.ipynb: the keyboard after an agent's cell".into());
    }
    done_with(s, "cells.ipynb");
}

/// `file` worked in and saved, renamed to `name` and worked in further.
fn renamed(s: &mut Screen, project: &Path, file: &str, name: &'static str, lost: &mut Vec<String>) {
    let kind = kind(file);
    let work = work_in(s, &kind);
    s.say("save");
    document_until(&s.checks, &mut s.sent, "the save", |d| !d.dirty);
    let left = s.stands(kind.page, &work.stands.line);
    rename(s, file, name);
    s.wait_for(&format!("id:file-tab-{name}"));
    let kind = Kind { file: name, ..kind };
    s.compare(&kind, &left, "renamed", lost);
    assert!(!project.join(file).exists() && !s.shows(&format!("id:file-tab-{file}")));

    // The next save writes the file under its new name.
    s.app.type_text(kind.editor, "").unwrap();
    s.keys("cmd+z", 2);
    if s.doc().text != work.original {
        lost.push(format!("{name}: the undo from before it was renamed"));
    }
    s.app.type_text(kind.editor, "MORE").unwrap();
    s.say("save");
    support::wait_outside(&mut s.app, "the save", SOON, || {
        fs::read_to_string(project.join(name)).is_ok_and(|text| text.contains("MORE"))
    });
    assert!(!project.join(file).exists());
    document_until(&s.checks, &mut s.sent, "the save", |d| !d.dirty);
    done_with(s, name);
}

/// A folder renamed with a file of it open behind another tab.
fn renamed_behind(s: &mut Screen, project: &Path, lost: &mut Vec<String>) {
    const NOW: &str = "code/deep/de.R";
    let was = Kind {
        file: BEHIND,
        ..kind("de.R")
    };
    let work = work_in(s, &was);
    other_tab(s);

    // Unsaved: neither renamed nor deleted, and still there.
    rename(s, "scripts", "code");
    if s.app
        .wait_for_within("text:/^de.R has unsaved changes/", SOON)
        .is_err()
        || !project.join(BEHIND).is_file()
    {
        lost.push(format!("{BEHIND}: renamed under its unsaved text"));
        return;
    }
    s.say("files-cancel");
    s.say("files-delete scripts");
    s.app.wait(Duration::from_millis(1000)).unwrap();
    assert!(project.join(BEHIND).is_file(), "deleted with unsaved text");
    let tab = |file: &str| format!("id:file-tab-{file}");
    s.app.press(&tab(BEHIND)).unwrap();
    s.compare(&was, &work.stands, "after it was not renamed", lost);

    s.say("save");
    document_until(&s.checks, &mut s.sent, "the save", |d| !d.dirty);
    let left = s.stands(was.page, &work.stands.line);
    other_tab(s);
    rename(s, "scripts", "code");
    let now = Kind { file: NOW, ..was };
    if s.app.wait_for_within(&tab(NOW), SOON).is_err() {
        lost.push(format!("{BEHIND}: its tab after its folder was renamed"));
        return;
    }
    s.app.press(&tab(NOW)).unwrap();
    s.compare(&now, &left, "after its folder was renamed", lost);
    done_with(s, NOW);
}

/// A file renamed to the name of a tab whose own file is gone, and text
/// typed in that tab before the rename is done: it stays.
fn renamed_onto_a_tab(s: &mut Screen, checks: &Path, project: &Path, lost: &mut Vec<String>) {
    for (file, text) in [("late.txt", "late\n"), ("early.txt", "early\n")] {
        fs::write(project.join(file), text).unwrap();
        // Files shows it.
        s.app
            .wait_for_within(&format!("text:{file}"), SOON)
            .unwrap();
        s.say(&format!("open {file}"));
        s.wait_for(&format!("id:document >> text:/^{}$/", text.trim()));
    }
    s.say("open late.txt");
    s.wait_for("id:document >> text:/^late$/");
    fs::remove_file(project.join("late.txt")).unwrap();
    let hold = checks.join("hold-rename");
    fs::write(&hold, "").unwrap();
    rename(s, "early.txt", "late.txt");
    support::wait_outside(&mut s.app, "the rename", SOON, || {
        hold.with_extension("waiting").is_file()
    });
    s.app.type_text("id:document", "TYPED ").unwrap();
    s.wait_for("id:document >> text:/TYPED/");
    fs::remove_file(&hold).unwrap();
    s.app.wait(Duration::from_millis(1000)).unwrap();
    if !s.shows("id:document >> text:/TYPED/") || !unsaved(&s.checks, &mut s.sent, "late.txt") {
        lost.push("late.txt: what was typed as a file took its name".into());
        return;
    }
    let on_disk = fs::read_to_string(project.join("late.txt")).unwrap();
    assert_eq!(on_disk, "early\n", "the renamed file");
    done_with(s, "late.txt");
    s.say("close-tab early.txt");
    s.app.wait_for_gone("id:file-tab-early.txt", LONG).unwrap();
}

/// An agent adds a cell, then takes one out that Undo brings back.
fn agents_cells(s: &mut Screen, lost: &mut Vec<String>) {
    let kind = kind("cells.ipynb");
    let work = work_in(s, &kind);
    let added = "agent-edit summary(counts)";
    check(&s.checks, &mut s.sent, added, "agent-edit: added");
    s.wait_for("id:cell-10");
    s.compare(&kind, &work.stands, "after an agent's cell", lost);

    let delete = "agent-delete MYC";
    check(&s.checks, &mut s.sent, delete, "agent-edit: deleted MYC");
    s.wait_for("id:agent-deleted-undo");
    s.app.press("id:agent-deleted-undo").unwrap();
    s.app.wait_for_gone("id:agent-deleted-undo", LONG).unwrap();
    let back = "id:cell-2 >> text:/inside MYC 1/";
    if s.app.wait_for_within(back, SOON).is_err() {
        lost.push("cells.ipynb: the cell Undo brings back".into());
    }
    // It saves by itself.
    document_until(&s.checks, &mut s.sent, "the save", |d| !d.dirty);
    let mut left = s.stands(kind.page, &work.stands.line);
    (left.doc.line, left.doc.column) = (work.stands.doc.line, work.stands.doc.column);
    left.doc.undo = true;
    left.doc.text.clone_from(&work.stands.doc.text);
    s.compare(&kind, &left, "after a cell came back", lost);
    s.app.type_text(kind.editor, "").unwrap();
    s.keys("cmd+z", 2);
    if s.doc().text != work.original {
        lost.push("cells.ipynb: its undo after an agent's cells".into());
    }
    done_with(s, kind.file);
}

/// A Git diff in front of a script.
fn behind_a_diff(s: &mut Screen, project: &Path, lost: &mut Vec<String>) {
    let kind = kind("de.R");
    let work = work_in(s, &kind);
    let show = |s: &mut Screen| {
        s.say("git-diff other.txt");
        s.app.wait_for_gone(kind.editor, LONG).unwrap();
    };
    fs::write(project.join("other.txt"), "nothing here\nnor here\n").unwrap();
    s.say("git-read");
    s.app.wait(Duration::from_millis(1000)).unwrap();
    show(s);
    for keys in ["x", "backspace", "enter", "cmd+z", "x"] {
        s.keys(keys, 1);
    }
    s.app.press("id:file-tab-de.R").unwrap();
    s.compare(&kind, &work.stands, "after keys over a diff", lost);

    // Saved over a change with the diff in front: asked in sight.
    show(s);
    let theirs = format!("# theirs\n{}", work.original);
    write_later(&project.join("de.R"), &theirs, &mut SystemTime::now());
    s.say("save");
    let cancel = "id:on-disk-cancel";
    if s.app.wait_for_within(cancel, SOON).is_err() {
        lost.push("de.R: \"Save over?\" behind a diff".into());
        s.app.press("id:file-tab-de.R").unwrap();
        s.wait_for(cancel);
    }
    s.app.press(cancel).unwrap();
    s.wait_for("id:on-disk-keep");
    s.app.press("id:on-disk-keep").unwrap();
    s.app.wait_for_gone("id:on-disk", LONG).unwrap();
    s.compare(&kind, &work.stands, "after \"Save over?\"", lost);
    done_with(s, kind.file);
}

#[test]
fn a_document_stays_as_it_is_when_its_editors_are_made_again() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    // As the daemon names it (/var is /private/var).
    let root = dir.path().canonicalize().unwrap();
    let (project, elsewhere) = (root.join("airway"), root.join("elsewhere"));
    for folder in [&project.join("scripts/deep"), &elsewhere] {
        fs::create_dir_all(folder).unwrap();
    }
    for kind in &KINDS {
        fs::write(project.join(kind.file), contents(kind.file)).unwrap();
    }
    fs::write(project.join(BEHIND), contents(BEHIND)).unwrap();
    fs::write(project.join("other.txt"), "nothing here\n").unwrap();
    for args in [
        &["init", "-q"][..],
        &["add", "."],
        &["commit", "-qm", "GSE52778"],
    ] {
        let git = Command::new("/usr/bin/git")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.org"])
            .args(args)
            .current_dir(&project)
            .env("HOME", &root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .status();
        assert!(git.unwrap().success(), "git {args:?}");
    }
    // The engine goes on after a panic in work it started later.
    static PANICKED: AtomicBool = AtomicBool::new(false);
    let told = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        PANICKED.store(true, Relaxed);
        told(panic);
    }));
    support::settings_already_asked(&root.join("home"), &elsewhere);
    let (mut s, mut serve) = left::start(&dir, &root, &exe, &project);
    s.app.on_pick_paths(vec![elsewhere]).unwrap();
    s.app.press_key("mod+o").unwrap();
    support::trust_project(&mut s.app, LONG);
    s.app.press("id:project-capsule-airway").unwrap();
    s.say("open other.txt");
    s.wait_for("text:/^nothing here$/");

    let mut lost = Vec::new();
    keyboard(&mut s, &mut lost);
    out_of_sight(&mut s, &mut lost);
    behind_a_diff(&mut s, &project, &mut lost);
    fs::write(project.join("other.txt"), "nothing here\n").unwrap();
    fs::write(project.join("de.R"), contents("de.R")).unwrap();
    coloured(&mut s, &mut lost);
    shown_as_cells(&mut s, &mut lost);
    agents_cells(&mut s, &mut lost);
    fs::write(project.join("cells.ipynb"), contents("cells.ipynb")).unwrap();
    for (file, name) in [
        ("de.R", "de2.R"),
        ("notes.md", "methods.md"),
        ("report.qmd", "report2.qmd"),
        ("cells.ipynb", "cells2.ipynb"),
    ] {
        renamed(&mut s, &project, file, name, &mut lost);
    }
    renamed_behind(&mut s, &project, &mut lost);
    renamed_onto_a_tab(&mut s, &root.join("checks"), &project, &mut lost);
    if PANICKED.load(Relaxed) {
        lost.push("something in the app panicked".into());
    }
    assert!(lost.is_empty(), "lost:\n{}", lost.join("\n"));

    drop(s);
    let _ = serve.kill();
    let _ = serve.wait();
}
