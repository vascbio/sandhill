//! The device capsule's menu on nsh's headless driver, against a
//! test-owned sandhilld in its own state folder: the devices, USAGE and
//! its rings (one opens its details in the menu's place), the device's
//! header, Restart sandhilld (this Mac's running daemon offers it rather
//! than Reconnect and Disconnect), the sandhilld log, and the KERNELS list
//! once a kernel runs. Then Disconnect (through the check aid, as this
//! Mac's menu offers it only while connecting), Connect, and Restart
//! sandhilld, all on the test's own daemon: the project and its document
//! come back each time. Its own file, so its own process (the test sets
//! HOME and the daemon's variables). A daemon Restart starts is in the
//! test's state folder, so the folder's clean-up stops it.
//!
//! Skips (with a message) when sandhilld isn't built; the KERNELS part
//! only when no Python kernel is installed.

#![cfg(target_os = "macos")]

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{px, size};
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

fn has_python_kernel() -> bool {
    std::process::Command::new("jupyter")
        .args(["kernelspec", "list"])
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("python3"))
}

#[test]
fn the_device_menu_measures_and_lists_the_device() {
    let Some(exe) = sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let project = dir.path().join("project");
    std::fs::create_dir_all(project.join(".sandhill")).unwrap();
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\nr = \"detect\"\npython = \"detect\"\n",
    )
    .unwrap();
    std::fs::write(
        project.join("first.ipynb"),
        serde_json::json!({
            "cells": [
                {"cell_type": "code", "id": "hello", "metadata": {}, "outputs": [],
                 "execution_count": null, "source": "print('hello from the kernel')"}
            ],
            "metadata": {"kernelspec": {"name": "python3", "language": "python", "display_name": "Python 3"}},
            "nbformat": 4, "nbformat_minor": 5
        })
        .to_string(),
    )
    .unwrap();
    let mut serve = std::process::Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    // SAFETY: this test is the only one in its process that reads them.
    // The app's settings go to a home of the test's own; the daemon, already
    // started, keeps the real one, so it finds the installed kernels.
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let checks = dir.path().join("checks");
    std::fs::create_dir_all(&checks).unwrap();
    unsafe {
        std::env::set_var("SANDHILL_NEXT_CHECKS", &checks);
        std::env::set_var("HOME", &home);
        std::env::set_var("SANDHILL_DAEMON", &exe);
        // Today's Sandhill.app open on this Mac must not cover the test's
        // window with "Sandhill is open too" (other_app.rs).
        std::env::set_var("SANDHILL_OTHER_BUNDLE", "dev.sandhill.test.never-running");
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill_next::init().unwrap();

    let mut config = EngineConfig::new(nsh_core::element::Root::of::<sandhill_next::App>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1400.0), px(900.0));
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    app.wait_for_within("text:File → Open Folder… (⌘O) to open a project.", long)
        .unwrap();

    // The menu: this Mac's row, Open on Another Device…, USAGE and its
    // rings once measured, the header, the actions and the version.
    app.press("id:device-capsule").unwrap();
    app.wait_for_within("id:device-menu", long).unwrap();
    app.wait_for_within("id:device-menu >> text:/· 1 project$/", long)
        .unwrap();
    app.wait_for_within("text:Open on Another Device…", long)
        .unwrap();
    app.wait_for_within("id:device-usage >> text:USAGE", long)
        .unwrap();
    // The rings come first (window.md, 2026-11-23), above the devices.
    let top = |screen: &nsh_testing::Screen, id: &str| {
        screen
            .layout_nodes()
            .iter()
            .find(|n| n.test_id.as_deref() == Some(id))
            .map(|n| n.bounds.origin.y.0)
            .unwrap_or_else(|| panic!("no {id}"))
    };
    let (usage_y, device_y) = (
        top(app.screen(), "device-usage"),
        top(app.screen(), "device-local"),
    );
    assert!(
        usage_y < device_y,
        "USAGE at {usage_y}, the devices at {device_y}"
    );
    for ring in ["usage-cpu", "usage-mem", "usage-disk"] {
        app.wait_for_within(&format!("id:{ring}"), long).unwrap();
    }
    app.wait_for_within("id:usage-cpu >> text:CPU", long)
        .unwrap();
    app.wait_for_within("id:usage-mem >> text:Memory", long)
        .unwrap();
    app.wait_for_within("id:device-usage >> text:/^Memory: .+ used$/", long)
        .unwrap();
    app.wait_for_within("id:device-header >> text:Running", long)
        .unwrap();
    app.wait_for_within("id:device-header >> text:/· sandhilld \\S+ · up /", long)
        .unwrap();
    app.wait_for_within("id:c-restart >> text:Restart sandhilld", long)
        .unwrap();
    for other in ["id:c-reconnect", "id:c-disconnect", "id:c-connect"] {
        assert_eq!(
            app.screen().matches(other),
            Ok(false),
            "this Mac's running daemon offers Restart sandhilld, not {other}"
        );
    }
    app.wait_for_within("id:c-resources >> text:Manage resources and storage…", long)
        .unwrap();
    app.wait_for_within("id:c-log >> text:Open the sandhilld log", long)
        .unwrap();
    app.wait_for_within("id:device-menu >> text:/^Sandhill \\d/", long)
        .unwrap();

    // A ring opens its details in the menu's place; Escape closes them.
    app.press("id:usage-cpu").unwrap();
    app.wait_for_within("id:res-pop", long).unwrap();
    app.wait_for_gone("id:device-menu", long).unwrap();
    app.wait_for_within("id:res-pop >> text:CPU", long).unwrap();
    app.wait_for_within("id:res-pop >> text:/cores$/", long)
        .unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:res-pop", long).unwrap();

    // The sandhilld log, read from the test's own daemon.
    app.press("id:device-capsule").unwrap();
    app.wait_for_within("id:c-log", long).unwrap();
    app.press("id:c-log").unwrap();
    app.wait_for_within("id:log-card", long).unwrap();
    app.wait_for_gone("id:device-menu", long).unwrap();
    app.wait_for_within("id:log-card >> text:sandhilld log on This Mac", long)
        .unwrap();
    app.wait_for_gone("id:log-card >> text:Loading…", long)
        .unwrap();
    app.wait_for_within("id:log-text", long).unwrap();
    app.press("id:log-close").unwrap();
    app.wait_for_gone("id:log-card", long).unwrap();

    // A running kernel shows under KERNELS, with the document using it.
    if has_python_kernel() {
        app.on_pick_paths(vec![project.clone()]).unwrap();
        app.press_key("mod+o").unwrap();
        app.wait_for_within("text:first.ipynb", long).unwrap();
        app.wait_for_within("id:trust-folder", long).unwrap();
        app.press("id:trust-folder").unwrap();
        app.wait_for_gone("id:trust-folder", long).unwrap();
        if app
            .wait_for_within("id:settings-cancel", Duration::from_secs(5))
            .is_ok()
        {
            app.press("id:settings-cancel").unwrap();
        }
        app.press("text:first.ipynb").unwrap();
        app.wait_for_within("id:run-0", long).unwrap();
        app.press("id:run-0").unwrap();
        app.wait_for_within("text:hello from the kernel", Duration::from_secs(120))
            .unwrap();
        app.press("id:device-capsule").unwrap();
        app.wait_for_within("id:device-kernels >> text:KERNELS", long)
            .unwrap();
        app.wait_for_within("id:device-kernels >> text:/^Python/", long)
            .unwrap();
        // The notebook using it (and the Console, which joins it).
        app.wait_for_within(
            "id:device-kernels >> text:/^first\\.ipynb(, Console)?$/",
            long,
        )
        .unwrap();
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:device-menu", long).unwrap();
    } else {
        eprintln!("skipping the KERNELS part: no Python kernel (python3) is installed");
    }
    let python = has_python_kernel();

    // Disconnect: the daemon stays, the menu offers Connect, and usage
    // isn't measured.
    std::fs::write(checks.join("commands"), "device-menu disconnect\n").unwrap();
    app.press("id:device-capsule").unwrap();
    app.wait_for_within("id:device-header >> text:Disconnected", long)
        .unwrap();
    app.wait_for_within("id:c-connect >> text:Connect", long)
        .unwrap();
    app.wait_for_gone("id:device-usage", long).unwrap();
    app.wait_for_gone("id:c-restart", long).unwrap();
    assert!(serve.try_wait().unwrap().is_none(), "the daemon goes on");
    // The window empties, as today's: no document, no files.
    if python {
        app.wait_for_gone("id:run-0", long).unwrap();
    }
    app.wait_for_gone("text:first.ipynb", long).unwrap();

    // Connect: running again, the project and its document back.
    app.press("id:c-connect").unwrap();
    app.wait_for_gone("id:device-menu", long).unwrap();
    app.press("id:device-capsule").unwrap();
    app.wait_for_within("id:device-header >> text:Running", long)
        .unwrap();
    app.wait_for_within("id:c-restart", long).unwrap();
    app.wait_for_within("id:usage-cpu", long).unwrap();
    if python {
        app.wait_for_within("id:device-kernels >> text:/^Python/", long)
            .unwrap();
        // The document came back on the new connection, in its kernel.
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:device-menu", long).unwrap();
        app.wait_for_within("id:run-0", long).unwrap();
        app.press("id:run-0").unwrap();
        app.wait_for_within("text:Output [2]", long).unwrap();
        app.press("id:device-capsule").unwrap();
        app.wait_for_within("id:c-restart", long).unwrap();
    }

    // Restart sandhilld: the test's own daemon stops, a new one starts in
    // its state folder, and the window connects to it.
    app.press("id:c-restart").unwrap();
    app.wait_for_gone("id:device-menu", long).unwrap();
    let first = std::cell::RefCell::new(serve);
    app.wait_until("the test's daemon stopped", long, |_| {
        first
            .borrow_mut()
            .try_wait()
            .is_ok_and(|status| status.is_some())
    })
    .unwrap();
    let mut serve = first.into_inner();
    app.press("id:device-capsule").unwrap();
    app.wait_for_within("id:device-header >> text:Running", long)
        .unwrap();
    // A new daemon: up for seconds only.
    app.wait_for_within("id:device-header >> text:/· up \\d+ s$/", long)
        .unwrap();
    app.wait_for_within("id:usage-cpu", long).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:device-menu", long).unwrap();
    if python {
        // Kernels outlive their daemon: the new one takes them back, and
        // the document runs in its kernel again.
        app.wait_for_within("id:run-0", long).unwrap();
        app.press("id:run-0").unwrap();
        app.wait_for_within("text:Output [3]", long).unwrap();
    }

    drop(app);
    support::stop_app_daemons(&state);
    let _ = serve.kill();
    let _ = serve.wait();
}
