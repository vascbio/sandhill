//! The missing-packages bar and Install under an error, on nsh's headless
//! driver: a notebook importing a package that doesn't exist
//! (`sandhillnotapkg`, as the daemon's own test names it) gets the bar, and
//! running its cell gets Install under the error. Each opens today's review,
//! which is cancelled: nothing is ever installed. A test-owned sandhilld in
//! its own state folder, so Install Without Asking is off.
//!
//! Skips (with a message) when sandhilld isn't built or no Python kernel is
//! installed.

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

fn assert_full_offer(app: &Headless, prompt: &str) {
    let layout = |selector: &str| app.screen().layout(selector).unwrap().unwrap();
    let bar = layout("id:document-missing-packages").bounds;
    for selector in [prompt, "id:missing-not-now", "id:missing-install"] {
        let control = layout(selector);
        assert!(
            !control.clipped && !control.hidden,
            "{selector}: {control:?}"
        );
        assert_eq!(bar.intersect(&control.bounds), control.bounds, "{selector}");
    }
}

#[test]
fn a_missing_package_is_offered_in_the_bar_and_under_its_error() {
    let Some(exe) = sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    if !has_python_kernel() {
        eprintln!("skipping: no Python kernel (python3) is installed");
        return;
    }
    let dir = common::tempdir().unwrap();
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("analysis.py"), "import sandhillnotapkg\n").unwrap();
    std::fs::write(
        project.join("analysis.ipynb"),
        serde_json::json!({
            "cells": [
                {"cell_type": "code", "id": "load", "metadata": {}, "outputs": [],
                 "execution_count": null, "source": "import sandhillnotapkg"}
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
    unsafe {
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
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("text:analysis.ipynb", long).unwrap();
    app.wait_for_within("id:trust-folder", long).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_gone("id:trust-folder", long).unwrap();
    if app
        .wait_for_within("id:settings-cancel", Duration::from_secs(5))
        .is_ok()
    {
        app.press("id:settings-cancel").unwrap();
    }

    // The notebook: the bar names what its code uses that isn't installed.
    let offer = "text:This notebook uses sandhillnotapkg, which isn't installed. Install it?";
    app.press("text:analysis.ipynb").unwrap();
    app.wait_for_within("id:run-0", long).unwrap();
    app.wait_for_within(offer, long).unwrap();
    assert_full_offer(&app, offer);
    // Install… shows the review first; Cancel leaves it, and the offer
    // stays.
    app.press("id:missing-install").unwrap();
    app.wait_for_within("id:missing-review", long).unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("id:missing-review", long).unwrap();
    app.wait_for_within("id:missing-install", long).unwrap();
    // Not Now puts the bar away.
    app.press("id:missing-not-now").unwrap();
    app.wait_for_gone("id:document-missing-packages", long)
        .unwrap();

    // Its cell, run: Install under the error, which asks first too.
    app.press("id:run-0").unwrap();
    app.wait_for_within("id:install-error-package", Duration::from_secs(120))
        .unwrap();
    app.press("id:install-error-package").unwrap();
    app.wait_for_within("id:missing-review", long).unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("id:missing-review", long).unwrap();
    app.wait_for_within("id:install-error-package", long)
        .unwrap();

    // A script has a fixed editor below the notice, unlike the notebook.
    let offer = "text:This script uses sandhillnotapkg, which isn't installed. Install it?";
    app.press("text:analysis.py").unwrap();
    app.wait_for_within(offer, long).unwrap();
    assert_full_offer(&app, offer);

    drop(app);
    support::stop_app_daemons(&state);
    let _ = serve.kill();
    let _ = serve.wait();
}
