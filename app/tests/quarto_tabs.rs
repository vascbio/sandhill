//! A Quarto page left for another tab and come back to, on nsh's headless
//! driver with a daemon and home of the test's own (Juanjose, 2026-12-22):
//! its unsaved text, its caret, how far it is scrolled, each chunk's Run
//! and the results under the code are as they were left, whichever way it
//! was hidden:
//!
//! - the Guide's tab, which takes the document's place over an editor that
//!   is only hidden;
//! - another file's tab, which takes the editor itself;
//! - another project, whose window body covers this one's.
//!
//! A chunk deleted before it was left comes back, with its result, by ⌘Z.
//! The results were saved by an earlier run, so no kernel is needed. Skips
//! (with a message) without `sandhilld`.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::time::Duration;

use nsh_core::geometry::{px, size};
use nsh_testing::Headless;
use sandhill_proto::{Call, GuidedKind, GuidedLanguage};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::recovery;

const LONG: Duration = Duration::from_secs(60);
const GENES: [&str; 6] = ["TP53", "BRCA1", "EGFR", "MYC", "GAPDH", "KLK3"];

/// A page several windows long: a chunk for each gene, text between them.
fn page() -> String {
    let mut text = String::from("---\ntitle: \"Six genes\"\njupyter: python3\n---\n\n");
    for gene in GENES {
        // Longer than the page is wide: lines wrap, as they do in a report.
        let methods = format!("Counts of {gene} in four samples, read twice. ").repeat(9);
        text += &format!(
            "## {gene}\n\n{methods}\n\n```{{python}}\n#| label: {gene}\n\
             print('{gene}')\n```\n\n"
        );
        for n in 1..=8 {
            text += &format!("{gene} note {n}.\n\n");
        }
    }
    text
}

/// The page's results as an earlier run left them, five lines each.
fn saved_results(project: &Path) {
    let cells: serde_json::Map<String, serde_json::Value> = GENES
        .iter()
        .map(|gene| {
            let output: String = (1..=5)
                .map(|n| format!("{gene} counted in sample {n}\n"))
                .collect();
            let cell = serde_json::json!({
                "code": format!("#| label: {gene}\nprint('{gene}')"),
                "language": "python",
                "kernel": "python3",
                "run": format!("earlier-{gene}"),
                "started_ms": 1_764_800_000_000_i64,
                "finished_ms": 1_764_800_000_400_i64,
                "status": "ok",
                "execution_count": 3,
                "outputs": [{"output_type": "stream", "name": "stdout", "text": output}]
            });
            ((*gene).to_string(), cell)
        })
        .collect();
    let folder = project.join(".long.qmd.out");
    std::fs::create_dir_all(&folder).unwrap();
    let index = serde_json::json!({
        "sandhill_outputs": 1, "document": "long.qmd", "cells": cells
    });
    std::fs::write(folder.join("index.json"), index.to_string()).unwrap();
}

fn texts(app: &Headless) -> String {
    format!("{:?}", app.screen().texts())
}

fn wait_for(app: &mut Headless, selector: &str) {
    app.wait_for_within(selector, LONG)
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
}

/// `selector`'s top, left and height on screen, when it is there.
fn place(app: &Headless, selector: &str) -> Option<[f32; 3]> {
    let b = app.screen().layout(selector).unwrap()?.bounds;
    Some([b.origin.y.0, b.origin.x.0, b.size.height.0])
}

/// What must be where it was: the caret, a chunk's Run and its result, and
/// the line typed and not saved.
const KEPT: [&str; 4] = [
    "id:quarto-page >> id:editor-caret",
    "id:run-line-EGFR",
    "text:/EGFR counted in sample 5/ >> nth=0",
    "text:/not saved yet/ >> nth=0",
];

fn places(app: &Headless) -> Vec<Option<[f32; 3]>> {
    KEPT.iter().map(|selector| place(app, selector)).collect()
}

