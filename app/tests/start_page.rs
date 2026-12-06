//! The main window's Start page (stage 2 of
//! `docs/design/done/welcome-to-main-window-plan.md`) on nsh's headless driver:
//! the main window opens on it instead of an empty project, Start on the
//! left and Recent on the right, stacked in a narrow window; Open Folder…
//! opens on the device in front; as a Start tab beside a project it lists
//! the project under Recent, a folder dropped on it opens on this Mac and a
//! Recent row opens its project in its place; other files go to Explore a
//! Table; closing the last project closes the window and brings Welcome
//! back (stage 3 of `docs/design/welcome-back-plan.md`); the check aid's
//! `start …` commands answer. Everything runs against a test-owned
//! sandhilld and a temporary home, so nothing of this Mac's settings is
//! touched.
//!
//! Skips (with a message) when sandhilld isn't built. A file of its own,
//! so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{px, size};
use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

fn file_url(path: &std::path::Path) -> String {
    format!("file://{}", path.display())
}

#[test]
fn the_start_page_opens_projects_and_comes_back() {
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
    // R and Python's set-up was put off: no set-up row, and Welcome isn't
    // asked to open on it (`tests/guided.rs` checks the set-up).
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

    // Sandhill starts on Welcome since stage 2 of
    // `docs/design/welcome-back-plan.md`; the main window opens here on its
    // Start page, as it started before.
    let config = support::start_page_config(1400.0, 900.0);
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    // The main window opens on the Start page, not an empty project: the
    // crane, Start an Analysis with three choices (a project folder is
    // Open Folder…, beside them), and Recent saying what will show.
    app.wait_for_within("id:start-page", long).unwrap();
    app.wait_for_within("id:start-brand", long).unwrap();
    app.wait_for_within("id:start-side >> text:Start an Analysis", long)
        .unwrap();
    for choice in ["analysis-own-data", "analysis-a-table", "analysis-geo"] {
        app.wait_for_within(&format!("id:start-page >> id:{choice}"), long)
            .unwrap();
    }
    assert!(!app.screen().matches("id:analysis-a-folder").unwrap());
    app.wait_for_within("text:or drag folders here from Finder", long)
        .unwrap();
    app.wait_for_within(
        "id:recent-side >> text:Nothing open, running, pinned or explored yet",
        long,
    )
    .unwrap();
    app.wait_for_within("id:start-recent-empty >> text:Nothing here yet", long)
        .unwrap();
    // The empty Recent loses its buttons, which stand beside it.
    assert!(!app.screen().matches("id:recent-start-analysis").unwrap());
    // The title bar: the device's capsule and ☰; no +, search or column
    // buttons while the Start page is alone.
    app.wait_for_within("id:start-title-bar >> id:device-capsule", long)
        .unwrap();
    app.wait_for_within("id:start-title-bar >> id:main-menu", long)
        .unwrap();
    for gone in ["id:new-project", "id:toggle-left", "id:palette"] {
        assert!(!app.screen().matches(gone).unwrap(), "{gone}");
    }
    // Start is 380 wide, Recent 40 after it.
    {
        let s = app.screen();
        let b = |id: &str| s.layout(id).unwrap().unwrap().bounds;
        let (start, recent) = (b("id:start-side"), b("id:recent-side"));
        assert_eq!(start.size.width.0, 380.0, "{start:?}");
        let gap = recent.origin.x.0 - (start.origin.x.0 + start.size.width.0);
        assert!((gap - 40.0).abs() < 0.5, "{gap}");
        assert!(recent.size.width.0 <= 640.0, "{recent:?}");
    }
    // The ☰ menu: Open project…, Welcome, the device row and Appearance; no
    // panes to show.
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:mm-open", long).unwrap();
    app.wait_for_within("id:mm-welcome", long).unwrap();
    app.wait_for_within("id:mm-device", long).unwrap();
    assert!(!app.screen().matches("id:mm-middle").unwrap());
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:mm-open", long).unwrap();

    // The check aid: the page shows, on This Mac, nothing recent.
    std::fs::write(checks.join("commands"), "start state\n").unwrap();
    let log = checks.join("log");
    // Polled here: writing the log draws nothing, so the screen's waits
    // wouldn't look again.
    let answered = (0..600).any(|_| {
        let said = std::fs::read_to_string(&log).is_ok_and(|t| {
            t.contains(
                "did: start state: shows true, device local, page Analysis, step false, recent []",
            )
        });
        if !said {
            std::thread::sleep(Duration::from_millis(100));
        }
        said
    });
    assert!(
        answered,
        "the check aid's log: {}",
        std::fs::read_to_string(&log).unwrap_or_default()
    );

    // Other files dropped on the page go to Explore a Table, which takes
    // the page's width until its Back. Before any project opens: the last
    // project closing closes the window (stage 3 of
    // `docs/design/welcome-back-plan.md`), and the page goes with it.
    app.drop_files("id:start-page", vec![file_url(&notes)])
        .unwrap();
    app.wait_for_within("id:start-side >> text:Explore a Table", long)
        .unwrap();
    app.wait_for_within(
        "text:Sandhill explores CSV, TSV, text and Excel tables, including gzipped tables and tables in ZIP or TAR archives.",
        long,
    )
    .unwrap();
    app.wait_for_gone("id:recent-side", long).unwrap();
    app.press("id:start-side >> text:Back").unwrap();
    app.wait_for_within("id:recent-side", long).unwrap();

    // Below 900 points the sides stack, Start above Recent.
    app.set_viewport(size(px(720.0), px(900.0))).unwrap();
    app.wait_until("the sides stack", long, |s| {
        let b = |id: &str| s.layout(id).ok().flatten().map(|l| l.bounds);
        matches!((b("id:start-side"), b("id:recent-side")), (Some(start), Some(recent))
            if recent.origin.y.0 >= start.origin.y.0 + start.size.height.0)
    })
    .unwrap();
    app.set_viewport(size(px(1650.0), px(962.0))).unwrap();

    // Open Folder… opens on the device in front, in the Start page's
    // place.
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press("id:start-open-folder").unwrap();
    app.wait_for_within("text:Trust gbm?", long).unwrap();
    app.press("text:Open in Restricted Mode").unwrap();
    app.wait_for_within("text:analysis.R", long).unwrap();
    app.wait_for_within("id:project-capsule-gbm", long).unwrap();
    app.wait_for_gone("id:start-page", long).unwrap();

    // The page as a Start tab beside gbm (the `+` list's Start an
    // Analysis…), which lists gbm under Recent.
    let start_tab = |app: &mut Headless| {
        app.press("id:new-project").unwrap();
        app.wait_for_within("id:plus-start", long).unwrap();
        app.press("id:plus-start").unwrap();
        app.wait_for_within("id:start-page", long).unwrap();
    };
    start_tab(&mut app);
    let row = |folder: &std::path::Path| format!("id:project-{}", folder.display());
    app.wait_for_within(&format!("id:recent-side >> {}", row(&project)), long)
        .unwrap();

    // A folder dropped on the page opens as a project on this Mac, in its
    // place.
    app.drop_files("id:start-page", vec![file_url(&dropped)])
        .unwrap();
    app.wait_for_within("text:Trust atac?", long).unwrap();
    app.press("text:Open in Restricted Mode").unwrap();
    app.wait_for_within("text:peaks.bed", long).unwrap();
    app.wait_for_within("id:project-capsule-atac", long)
        .unwrap();
    app.wait_for_gone("id:start-page", long).unwrap();
    app.press("id:close-project-atac").unwrap();
    app.wait_for_gone("id:project-capsule-atac", long).unwrap();
    app.wait_for_within("text:analysis.R", long).unwrap();

    // A Recent row's press opens its project again (asking about trust
    // again if the folder is still to be decided).
    start_tab(&mut app);
    app.press(&format!("id:recent-side >> {}", row(&dropped)))
        .unwrap();
    app.wait_until("the project opens again", long, |s| {
        s.matches("text:peaks.bed").unwrap_or(false)
            || s.matches("text:Trust atac?").unwrap_or(false)
    })
    .unwrap();
    if app.screen().matches("text:Trust atac?").unwrap() {
        app.press("text:Open in Restricted Mode").unwrap();
    }
    app.wait_for_within("text:peaks.bed", long).unwrap();
    app.wait_for_gone("id:start-page", long).unwrap();

    // Closing the last project closes the window, and Welcome comes back,
    // its Recent listing both.
    app.press("id:close-project-atac").unwrap();
    app.wait_for_gone("id:project-capsule-atac", long).unwrap();
    app.press("id:close-project-gbm").unwrap();
    support::welcome_back(&mut app, long);
    for folder in [&project, &dropped] {
        app.wait_for_within(&format!("id:welcome-page >> {}", row(folder)), long)
            .unwrap();
    }

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
