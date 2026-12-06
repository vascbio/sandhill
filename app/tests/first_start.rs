//! Stage 2 of `docs/design/done/welcome-back-plan.md` on nsh's headless driver:
//! a first start, before R and Python's first set-up, is Welcome alone,
//! which moves by itself to R and Python's set-up on its first step, Start
//! → R and Python selected, as before 2026-12-01 (from then to 2026-12-06
//! the main window's Start page offered it in a row, question 431). Set up
//! later is a choice: it is saved, and Welcome goes on to Start an
//! Analysis, nothing being recent. Closing Welcome alone asks the quit
//! question there, and quitting leaves the saved list of open projects as
//! it was.
//!
//! Everything runs against a test-owned sandhilld and a temporary home.
//! Skips (with a message) when sandhilld isn't built. A file of its own,
//! so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use nsh_testing::Headless;
use serde_json::{Value, json};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

fn read_json(path: &Path) -> Value {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

fn wait_settings(home: &Path, ok: impl Fn(&Value) -> bool) {
    let file = home.join(".sandhill/app/gpui.json");
    for _ in 0..200 {
        if ok(&read_json(&file)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("settings never became as expected: {}", read_json(&file));
}

#[test]
fn a_first_start_is_welcome_offering_r_and_pythons_set_up() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let app_dir = home.join(".sandhill/app");
    std::fs::create_dir_all(&app_dir).unwrap();
    // The last quit had nothing open; no choice of where R and Python come
    // from, and Set up later not chosen.
    let windows = app_dir.join("gpui-windows.json");
    std::fs::write(&windows, json!({"windows": []}).to_string()).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &socket,
    );
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, &state, false);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    sandhill::init().unwrap();

    let config = support::app_config(1650.0, 962.0);
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    // Welcome alone: once This Mac's R and Python are read, it moves to
    // their set-up's first step, R and Python the row selected (white in
    // light, as the headless driver draws).
    app.wait_for_within("id:welcome-sidebar >> id:sidebar-start", long)
        .unwrap();
    app.wait_for_within("text:Set up R and Python · Step 1 of 3", long)
        .unwrap();
    app.wait_for_within("text:Use what's on this computer", long)
        .unwrap();
    app.wait_for_within("text:Everything in one folder", long)
        .unwrap();
    // Its words name Welcome again (stage 5 of
    // `docs/design/done/welcome-back-plan.md`).
    app.wait_for_within(
        "text:You can also set up later from R and Python in Welcome.",
        long,
    )
    .unwrap();
    let row = app
        .screen()
        .view_style("id:welcome-sidebar >> id:page-ready")
        .unwrap()
        .unwrap();
    assert_eq!(row.background_color, Some(0xFFFFFFFF), "{row:?}");
    let opened = app.window_ids().unwrap();
    assert_eq!(opened, ["welcome"], "only Welcome opens");

    // Set up later is a choice: it is saved, and Welcome goes on to Start
    // an Analysis, as nothing is recent.
    app.press("id:setup-later").unwrap();
    wait_settings(&home, |s| s["environmentSetupDeferred"] == true);
    app.wait_for_within("text:What do you have?", long).unwrap();
    app.wait_for_gone("text:Set up R and Python · Step 1 of 3", long)
        .unwrap();

    // Closing Welcome alone asks the quit question, in Welcome; quitting
    // leaves the saved list as it was.
    app.press_window_close("welcome").unwrap();
    app.wait_for_within("id:quit-card >> text:Quit Sandhill?", long)
        .unwrap();
    assert!(!app.window_ids().unwrap().iter().any(|w| w == "main"));
    app.press("id:quit-keep-running-and-quit").unwrap();
    let start = std::time::Instant::now();
    while !app.quit() {
        assert!(start.elapsed() < long, "Sandhill didn't quit");
        app.wait(Duration::from_millis(50)).unwrap();
    }
    assert_eq!(read_json(&windows), json!({"windows": []}));

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
