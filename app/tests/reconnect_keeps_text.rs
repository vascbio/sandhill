//! Unsaved text outlives the connection to the device (Juanjose,
//! 2026-12-23), on nsh's headless driver with a daemon and home of the
//! test's own:
//!
//! - the daemon gone, then Reconnect: a script shown with unsaved text and
//!   Markdown behind it come back with their text, caret, folds, scrolling
//!   and undo, and a notebook with its unsaved cell and its own kernel, the
//!   variables still there. Before, all of it was gone;
//! - Reconnect while connected saves every unsaved tab first. Before, only
//!   the one shown.
//!
//! Skips (with a message) when sandhilld isn't built; the kernel's part
//! when the test Python has no ipykernel.

#![cfg(target_os = "macos")]

use std::fs;
use std::time::Duration;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::document::{check, unsaved};
use support::left::{self, KINDS, LONG, SOON, Screen, contents, goes_on, work_in};

const NOTEBOOK: &str = "kernel.ipynb";

/// Shows `file`'s tab, once it is there.
fn pick(s: &mut Screen, file: &str) {
    let tab = format!("id:file-tab-{file}");
    s.wait_for(&tab);
    s.app.press(&tab).unwrap();
}

/// Runs the notebook's cell `index` and waits for `output`.
fn run(s: &mut Screen, index: usize, output: &str) {
    let editor = format!("id:cell-{index}");
    s.app.type_text(&editor, "").unwrap();
    s.keys("shift+enter", 1);
    s.wait_for(&format!("id:cells >> text:/^{output}$/"));
}

#[test]
fn unsaved_text_outlives_the_connection() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    // As the daemon names it (/var is /private/var).
    let root = dir.path().canonicalize().unwrap();
    let project = root.join("airway");
    fs::create_dir_all(project.join(".sandhill")).unwrap();
    let home = root.join("home");
    fs::create_dir_all(&home).unwrap();
    let python = support::python_kernel(&home).is_some();
    if !python {
        eprintln!("skipping the kernel: the test Python has no ipykernel");
    }
    fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\nr = \"detect\"\npython = \"detect\"\n",
    )
    .unwrap();
    let (script, notes) = (&KINDS[0], &KINDS[1]);
    for kind in [script, notes] {
        fs::write(project.join(kind.file), contents(kind.file)).unwrap();
    }
    let cell = |id: &str, source: &str| {
        serde_json::json!({"id": id, "cell_type": "code", "metadata": {},
            "execution_count": null, "outputs": [], "source": source})
    };
    let notebook = serde_json::json!({
        "cells": [cell("set", "depth = 41\nprint('set')"), cell("read", "print(depth)")],
        "nbformat": 4, "nbformat_minor": 5,
        "metadata": {"kernelspec":
            {"name": "python3", "display_name": "Python 3", "language": "python"}}
    });
    fs::write(project.join(NOTEBOOK), notebook.to_string()).unwrap();
    fs::write(project.join("other.txt"), "nothing here\n").unwrap();
    let (mut s, mut serve) = left::start(&dir, &root, &exe, &project);
    s.say("open other.txt");
    s.wait_for("text:/^nothing here$/");

    s.say(&format!("open {NOTEBOOK}"));
    s.wait_for("id:cell-1");
    if python {
        run(&mut s, 0, "set");
    }
    s.app.type_text("id:cell-1", "").unwrap();
    s.keys("cmd+down", 1);
    s.app.type_text("id:cell-1", " # UNSAVED").unwrap();
    s.wait_for("id:cell-1 >> text:/UNSAVED/");
    let behind = work_in(&mut s, notes);
    let shown = work_in(&mut s, script);

    // The daemon goes, and the device is connected again.
    serve.kill().unwrap();
    serve.wait().unwrap();
    s.app.wait(Duration::from_millis(1500)).unwrap();
    let mut lost = Vec::new();
    s.say("device-menu reconnect");
    // The project is there again.
    s.app.wait_for_gone("text:other.txt", LONG).ok();
    s.wait_for("text:other.txt");
    s.wait_for("id:file-tab-de.R");
    s.compare(script, &shown.stands, "shown, after Reconnect", &mut lost);
    for file in [notes.file, NOTEBOOK] {
        if !unsaved(&s.checks, &mut s.sent, file) {
            lost.push(format!("{file}: its tab after Reconnect"));
        }
    }
    assert!(lost.is_empty(), "lost:\n{}", lost.join("\n"));
    goes_on(&mut s, script, &shown, &mut lost);
    pick(&mut s, notes.file);
    s.compare(notes, &behind.stands, "behind, after Reconnect", &mut lost);
    goes_on(&mut s, notes, &behind, &mut lost);
    pick(&mut s, NOTEBOOK);
    s.wait_for("id:cell-1 >> text:/UNSAVED/");
    if python {
        // The same kernel: the variable from before is there.
        run(&mut s, 1, "41");
    }
    let on_disk = fs::read_to_string(project.join(script.file)).unwrap();
    assert_eq!(on_disk, contents(script.file), "nothing was written");

    // Connected, Reconnect saves them all first.
    let now = |s: &mut Screen, file: &str| {
        pick(s, file);
        s.wait_for("id:document");
        s.doc().text
    };
    let texts = [notes, script].map(|kind| (kind.file, now(&mut s, kind.file)));
    s.say("device-menu reconnect");
    for (file, text) in &texts {
        support::wait_outside(&mut s.app, "the save", SOON, || {
            fs::read_to_string(project.join(file)).unwrap() == *text
        });
    }
    support::wait_outside(&mut s.app, "the notebook's save", SOON, || {
        fs::read_to_string(project.join(NOTEBOOK))
            .unwrap()
            .contains("UNSAVED")
    });
    s.wait_for("id:document >> text:/row TP53 1/");
    let shown = check(&s.checks, &mut s.sent, "file-tabs", "file-tabs:");
    assert!(!shown.contains("(unsaved)"), "{shown}");
    assert!(lost.is_empty(), "lost:\n{}", lost.join("\n"));

    drop(s);
}
