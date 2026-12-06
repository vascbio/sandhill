//! Welcome's Start group, back since stage 1 of
//! `docs/design/welcome-back-plan.md`, on nsh's headless driver: Welcome
//! opens on Recent and, with nothing recent on this Mac, moves to Start an
//! Analysis by itself, but not once a page was picked; an empty Recent
//! offers Start an Analysis and Open Folder…; Start an Analysis has its
//! fourth choice again, A project folder, which opens the folder window
//! and the project in the main window; a folder dropped on Welcome opens
//! as a project on this Mac, and another file opens Explore a Table there,
//! with Start an Analysis still selected; asking Welcome for Recent or
//! Start an Analysis shows its own page, not the main window's Start page.
//! Everything runs against a test-owned sandhilld and a temporary home, so
//! nothing of this Mac's settings is touched.
//!
//! Skips (with a message) when sandhilld isn't built. A file of its own,
//! so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

fn file_url(path: &Path) -> String {
    format!("file://{}", path.display())
}

/// The check aid's commands so far, one more appended.
fn command(checks: &Path, sent: &mut Vec<String>, line: &str) {
    sent.push(line.to_string());
    std::fs::write(checks.join("commands"), sent.join("\n") + "\n").unwrap();
}

/// Whether a row of Welcome's sidebar is the raised, selected one (white in
/// light, as the headless driver draws).
fn raised(app: &Headless, id: &str) -> bool {
    app.screen()
        .view_style(&format!("id:welcome-sidebar >> id:{id}"))
        .ok()
        .flatten()
        .is_some_and(|s| s.background_color == Some(0xFFFFFFFF))
}

/// Waits until `id` is the sidebar's selected row.
fn wait_raised(app: &mut Headless, id: &str) {
    for _ in 0..600 {
        if raised(app, id) {
            return;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    panic!("{id} never became the selected row");
}

/// Something in Welcome's page column.
fn page(selector: &str) -> String {
    format!("id:welcome-page >> {selector}")
}

#[test]
fn welcome_holds_recent_and_start_an_analysis_again() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    // The home resolved, as the app resolves it (`/var` is a link).
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let checks = root.join("checks");
    std::fs::create_dir_all(&checks).unwrap();
    // R and Python's set-up was put off, so Welcome isn't asked to open on
    // it.
    std::fs::create_dir_all(home.join(".sandhill/app")).unwrap();
    std::fs::write(
        home.join(".sandhill/app/gpui.json"),
        r#"{"environmentSetupDeferred":true}"#,
    )
    .unwrap();
    let project = root.join("projects/gbm");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("analysis.R"), "x <- 1\n").unwrap();
    let dropped = root.join("projects/atac");
    std::fs::create_dir_all(&dropped).unwrap();
    std::fs::write(dropped.join("peaks.bed"), "chr1\t1\t2\n").unwrap();
    // Not a table: Explore a Table takes it, and says what it explores.
    let notes = root.join("notes.json");
    std::fs::write(&notes, "{}\n").unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &socket,
    );
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("SANDHILL_CHECKS", &checks);
        support::set_daemon(&dir, &exe, &state, false);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    sandhill::init().unwrap();

    let config = support::app_config(1400.0, 900.0);
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);
    let mut sent = Vec::new();

    // The main window starts on its Start page until stage 2; Welcome
    // isn't open.
    app.wait_for_within("id:start-page", long).unwrap();
    assert!(!app.window_ids().unwrap().iter().any(|w| w == "welcome"));

    // ---- Welcome brought up with no page asked: Recent, then Start an
    // Analysis once This Mac says nothing is recent ----
    command(&checks, &mut sent, "welcome show");
    app.wait_for_within("id:welcome-sidebar >> id:sidebar-start", long)
        .unwrap();
    wait_raised(&mut app, "page-analysis");
    app.wait_for_within(&page("text:What do you have?"), long)
        .unwrap();
    // Its four choices, A project folder among them again.
    for choice in [
        "analysis-own-data",
        "analysis-a-table",
        "analysis-a-folder",
        "analysis-geo",
    ] {
        app.wait_for_within(&page(&format!("id:{choice}")), long)
            .unwrap();
    }
    app.wait_for_within(
        &page("text:Open it as a project, with everything Sandhill has."),
        long,
    )
    .unwrap();

    // ---- Recent picked: it stays, empty, with its two buttons ----
    app.press("id:welcome-sidebar >> id:page-projects").unwrap();
    wait_raised(&mut app, "page-projects");
    app.wait_for_within(&page("id:recent-empty"), long).unwrap();
    app.wait_for_within(&page("text:Nothing here yet"), long)
        .unwrap();
    app.wait_for_within(&page("id:recent-start-analysis"), long)
        .unwrap();
    app.wait_for_within(&page("id:recent-open-folder"), long)
        .unwrap();
    // This Mac's projects are read again as Recent shows; nothing recent,
    // but Recent was picked, so Welcome doesn't move.
    app.wait(Duration::from_millis(1500)).unwrap();
    assert!(raised(&app, "page-projects"));
    assert!(!raised(&app, "page-analysis"));

    // ---- Its Start an Analysis: Welcome's own page ----
    app.press(&page("id:recent-start-analysis")).unwrap();
    wait_raised(&mut app, "page-analysis");
    app.wait_for_within(&page("id:analysis-a-folder"), long)
        .unwrap();

    // ---- A project folder: the folder window, then the project in the
    // main window, Welcome stepping aside ----
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press(&page("id:analysis-a-folder")).unwrap();
    app.wait_for_within("text:Trust gbm?", long).unwrap();
    app.press("text:Open in Restricted Mode").unwrap();
    app.wait_for_within("text:analysis.R", long).unwrap();
    let hidden = |app: &mut Headless| {
        app.window_state("welcome")
            .unwrap()
            .is_none_or(|s| !s.visible)
    };
    for _ in 0..100 {
        if hidden(&mut app) {
            break;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    assert!(hidden(&mut app), "Welcome is still in front");

    // ---- Asking Welcome for Recent shows its own Recent, the project
    // listed and open ----
    command(&checks, &mut sent, "welcome show");
    command(&checks, &mut sent, "welcome page recent");
    wait_raised(&mut app, "page-projects");
    let row = format!("id:project-{}", project.display());
    app.wait_for_within(&page(&row), long).unwrap();
    app.wait_for_within(&page(&format!("{row} >> text:Open")), long)
        .unwrap();
    assert!(!app.screen().matches("id:start-page").unwrap());

    // ---- A folder dropped on Welcome opens as a project on this Mac ----
    app.drop_files("id:welcome-page", vec![file_url(&dropped)])
        .unwrap();
    app.wait_for_within("text:Trust atac?", long).unwrap();
    app.press("text:Open in Restricted Mode").unwrap();
    app.wait_for_within("text:peaks.bed", long).unwrap();
    app.wait_for_within("id:project-capsule-atac", long)
        .unwrap();

    // ---- Another file dropped on Welcome: Explore a Table, in Welcome,
    // with Start an Analysis still selected ----
    command(&checks, &mut sent, "welcome show");
    app.wait_for_within("id:welcome-sidebar", long).unwrap();
    app.drop_files("id:welcome-page", vec![file_url(&notes)])
        .unwrap();
    app.wait_for_within(&page("text:Explore a Table"), long)
        .unwrap();
    app.wait_for_within(
        &page("text:Sandhill explores CSV, TSV, text and Excel tables, including gzipped tables and tables in ZIP or TAR archives."),
        long,
    )
    .unwrap();
    wait_raised(&mut app, "page-analysis");
    assert!(!app.screen().matches("id:start-page").unwrap());

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
