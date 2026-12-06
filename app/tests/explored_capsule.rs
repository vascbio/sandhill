//! A table explored in Sandhill's own storage, on nsh's headless driver:
//! its project capsule in the main window's title bar goes by the table's
//! name ("de_results"), as its keep question names it, not by the id its
//! folder in Sandhill's storage is named with (Juanjose, 2026-12-06,
//! question 772). Against a test-owned sandhilld and a temporary home.
//!
//! Skips (with a message) when sandhilld isn't built. A file of its own,
//! so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::process::Stdio;
use std::time::Duration;

use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// The test ids of the title bar's project capsules.
fn capsules(app: &Headless) -> Vec<String> {
    app.screen()
        .layout_nodes()
        .iter()
        .filter_map(|n| n.test_id.as_deref())
        .filter(|id| id.starts_with("project-capsule-"))
        .map(str::to_string)
        .collect()
}

#[test]
fn an_explored_tables_capsule_goes_by_the_tables_name() {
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
    let table = root.join("tables/de_results.csv");
    std::fs::create_dir_all(table.parent().unwrap()).unwrap();
    std::fs::write(
        &table,
        "gene,log2FoldChange,pvalue,padj\nEGFR,2.4,0.0001,0.002\nPTEN,-1.8,0.0003,0.004\n",
    )
    .unwrap();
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
    app.wait_for_within("id:welcome-sidebar", long).unwrap();
    // This Mac connected: with nothing recent, Welcome moves to Start an
    // Analysis.
    app.wait_for_within("id:welcome-page >> text:What do you have?", long)
        .unwrap();

    // The table dropped on Welcome opens in Explore a Table, in the main
    // window, in a folder of Sandhill's own.
    app.drop_files(
        "id:welcome-page",
        vec![format!("file://{}", table.display())],
    )
    .unwrap();
    app.wait_until("the explored table's capsule", long, |s| {
        s.layout_nodes().iter().any(|n| {
            n.test_id
                .as_deref()
                .is_some_and(|id| id.starts_with("project-capsule-"))
        })
    })
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    let ids = capsules(&app);
    assert_eq!(ids.len(), 1, "{ids:?}");
    let capsule = format!("id:{}", ids[0]);
    // Its folder is named by an id, which the capsule doesn't show.
    let folder = ids[0].trim_start_matches("project-capsule-").to_string();
    assert_ne!(folder, "de_results");
    app.wait_for_within(&format!("{capsule} >> text:de_results"), long)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    assert!(
        !app.screen()
            .matches(&format!("{capsule} >> text:{folder}"))
            .unwrap(),
        "the capsule shows the folder's id {folder}"
    );

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
