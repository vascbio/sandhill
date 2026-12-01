//! The quit card, including saving the shown and parked tabs before quitting.
//! Each run uses a test-owned daemon and home.

#![cfg(target_os = "macos")]

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use nsh_core::element::Root;
use nsh_core::geometry::{px, size};
use nsh_core::platform::Os;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

#[test]
fn quit_from_the_card_with_clean_and_edited_tabs() {
    let exe = std::env::var_os("SANDHILL_DAEMON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/debug/sandhilld")
        });
    if !exe.exists() {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let project = root.join("project");
    let files = [
        ("parked.txt", "one"),
        ("clean.txt", "two"),
        ("shown.txt", "three"),
    ];
    std::fs::create_dir_all(&project).unwrap();
    for (file, text) in files {
        std::fs::write(project.join(file), text).unwrap();
    }
    support::settings_already_asked(&home, &project);
    let mut serve = Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", &home)
        .env("SANDHILL_SOCKET", &socket)
        .envs(common::daemon_env(dir.path(), false))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    // SAFETY: This is the only test in this process.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, false);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
    }
    sandhill::init().unwrap();
    let wait = Duration::from_secs(10);
    for edited in [false, true] {
        let mut config = EngineConfig::new(Root::of::<sandhill::App>());
        config.environment.os = Os::MacOs;
        config.viewport = size(px(1400.0), px(900.0));
        let mut app = Headless::start(config).unwrap();
        app.on_pick_paths(vec![project.clone()]).unwrap();
        app.press_key("mod+o").unwrap();
        app.wait_for_within("id:trust-folder", wait).unwrap();
        app.press("text:Open in Restricted Mode").unwrap();
        for (file, text) in files {
            // The tree's row: the second time round, the project comes back
            // with its tabs (question 446), whose names are pressable too.
            let name = format!("id:file-{file}");
            app.wait_for_within(&name, wait).unwrap();
            app.press(&name).unwrap();
            app.wait_for_within(&format!("text:{text}"), wait).unwrap();
            if edited && file != "clean.txt" {
                app.type_text("id:document", "edited ").unwrap();
                app.wait_for_within(&format!("text:edited {text}"), wait)
                    .unwrap();
            }
        }
        for (file, _) in files {
            app.wait_for_within(&format!("id:file-tab-{file}"), wait)
                .unwrap();
        }

        app.quit_request().unwrap();
        app.wait_for_within("text:Quit Sandhill?", wait).unwrap();
        // The card floats on the shared surface (white in light, as the
        // headless driver draws; it was the panel's grey) over a faint dim
        // (the shared rules).
        let card = app.screen().view_style("id:quit-card").unwrap().unwrap();
        assert_eq!(card.background_color, Some(0xFFFFFFFF), "{card:?}");
        app.press("id:quit-cancel").unwrap();
        app.wait_for_gone("id:quit-card", wait).unwrap();
        assert!(!app.quit());

        app.quit_request().unwrap();
        app.wait_for_within("id:quit-card", wait).unwrap();
        let button = if edited {
            "id:quit-stop-all-and-quit"
        } else {
            "id:quit-keep-running-and-quit"
        };
        app.press(button).unwrap();
        let start = Instant::now();
        while !app.quit() {
            assert!(
                start.elapsed() < wait,
                "quit stalled (edited tabs: {edited})"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        for (file, text) in files {
            let contents = std::fs::read_to_string(project.join(file)).unwrap();
            if edited && file != "clean.txt" {
                assert_eq!(contents, format!("edited {text}"));
            } else {
                assert_eq!(contents, text);
            }
        }
        drop(app);
        if !edited {
            assert!(
                serve.try_wait().unwrap().is_none(),
                "keep running leaves the daemon up"
            );
        }
    }
    let start = Instant::now();
    while serve.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < wait, "stop all left the daemon running");
        std::thread::sleep(Duration::from_millis(20));
    }
}
