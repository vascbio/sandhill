//! Stage 4 of `docs/design/done/welcome-to-main-window-plan.md` on nsh's
//! headless driver: a start after a quit with nothing open (the saved list
//! empty), before R and Python's first set-up, is the main window on its
//! Start page with the "Set up R and Python" row; Welcome doesn't open by
//! itself (question 431). Set Up… opens the set-up on its first step, and
//! the row shows until a choice is made (Set up later here: nothing is
//! installed). Closing the window asks the quit question; quitting with
//! nothing open saves an empty list, so the next start is the Start page
//! again.
//!
//! Everything runs against a test-owned sandhilld and a temporary home.
//! Skips (with a message) when sandhilld isn't built. A file of its own,
//! so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{px, size};
use nsh_core::platform::Os;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::{Value, json};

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
fn a_first_start_shows_the_start_page_and_its_set_up_row() {
    let Some(exe) = sandhilld() else {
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
    let mut serve = std::process::Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", &home)
        .envs(common::daemon_env(dir.path(), false))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, false);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    sandhill::init().unwrap();

    let mut config = EngineConfig::new(nsh_core::element::Root::of::<sandhill::App>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1650.0), px(962.0));
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    // The Start page, with its set-up row once This Mac's R and Python are
    // read; only the main window is open.
    app.wait_for_within("id:start-page", long).unwrap();
    app.wait_for_within("id:start-set-up-row >> text:Set up R and Python", long)
        .unwrap();
    let opened = app.window_ids().unwrap();
    assert!(!opened.iter().any(|w| w == "welcome"), "{opened:?}");
    // Still there a moment later: nothing takes the set-up elsewhere.
    app.wait(Duration::from_millis(500)).unwrap();
    assert!(app.screen().matches("id:start-set-up-row").unwrap());
    assert_eq!(app.window_ids().unwrap(), opened);

    // Set Up…: the set-up's first step, in Welcome.
    app.press("id:start-set-up").unwrap();
    app.wait_for_within("text:Set up R and Python · Step 1 of 3", long)
        .unwrap();
    assert!(app.window_ids().unwrap().iter().any(|w| w == "welcome"));
    // Set up later is a choice: the row goes.
    app.press("id:setup-later").unwrap();
    wait_settings(&home, |s| s["environmentSetupDeferred"] == true);
    app.wait_for_gone("id:start-set-up-row", long).unwrap();
    app.wait_for_within("id:start-page", long).unwrap();

    // Closing the main window asks the quit question; quitting with
    // nothing open saves an empty list: the Start page next time.
    app.press_window_close("main").unwrap();
    app.wait_for_within("id:quit-card >> text:Quit Sandhill?", long)
        .unwrap();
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
