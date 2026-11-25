//! The Packages pane on nsh's headless driver: a Python session started in
//! the Console, its installed packages listed and filtered, and Install
//! with a name showing today's confirmation, which is left unanswered, so
//! nothing is installed. A test-owned sandhilld in its own state folder.
//!
//! Skips (with a message) when sandhilld isn't built or no Python kernel is
//! installed. It never reaches PyPI or CRAN for updates.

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
fn packages_list_filter_and_the_install_review() {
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
    std::fs::write(project.join("notes.md"), "# Notes\n").unwrap();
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
    // The app's settings (questions asked, choices) go to a home of the
    // test's own, never this Mac's user's; the daemon, already started,
    // keeps the real one, so it finds the installed kernels.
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
    app.wait_for_within("text:notes.md", long).unwrap();
    app.wait_for_within("id:trust-folder", long).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_gone("id:trust-folder", long).unwrap();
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
    support::stop_app_daemons(&state);
    let _ = serve.kill();
    let _ = serve.wait();
}
