//! The Packages pane on nsh's headless driver: a Python session started in
//! the Console, its installed packages listed and filtered, and Install
//! with a name showing today's confirmation, which is left unanswered, so
//! nothing is installed. A test-owned sandhilld in its own state folder.
//!
//! Skips (with a message) when sandhilld isn't built or no Python kernel is
//! installed. It never reaches PyPI or CRAN for updates.

#![cfg(target_os = "macos")]

use std::process::Stdio;
use std::time::Duration;

use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

#[test]
fn packages_list_filter_and_the_install_review() {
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
    std::fs::write(project.join("notes.md"), "# Notes\n").unwrap();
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
    app.wait_for_within("text:notes.md", long).unwrap();
    support::trust_project(&mut app, long);
    // The settings card may ask once; Not now.
    if app
        .wait_for_within("id:settings-cancel", Duration::from_secs(5))
        .is_ok()
    {
        app.press("id:settings-cancel").unwrap();
    }

    // Before a session: what to do.
    app.press("id:tab-packages").unwrap();
    app.wait_for_within(
        "text:Start R or Python in the Console, and its installed packages show here.",
        long,
    )
    .unwrap();

    // A Python session in the Console: its packages, ipykernel among them.
    app.press("id:tab-console").unwrap();
    app.press("id:console-kernel").unwrap();
    app.wait_for_within("id:kernel-python3", long).unwrap();
    app.press("id:kernel-python3").unwrap();
    app.wait_for_within("id:pkg-ipykernel", Duration::from_secs(120))
        .unwrap();
    app.wait_until("the count of installed packages", long, |s| {
        s.texts().iter().any(|t| t.ends_with(" installed"))
    })
    .unwrap();

    // The filter keeps names, then titles, with what was typed: ipykernel
    // first, then those whose title names it.
    app.type_text("id:packages-filter", "ipykern").unwrap();
    app.wait_until("the filter narrows the list", long, |s| {
        let rows: Vec<std::sync::Arc<str>> = s
            .layout_nodes()
            .iter()
            .filter_map(|n| n.test_id.clone())
            .filter(|id| {
                id.starts_with("pkg-")
                    && !id.starts_with("pkg-remove-")
                    && !id.starts_with("pkg-update-")
            })
            .collect();
        !rows.is_empty() && rows.len() < 10 && rows.iter().any(|id| &**id == "pkg-ipykernel")
    })
    .unwrap();

    // A name that isn't one says so.
    app.press("id:install-packages").unwrap();
    app.wait_for_within("id:packages-names", long).unwrap();
    app.type_text("id:packages-names", "not a name!").unwrap();
    app.press("id:install-go").unwrap();
    app.wait_for_within("text:Type package names, separated by spaces.", long)
        .unwrap();

    // Install… with a name: today's review, with the command and the verb,
    // left unanswered.
    app.clear("id:packages-names").unwrap();
    app.type_text("id:packages-names", "tqdm").unwrap();
    app.press("id:install-go").unwrap();
    app.wait_for_within("id:packages-review", long).unwrap();
    app.wait_until(
        "the review's command or why not",
        Duration::from_secs(120),
        |s| {
            s.texts().iter().any(|t| {
                t.starts_with("Install tqdm") || t.contains("can't") || t.contains("couldn't")
            })
        },
    )
    .unwrap();
    assert!(
        !app.shows("Installing tqdm…"),
        "nothing runs before the review is answered"
    );

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
