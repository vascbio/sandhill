//! Changes made on disk reach the open Files tree through a test daemon.
#![cfg(target_os = "macos")]

use std::fs;
use std::process::Stdio;
use std::time::Duration;

use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

#[test]
fn external_changes_reach_the_files_pane_without_refresh() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    let project = dir.path().join("project");
    fs::create_dir(&home).unwrap();
    fs::create_dir_all(project.join("notes")).unwrap();
    fs::write(project.join("notes/start.txt"), "").unwrap();
    support::settings_already_asked(&home, &project);
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null()),
        &state.join("sandhilld.sock"),
    );
    // SAFETY: this is the only test in the process. The app's runtime
    // starts after its home and daemon have been set.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("SANDHILL_APPEARANCE", "light");
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        support::set_daemon(&dir, &exe, &state, false);
    }
    sandhill::init().unwrap();
    let mut app = Headless::start(support::app_config(1650.0, 962.0)).unwrap();
    let start = Duration::from_secs(60);
    let updates = Duration::from_secs(8);
    app.wait_for_within("id:welcome-sidebar", start).unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    support::trust_project(&mut app, start);
    app.wait_for_within("id:file-notes", start).unwrap();
    app.press("id:file-notes").unwrap();
    app.wait_for_within("id:file-notes/start.txt", start)
        .unwrap();
    let selected = app.screen().view_style("id:file-notes").unwrap().unwrap();

    // Write to disk directly, with no Sandhill action to refresh the tree.
    fs::write(project.join("outside.txt"), "from disk\n").unwrap();
    fs::create_dir(project.join("notes/outside folder")).unwrap();
    app.wait_for_within("id:file-outside.txt", updates).unwrap();
    app.wait_for_within("id:file-notes/outside folder", updates)
        .unwrap();
    assert_eq!(
        app.screen()
            .view_style("id:file-notes")
            .unwrap()
            .unwrap()
            .background_color,
        selected.background_color
    );

    fs::rename(
        project.join("notes/outside folder"),
        project.join("notes/renamed"),
    )
    .unwrap();
    fs::remove_file(project.join("outside.txt")).unwrap();
    app.wait_for_within("id:file-notes/renamed", updates)
        .unwrap();
    app.wait_for_gone("id:file-notes/outside folder", updates)
        .unwrap();
    app.wait_for_gone("id:file-outside.txt", updates).unwrap();

    for i in 0..1_000 {
        fs::write(project.join(format!("notes/entry-{i:04}.txt")), "").unwrap();
    }
    app.wait_for_within("id:file-notes/entry-0000.txt", updates)
        .unwrap();
    app.scroll("id:files-scroll", nsh_core::geometry::px(600.0))
        .unwrap();
    let anchor = "id:file-notes/entry-0035.txt";
    let top = |app: &Headless| {
        let row = app.screen().layout(anchor).unwrap().unwrap();
        assert!(!row.hidden && !row.clipped);
        row.bounds.origin.y.0
    };
    let before = top(&app);
    // Add a row above the viewport, plus one in view below the anchor
    // so the test can tell when the new listing arrived.
    fs::write(project.join("notes/entry-0010a.txt"), "").unwrap();
    fs::write(project.join("notes/entry-0040a.txt"), "").unwrap();
    app.wait_for_within("id:file-notes/entry-0040a.txt", updates)
        .unwrap();
    let after = top(&app);
    assert!(
        (after - before).abs() < 1.0,
        "the visible row shifted from {before} to {after}"
    );

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
