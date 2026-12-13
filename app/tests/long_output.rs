//! A long output drawn in pieces (`docs/design/performance-plan.md`, phase
//! 3; Juanjose, 2026-12-13, Q1281), on nsh's headless driver with a home, a
//! daemon and a Python kernel of the test's own: a notebook's saved output
//! of 3,000 lines and the Console's of 2,000.
//!
//! Only the pieces near the screen have views, the output keeps its whole
//! length in the scroll view around it, scrolling brings later pieces in,
//! the pieces select together, and the whole text is kept for copies that
//! reach past the views. In the Console the transcript still ends at the
//! prompt and a letter typed after a press in the output goes to it.
//!
//! The selection itself is macOS's and the driver has none: a drag, three
//! clicks, Select All and Shift+Cmd+Up and Down were checked in the app
//! with the check aid's `selected` (what Copy would take) against the
//! printed file, and are in the plan.
//!
//! Skips (with a message) without sandhilld, or without a Python with
//! ipykernel (`SANDHILL_TEST_PYTHON` or `tests/.venv`).

#![cfg(target_os = "macos")]

use std::{process::Stdio, time::Duration};

use nsh_core::geometry::{point, px};
use nsh_platform_macos::long_text;
use nsh_testing::Headless;
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// The pieces on screen: the texts that are whole lines of `row N`.
fn pieces(screen: &nsh_testing::Screen) -> Vec<String> {
    screen
        .texts()
        .iter()
        .filter(|t| t.starts_with("row ") && t.contains('\n'))
        .map(|t| (*t).to_string())
        .collect()
}

/// The first row number of the piece that starts latest.
fn latest(screen: &nsh_testing::Screen) -> usize {
    pieces(screen)
        .iter()
        .filter_map(|p| p.lines().next()?.strip_prefix("row ")?.parse().ok())
        .max()
        .unwrap_or(0)
}

