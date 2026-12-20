//! The missing-packages bar offering the project's own setup, on nsh's
//! headless driver: a notebook importing a package that isn't installed
//! (`sandhillnotapkg`), in a project carrying a requirements.txt that isn't
//! set up, gets "Set Up This Project's Packages…" in the bar. Its review
//! shows in the bar and is cancelled: nothing is ever set up. A test-owned
//! sandhilld in its own state folder. Its own file, so its own process (the
//! test sets HOME and the daemon's variables).
//!
//! Skips (with a message) when sandhilld isn't built or no Python kernel is
//! installed.

#![cfg(target_os = "macos")]

use std::process::Stdio;
use std::time::Duration;

use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

#[test]
fn a_project_package_file_is_offered_in_the_bar() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    if support::python_kernel(&home).is_none() {
        eprintln!("skipping: python3 cannot import ipykernel");
        return;
    }
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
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
    std::fs::write(project.join("requirements.txt"), "sandhillnotapkg\n").unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("JUPYTER_PATH", home.join("jupyter"))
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
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let config = support::app_config(1400.0, 900.0);
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    support::open_project(&mut app, &project, long);
    app.wait_for_within("text:analysis.ipynb", long).unwrap();
    support::trust_project(&mut app, long);
    if app
        .wait_for_within("id:settings-cancel", Duration::from_secs(5))
        .is_ok()
    {
        app.press("id:settings-cancel").unwrap();
    }

    // The notebook: the bar offers the versions the project saved.
    app.press("text:analysis.ipynb").unwrap();
    app.wait_for_within("id:run-0", long).unwrap();
    let offer = "text:Some packages this document needs are missing. Set up the versions saved in requirements.txt?";
    app.wait_for_within(offer, long).unwrap();
    app.wait_for_within("text:Set Up This Project's Packages…", long)
        .unwrap();
    // Its review shows in the bar, in place of the offer; Cancel brings the
    // offer back. The setup's own button is never pressed.
    app.press("id:missing-install").unwrap();
    app.wait_for_gone(offer, long).unwrap();
    app.wait_for_within("id:document-missing-packages", long)
        .unwrap();
    // The review shows "Working out the setup…" with a Cancel of its own
    // until the daemon's plan comes, then is drawn again with the plan, a
    // new Cancel and Set Up. A press on the first Cancel as the plan comes
    // reaches a button that is gone and does nothing (19 of 40 in a trial
    // that held the daemon back), so Cancel is pressed once the plan shows.
    app.wait_for_within("id:project-packages-run", long)
        .unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_within(offer, long).unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