/// The page is as it was left, `how`.
fn as_left(app: &mut Headless, left: &[Option<[f32; 3]>], how: &str) {
    wait_for(app, "id:quarto-page");
    let close = |now: &[Option<[f32; 3]>]| {
        now.iter().zip(left).all(|(now, left)| match (now, left) {
            (Some(now), Some(left)) => now.iter().zip(left).all(|(a, b)| (a - b).abs() < 1.0),
            _ => false,
        })
    };
    for _ in 0..50 {
        if close(&places(app)) {
            return;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    panic!(
        "{how}: of {KEPT:?}\nleft at {left:?}\nnow at  {:?}\n{}",
        places(app),
        texts(app)
    );
}

fn open_folder(app: &mut Headless, folder: &str) {
    app.on_pick_paths(vec![folder.into()]).unwrap();
    app.press_key("mod+o").unwrap();
}

#[test]
fn a_quarto_page_is_as_it_was_left_after_another_tab() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (home, state, lab) = (root.join("home"), root.join("state"), root.join("lab"));
    for folder in [&home, &lab] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let other = root.join("other project");
    std::fs::create_dir_all(&other).unwrap();
    let mut serve = recovery::serve(&exe, &home, &state, None);
    let counts = lab.join("counts.csv");
    std::fs::write(
        &counts,
        "gene,ctrl_1,ctrl_2,trt_1,trt_2\nENSG00000141510,120,98,300,280\n",
    )
    .unwrap();
    // A project with a Guide's tab.
    let project: String = recovery::call(
        &state.join("sandhilld.sock"),
        Call::GuidedCreate {
            language: GuidedLanguage::R,
            kind: GuidedKind::BulkRnaseq,
            parent: lab.to_string_lossy().into_owned(),
            name: "six genes".into(),
            inputs: vec![counts.to_string_lossy().into_owned()],
            sheet: None,
        },
    );
    let folder = Path::new(&project);
    std::fs::write(folder.join("long.qmd"), page()).unwrap();
    std::fs::write(folder.join("short.qmd"), "# Short\n\nNothing here.\n").unwrap();
    saved_results(folder);

    let mut app = recovery::open(&dir.app_daemon(&exe).unwrap(), &home, &state, &project);
    let app = &mut app;
    wait_for(app, "id:guide-header");
    app.set_viewport(size(px(1650.0), px(962.0))).unwrap();
    // Every pane, the project's files among them.
    app.press("id:layout-full").unwrap();
    wait_for(app, "id:tab-files");
    app.press("id:tab-files").unwrap();
    wait_for(app, "text:short.qmd");
    app.press("text:short.qmd").unwrap();
    wait_for(app, "text:Nothing here.");
    app.press("text:long.qmd").unwrap();
    wait_for(app, "id:run-line-TP53");

    // Three genes down, with their results above the caret; a line typed.
    app.type_text("id:quarto-page", "").unwrap();
    app.press_key("mod+up").unwrap();
    let line = page().lines().position(|l| l == "EGFR note 2.").unwrap();
    for _ in 0..line {
        app.press_key("down").unwrap();
    }
    app.type_text("id:quarto-page", "not saved yet ").unwrap();
    // Past the pause after which the chunks are read again.
    app.wait(Duration::from_millis(1200)).unwrap();
    for selector in KEPT {
        wait_for(app, selector);
    }
    let left = places(app);
    assert!(
        left.iter().flatten().all(|[_, _, height]| *height > 1.0),
        "{left:?}"
    );

    let file = "id:file-tab-long.qmd";
    app.press("id:guide-tab").unwrap();
    wait_for(app, "id:guide-header");
    app.wait(Duration::from_millis(500)).unwrap();
    app.press(file).unwrap();
    as_left(app, &left, "after the Guide's tab");

    app.press("id:file-tab-short.qmd").unwrap();
    wait_for(app, "text:Nothing here.");
    app.press(file).unwrap();
    as_left(app, &left, "after another file's tab");

    open_folder(app, &other.to_string_lossy());
    support::trust_project(app, LONG);
    wait_for(app, "id:project-capsule-other project");
    app.wait(Duration::from_millis(500)).unwrap();
    app.press("id:project-capsule-six genes").unwrap();
    as_left(app, &left, "after another project");

    // The caret is where the line goes on, and nothing was saved.
    app.type_text("id:quarto-page", "either").unwrap();
    wait_for(app, "text:/not saved yet either/ >> nth=0");
    assert_eq!(
        std::fs::read_to_string(folder.join("long.qmd")).unwrap(),
        page()
    );

    // A chunk deleted before the page was left: ⌘Z brings it back with its
    // result (Juanjose, 2026-12-23).
    let result = "text:/EGFR counted in sample 5/ >> nth=0";
    // The caret is on the second of the five rows EGFR's text wraps to.
    for _ in 0..5 {
        app.press_key("down").unwrap();
    }
    app.press_key("mod+left").unwrap();
    for _ in 0..4 {
        app.press_key("shift+down").unwrap();
    }
    app.press_key("backspace").unwrap();
    app.wait_for_gone(result, LONG).unwrap();
    app.wait(Duration::from_millis(1200)).unwrap();
    app.press("id:file-tab-short.qmd").unwrap();
    wait_for(app, "text:Nothing here.");
    app.press(file).unwrap();
    wait_for(app, "id:run-line-GAPDH");
    assert!(!app.screen().matches(result).unwrap());
    app.type_text("id:quarto-page", "").unwrap();
    app.press_key("mod+z").unwrap();
    wait_for(app, result);

    let _ = serve.kill();
    let _ = serve.wait();
}
