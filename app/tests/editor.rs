//! The code editor on nsh's headless driver: find and replace across a
//! notebook's cells, the outline of a script, the document's size, and,
//! where Python's language server answers, completion with its badges.
//!
//! Skips (with a message) when sandhilld isn't built. Colours are not
//! checked here (the driver reads texts): `src/editor/colour.rs`'s tests
//! check them, and the check aid's pictures show them.

#![cfg(target_os = "macos")]

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{point, px, size};
use nsh_core::platform::Os;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

fn sandhilld() -> Option<PathBuf> {
    let path = std::env::var_os("SANDHILL_DAEMON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/debug/sandhilld")
        });
    path.exists().then_some(path)
}

#[test]
fn find_the_outline_and_completion_in_scripts_and_cells() {
    let Some(exe) = sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("cells.ipynb"),
        serde_json::json!({
            "cells": [
                {"cell_type": "markdown", "id": "intro", "metadata": {}, "source": "# Counting"},
                {"cell_type": "code", "id": "one", "metadata": {}, "outputs": [],
                 "execution_count": null, "source": "counts = [1, 2]\nprint(counts)"},
                {"cell_type": "code", "id": "two", "metadata": {}, "outputs": [],
                 "execution_count": null, "source": "import os\ntotal = sum(counts)"}
            ],
            "metadata": {"kernelspec": {"name": "python3", "language": "python"}},
            "nbformat": 4, "nbformat_minor": 5
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        project.join("analysis.R"),
        "# Load ----\ncounts <- read.csv(\"counts.csv\")\ncpm <- function(x) {\n  x / sum(x)\n}\n",
    )
    .unwrap();
    std::fs::write(
        project.join("scroll.ipynb"),
        serde_json::json!({
            "cells": [
                {"cell_type": "code", "id": "long", "metadata": {}, "execution_count": 1,
                 "source": "print('long output')", "outputs": [{
                    "output_type": "stream", "name": "stdout", "text": "Long output\n".repeat(120)
                 }]},
                {"cell_type": "markdown", "id": "after", "metadata": {},
                 "source": "# After the output\n\n".repeat(35)}
            ],
            "metadata": {"kernelspec": {"name": "python3", "language": "python"}},
            "nbformat": 4, "nbformat_minor": 5
        })
        .to_string(),
    )
    .unwrap();
    let mut serve = std::process::Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .envs(common::daemon_env(dir.path(), true))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    // SAFETY: this test is the only one in its process that reads them.
    // The app's settings (questions asked, choices) go to the test's home.
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, true);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();
    let mut config = EngineConfig::new(nsh_core::element::Root::of::<sandhill::App>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1400.0), px(900.0));
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    app.wait_for_within("text:File → Open Folder… (⌘O) to open a project.", long)
        .unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("text:cells.ipynb", long).unwrap();
    // Trusted, so the language servers may start.
    app.wait_for_within("id:trust-folder", long).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_gone("id:trust-folder", long).unwrap();

    // Find across the notebook's cells: "counts" is in both code cells.
    app.press("text:cells.ipynb").unwrap();
    app.wait_for_within("id:cell-1", long).unwrap();
    // Its kernel list is the one kernel picker: kernels grouped by
    // language, or "No kernels found" with R and Python offered.
    app.press("id:kernel-picker").unwrap();
    app.wait_for_within("id:kernel-menu", long).unwrap();
    app.wait_until("the kernels, or the offer of R and Python", long, |s| {
        s.matches("id:kernel-menu >> id:kernel-menu-r-and-python")
            .unwrap_or(false)
            || s.matches("id:kernel-menu >> text:Python").unwrap_or(false)
    })
    .unwrap();
    app.press("id:kernel-picker").unwrap();
    app.wait_for_gone("id:kernel-menu", long).unwrap();
    app.press_key("mod+f").unwrap();
    app.wait_for_within("id:find-query", long).unwrap();
    app.type_text("id:find-query", "counts").unwrap();
    app.wait_for_within("text:1 of 3", long).unwrap();
    app.press_key("mod+g").unwrap();
    app.press_key("mod+g").unwrap();
    app.wait_for_within("text:2 of 3", long).unwrap();
    app.press("id:find-next").unwrap();
    app.wait_for_within("text:3 of 3", long).unwrap();
    // Whole words only: still three, counted from the first again; case:
    // none for "Counts".
    app.press("text:Word").unwrap();
    app.wait_for_within("text:1 of 3", long).unwrap();
    app.press("text:Aa").unwrap();
    app.type_text("id:find-query", "C").unwrap();
    app.wait_for_within("text:No matches", long).unwrap();
    app.press("id:find-close").unwrap();
    app.wait_for_gone("id:find-query", long).unwrap();

    // The outline lists the notebook's heading: the outline button in the
    // editor's bar opens it (the bar names no file since 2026-11-29; its
    // name's chevron opened it too), and there is none.
    assert!(!app.screen().matches("id:jump-file").unwrap());
    app.press("id:outline-button").unwrap();
    app.wait_for_within("id:outline-filter", long).unwrap();
    app.wait_for_within("text:Counting", long).unwrap();
    // It floats on the shared surface (white in light, as the headless
    // driver draws), and a filter that finds nothing says so.
    let surface = app
        .screen()
        .view_style("id:outline-popup")
        .unwrap()
        .unwrap();
    assert_eq!(surface.background_color, Some(0xFFFFFFFF), "{surface:?}");
    app.type_text("id:outline-filter", "zzzz").unwrap();
    app.wait_for_within("id:outline-empty >> text:Nothing matches", long)
        .unwrap();
    app.press("id:outline-button").unwrap();
    app.wait_for_gone("id:outline-filter", long).unwrap();

    // A script: its size, and its outline's section and function; a row
    // goes there.
    app.press("text:analysis.R").unwrap();
    app.wait_for_within("text:6 ln", long).unwrap();
    app.press("id:outline-button").unwrap();
    app.wait_for_within("text:Load", long).unwrap();
    app.wait_for_within("text:cpm", long).unwrap();
    app.press("id:outline-cpm").unwrap();
    app.wait_for_gone("id:outline-filter", long).unwrap();

    // R's typing helpers in the script: ⌥- types `<- `, ⇧⌘M `|> `, and
    // Return inside an open call lines up under its first argument.
    // (The script is still open from the outline's check, the caret at the
    // start of `cpm`'s line.)
    app.wait_for_within("id:document", long).unwrap();
    app.type_text("id:document", "y").unwrap();
    app.press_key("alt+-").unwrap();
    app.wait_for_within("text:y <- cpm <- function(x) {", long)
        .unwrap();
    app.type_text("id:document", "c(1,").unwrap();
    app.press_key("enter").unwrap();
    app.type_text("id:document", "2) ").unwrap();
    app.press_key("shift+mod+m").unwrap();
    app.wait_for_within("text:y <- c(1,", long).unwrap();
    app.wait_for_within("text:       2) |> cpm <- function(x) {", long)
        .unwrap();

    // Completion from Python's language server, when it answers here: Tab
    // after `os.pa` lists `path`, with its badge.
    // The notebook's title bar tab: the script stays open in its own tab,
    // its edits kept (no save question, as today's tabs).
    app.press("id:file-tab-cells.ipynb").unwrap();
    app.wait_for_within("id:cell-2", long).unwrap();
    app.wait_for_within("id:file-tab-analysis.R", long).unwrap();
    // Put the expression after the import so the server knows what os is.
    app.type_text("id:cell-2", "").unwrap();
    app.press_key("mod+down").unwrap();
    app.type_text("id:cell-2", "\nos.pa").unwrap();
    app.wait_for_within("text:os.pa", long).unwrap();
    app.press_key("escape").unwrap();
    app.press_key("tab").unwrap();
    match app.wait_for_within("text:path", Duration::from_secs(30)) {
        Ok(_) => {
            app.wait_for_within("text:M", long).unwrap();
            app.press("text:path").unwrap();
            app.wait_for_within("text:os.path", long).unwrap();
        }
        Err(_) => eprintln!("skipping completion: no answer from Python's language server"),
    }

    app.press("text:scroll.ipynb").unwrap();
    app.wait_for_within("id:output-content-long", long).unwrap();
    let offsets = |app: &Headless| {
        let top = |selector| {
            app.screen()
                .layout(selector)
                .unwrap()
                .unwrap()
                .bounds
                .origin
                .y
        };
        let output = top("id:outputs-long");
        (output, top("id:output-content-long") - output)
    };
    let (output_top, content_top) = offsets(&app);
    let wheel = |app: &mut Headless, delta| {
        app.wheel("id:outputs-long", point(px(0.0), px(delta)))
            .unwrap();
    };
    wheel(&mut app, 80.0);
    assert_eq!(offsets(&app), (output_top, content_top - px(80.0)));
    wheel(&mut app, 3000.0);
    let (still, end) = offsets(&app);
    assert_eq!(still, output_top);
    assert!(end < content_top - px(80.0));
    wheel(&mut app, 80.0);
    assert_eq!(offsets(&app), (output_top - px(80.0), end));

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
