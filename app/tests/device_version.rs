//! A Linux device's version beside its name (Juanjose, 2026-12-15), on
//! nsh's headless driver against a test-owned sandhilld that reads a
//! made-up os-release (`SANDHILL_TEST_OS_RELEASE`, debug builds only) and
//! so reports Linux: "Ubuntu 24.04" in muted small text beside the name in
//! the title bar's device switch, the device menu's list of devices and
//! the ☰ menu's device row; the header's grey line already starts with it.
//! Its own file, so its own process (the test sets HOME and the daemon's
//! variables).
//!
//! Skips (with a message) when sandhilld isn't built.

#![cfg(target_os = "macos")]

use std::process::Stdio;
use std::time::Duration;

use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

#[test]
fn a_linux_device_shows_its_version_beside_its_name() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    // A made-up os-release: never a real device's.
    let release = dir.path().join("os-release");
    std::fs::write(
        &release,
        "PRETTY_NAME=\"Ubuntu 24.04\"\nNAME=\"Ubuntu\"\nVERSION_ID=\"24.04\"\nID=ubuntu\n",
    )
    .unwrap();
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let project = dir.path().join("project");
    std::fs::create_dir_all(project.join(".sandhill")).unwrap();
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\nr = \"detect\"\npython = \"detect\"\n",
    )
    .unwrap();
    std::fs::write(project.join("notes.md"), "# Notes\n").unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("SANDHILL_TEST_OS_RELEASE", &release)
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &socket,
    );
    let checks = dir.path().join("checks");
    std::fs::create_dir_all(&checks).unwrap();
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("SANDHILL_CHECKS", &checks);
        std::env::set_var("HOME", &home);
        std::env::set_var("SANDHILL_TEST_OS_RELEASE", &release);
        support::set_daemon(&dir, &exe, &state, false);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let mut app = Headless::start(support::app_config(1400.0, 900.0)).unwrap();
    let long = Duration::from_secs(60);
    support::open_project(&mut app, &project, long);
    support::trust_project(&mut app, long);
    if app
        .wait_for_within("id:settings-cancel", Duration::from_secs(5))
        .is_ok()
    {
        app.press("id:settings-cancel").unwrap();
    }

    // The device switch: the name, then the version, muted and small.
    app.wait_for_within("id:device-capsule >> text:Ubuntu 24.04", long)
        .unwrap();
    let name = app
        .screen()
        .span_style("id:device-capsule >> text:This Mac")
        .unwrap();
    let version = app
        .screen()
        .span_style("id:device-capsule >> text:Ubuntu 24.04")
        .unwrap();
    assert!(app.screen().matches("id:device-version").unwrap());
    // Small, as the capsule's name is, and muted.
    assert_eq!(version.font_size, name.font_size);
    assert_ne!(version.color, name.color, "the version is muted");

    // The device menu: this Mac's row says it too, beside its name, and
    // the header's grey line starts with it, as before, once only.
    app.press("id:device-capsule").unwrap();
    app.wait_for_within(
        "id:device-rows >> id:device-local >> text:This Mac · 1 project",
        long,
    )
    .unwrap();
    app.wait_for_within(
        "id:device-rows >> id:device-local >> text:Ubuntu 24.04",
        long,
    )
    .unwrap();
    app.wait_for_within(
        "id:device-header >> text:/^Ubuntu 24\\.04 · sandhilld /",
        long,
    )
    .unwrap();
    assert_eq!(
        app.screen()
            .count("id:device-header >> text:Ubuntu 24.04")
            .unwrap(),
        0,
        "the header names it in its grey line only"
    );
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:device-menu", long).unwrap();

    // The ☰ menu's device row.
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:mm-device >> text:Ubuntu 24.04", long)
        .unwrap();
    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