#[test]
fn a_long_output_is_drawn_in_pieces_and_copies_whole() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let Some(python) = common::python_with_ipykernel() else {
        eprintln!("skipping: no Python with ipykernel");
        return;
    };
    let temp = common::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    let project = root.join("project");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let jupyter = root.join("jupyter");
    for folder in [&home, &project, &jupyter] {
        std::fs::create_dir_all(folder).unwrap();
    }
    support::write_kernelspec(
        &jupyter,
        "long-test-python",
        json!({"argv": [python, "-m", "ipykernel_launcher", "-f", "{connection_file}"],
               "display_name": "Long Test Python", "language": "python"}),
    );
    std::fs::create_dir_all(project.join(".sandhill")).unwrap();
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\npython = \"long-test-python\"\n",
    )
    .unwrap();
    let printed: String = (0..3000).map(|i| format!("row {i}\n")).collect();
    std::fs::write(
        project.join("long.ipynb"),
        json!({
            "cells": [
                {"cell_type": "code", "id": "big", "metadata": {}, "execution_count": 1,
                 "source": "for i in range(3000): print('row', i)", "outputs": [{
                    "output_type": "stream", "name": "stdout", "text": printed
                 }]},
                {"cell_type": "code", "id": "small", "metadata": {}, "execution_count": 2,
                 "source": "print('short')", "outputs": [{
                    "output_type": "stream", "name": "stdout", "text": "short one\n".repeat(120)
                 }]}
            ],
            "metadata": {"kernelspec": {"name": "python3", "language": "python"}},
            "nbformat": 4, "nbformat_minor": 5
        })
        .to_string(),
    )
    .unwrap();
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("JUPYTER_PATH", &jupyter)
            .envs(common::daemon_env(temp.path(), false))
            .stdin(Stdio::null())
            .stderr(log),
        &socket,
    );
    // This is the only test in its process.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&temp, &exe, &state, false);
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let config = support::app_config(1650.0, 962.0);
    let mut app = Headless::start(config).unwrap();
    let wait = Duration::from_secs(60);
    let slow = Duration::from_secs(120);
    support::open_project(&mut app, &project, wait);
    support::trust_project(&mut app, wait);

    // The notebook's saved output: its first lines show, in a few pieces
    // of the sixty.
    app.press("text:long.ipynb").unwrap();
    app.wait_for_within("id:output-content-big", wait).unwrap();
    app.wait_until("the first piece", wait, |s| {
        pieces(s).iter().any(|p| p.starts_with("row 0\nrow 1\n"))
    })
    .unwrap();
    let shown = pieces(app.screen());
    assert!(
        (1..=8).contains(&shown.len()),
        "{} pieces have views",
        shown.len()
    );
    for piece in &shown {
        assert_eq!(piece.lines().count(), sandhill::long_output::PIECE_LINES);
        assert!(!piece.ends_with('\n'));
    }
    // A short output stays one text.
    assert!(app.screen().shows("short one\n".repeat(120).trim_end()));
    // The output is as long as all of its lines, in a box that scrolls.
    let height = |app: &Headless, selector: &str| {
        app.screen()
            .layout(selector)
            .unwrap()
            .unwrap()
            .bounds
            .size
            .height
            .0
    };
    let whole = height(&app, "id:output-content-big");
    // A line of code at the default size (the sizes are the window's
    // own signals, which a test can't read).
    let line = 20.0;
    assert!(
        (2900.0 * line..3100.0 * line).contains(&whole),
        "{whole} points for 3,000 lines of {line}"
    );
    assert!(height(&app, "id:outputs-big") <= sandhill::look::OUTPUT_MAX_HEIGHT + 1.0);
    // The pieces select together, and each says which piece it is: the
    // whole text is kept for copies under the same number.
    assert!(
        app.screen()
            .in_selectable_view("text:/^row 0\\nrow 1\\n/")
            .unwrap()
    );
    let copies = (1..64)
        .find(|id| {
            app.screen()
                .matches(&format!("id:{}", long_text::piece_id(*id, 0)))
                .unwrap_or(false)
        })
        .expect("the first piece's view names its text");
    assert_eq!(
        long_text::whole(copies).as_deref(),
        Some(printed.trim_end())
    );
    // From the middle of row 7 in the first piece to row 2,999's end, as
    // a selection from one to the other copies it: every row between,
    // though most have no view.
    let between = long_text::between(copies, (0, 45), (59, u32::MAX)).unwrap();
    assert!(between.starts_with(" 7\nrow 8\n"), "{:?}", &between[..20]);
    assert!(between.ends_with("row 2998\nrow 2999"));
    assert_eq!(between.lines().count(), 2993);

    // Scrolled far down its box, later pieces have the views.
    app.wheel("id:outputs-big", point(px(0.0), px(line * 2000.0)))
        .unwrap();
    app.wait_until("a later piece", wait, |s| latest(s) >= 1900)
        .unwrap();
    let shown = pieces(app.screen());
    assert!(shown.len() <= 12, "{} pieces have views", shown.len());
    // The box's length didn't jump: the same lines, measured or not.
    let after = height(&app, "id:output-content-big");
    assert!((after - whole).abs() <= line * 2.0, "{whole} then {after}");

    // The Console: 2,000 lines from the kernel. The transcript ends at
    // the prompt, so the output's last piece shows.
    app.press("id:tab-console").unwrap();
    app.press("id:tab-variables").unwrap();
    app.wait_for_within(
        "id:console-empty >> id:start-offered-kernel >> text:/^Start Python /",
        wait,
    )
    .unwrap();
    app.press("id:console-empty >> id:start-offered-kernel")
        .unwrap();
    app.wait_for_within("id:console-input", wait).unwrap();
    app.wait_for_within("text:No variables yet.", slow).unwrap();
    app.type_text(
        "id:console-input",
        "print('\\n'.join('line %d' % i for i in range(2000)))",
    )
    .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:console-runs >> text:/line 1999$/", slow)
        .unwrap();
    let console: Vec<String> = app
        .screen()
        .texts()
        .iter()
        .filter(|t| t.starts_with("line ") && t.contains('\n'))
        .map(|t| (*t).to_string())
        .collect();
    assert!(
        (1..=8).contains(&console.len()),
        "{} pieces have views",
        console.len()
    );
    assert!(
        app.screen()
            .in_selectable_view("id:console-runs >> text:/line 1999$/")
            .unwrap()
    );
    // A letter typed after a press in the run goes to the prompt
    // (Juanjose, 2026-12-03), with the long output under its code. (The
    // driver presses only what takes presses: the code. A press in the
    // output itself was checked in the app.)
    app.press("id:console-runs >> text:/range\\(2000\\)/")
        .unwrap();
    app.press_key("q").unwrap();
    app.wait_until("q at the prompt", wait, |s| {
        s.input_text("id:console-input").unwrap() == Some("q")
    })
    .unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
