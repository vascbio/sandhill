//! The missing-packages bar and Install under an error, on nsh's headless
//! driver: a notebook importing a package that doesn't exist
//! (`sandhillnotapkg`, as the daemon's own test names it) gets the bar, and
//! running its cell gets Install under the error. Each opens today's review,
//! which is cancelled: nothing is ever installed. A test-owned sandhilld in
//! its own state folder, so Install Without Asking is off.
//!
//! Skips (with a message) when sandhilld isn't built or no Python kernel is
//! installed.

use std::process::Stdio;
use std::time::Duration;

use nsh_testing::Headless;

use crate::{common, support};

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
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    if support::python_kernel(&home).is_none() {
        return;
    }
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("analysis.py"), "import sandhillnotapkg\n").unwrap();
    std::fs::write(project.join("early.py"), "import helpers\n").unwrap();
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
    // Not trusted yet: neither R nor Python runs to say what is installed,
    // so the answer may be wrong. Trusting the folder asks again.
    app.wait_for_within("id:trust-folder", long).unwrap();
    app.press("text:Open in Restricted Mode").unwrap();
    app.wait_for_gone("id:trust-folder", long).unwrap();
    app.press("text:early.py").unwrap();
    let early = "text:This script uses helpers, which isn't installed. Install it?";
    app.wait_for_within(early, long).unwrap();
    std::fs::write(project.join("helpers.py"), "").unwrap();
    app.press("id:restricted-chip").unwrap();
    support::trust_project(&mut app, long);
    app.wait_for_gone("id:document-missing-packages", long)
        .expect("the bar still says what it said before the folder was trusted");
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
    let _ = serve.kill();
    let _ = serve.wait();
}
