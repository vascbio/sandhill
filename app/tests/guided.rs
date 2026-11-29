//! Start an Analysis and the Guide on nsh's headless driver, with no
//! window. Welcome offers first-run setup and opens on Start an Analysis
//! when nothing is recent. The bulk RNA-seq analysis links to the count
//! table and opens in the guided layout with the Guide as its first tab.
//! The ☰ menu switches the layout and remembers it in the shared settings.
//! Close Guide and Show Guide hide and bring back the tab.
//! Everything runs against a test-owned sandhilld and a temporary home.
//!
//! Skips when sandhilld or the test Python kernel is missing. A file of
//! its own, so its `HOME` is its own process's.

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

fn settings(home: &std::path::Path) -> serde_json::Value {
    std::fs::read_to_string(home.join(".sandhill/app/gpui.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn wait_settings(home: &std::path::Path, ok: impl Fn(&serde_json::Value) -> bool) {
    for _ in 0..200 {
        if ok(&settings(home)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("settings never became as expected: {}", settings(home));
}

#[test]
fn start_an_analysis_opens_its_guide_in_the_guided_layout() {
    let Some(exe) = sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    if common::python_with_ipykernel().is_none() {
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let lab = root.join("lab");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&lab).unwrap();
    let counts = lab.join("counts.csv");
    std::fs::write(
        &counts,
        "gene,ctrl_1,ctrl_2,ctrl_3,trt_1,trt_2,trt_3\n\
         ENSG00000141510,120,98,110,300,280,310\n\
         ENSG00000012048,40,52,47,15,18,12\n\
         ENSG00000139618,8,9,7,9,8,10\n",
    )
    .unwrap();
    // Claude Code installed and never signed in here, whatever this
    // computer has: a stand-in that only says its version. Folders on
    // PATH with this computer's own Codex or Claude Code are left out, so
    // Codex isn't installed unless the daemon finds it in Homebrew's
    // folders.
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let claude = bin.join("claude");
    std::fs::write(&claude, "#!/bin/sh\nprintf '1.0.0 (test CLI)\\n'\n").unwrap();
    std::fs::set_permissions(&claude, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let search = std::env::join_paths(
        [bin].into_iter().chain(
            std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                .filter(|dir| !dir.join("codex").exists() && !dir.join("claude").exists()),
        ),
    )
    .unwrap();
    let mut serve = std::process::Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", &home)
        .env("PATH", search)
        .env("CODEX_HOME", home.join("codex"))
        .env("CLAUDE_CONFIG_DIR", home.join("claude"))
        .env_remove("OPENAI_API_KEY")
        .env_remove("ANTHROPIC_API_KEY")
        .envs(common::daemon_env(dir.path(), true))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, true);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::remove_var("SANDHILL_APPEARANCE");
        std::env::set_var("SANDHILL_GLASS", "1");
    }
    sandhill::init().unwrap();

    let mut config = EngineConfig::new(nsh_core::element::Root::of::<sandhill::WelcomeApp>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1400.0), px(900.0));
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    // Let Welcome finish checking this Mac before interacting with the
    // analysis wizard. The setup offer can arrive while the wizard is visible.
    app.wait_for_within("text:Set up R and Python · Step 1 of 3", long)
        .unwrap();
    app.wait_for_within("text:Use what's on this computer", long)
        .unwrap();
    app.wait_for_within("text:Everything in one folder", long)
        .unwrap();
    // The first run is Start → R and Python (raised, as the selected row
    // is), on This Mac (Juanjose, 2026-11-27, the ways into Welcome).
    let row = app
        .screen()
        .view_style("id:welcome-sidebar >> id:page-ready")
        .unwrap()
        .unwrap();
    assert_eq!(row.background_color, Some(0xFFFFFFFF), "{row:?}");
    app.press("id:setup-later").unwrap();
    wait_settings(&home, |s| s["environmentSetupDeferred"] == true);

    // Nothing is recent, so Welcome goes to Start an Analysis.
    app.wait_for_within("text:What do you have?", long).unwrap();
    app.press("id:analysis-own-data").unwrap();
    app.wait_for_within("text:What did you sequence?", long)
        .unwrap();
    // Back goes to the question; the kind leads to the files.
    app.press("id:analysis-back").unwrap();
    app.wait_for_within("text:What do you have?", long).unwrap();
    app.press("id:analysis-own-data").unwrap();
    app.press("id:analysis-bulk").unwrap();
    // Bulk RNA-seq asks what it starts from (Juanjose, 2026-11-27).
    app.wait_for_within("text:What do you start from?", long)
        .unwrap();
    app.press("id:analysis-from-table").unwrap();
    app.wait_for_within("text:Your files", long).unwrap();
    app.wait_for_within("text:None chosen", long).unwrap();

    // A file that isn't a table is refused; the count table is taken.
    let notes = lab.join("notes.pdf");
    std::fs::write(&notes, b"%PDF").unwrap();
    app.on_pick_paths(vec![notes]).unwrap();
    app.press("id:analysis-choose-input").unwrap();
    app.wait_for_within(
        "text:Choose a table: CSV, TSV, text or Excel, gzipped or not.",
        long,
    )
    .unwrap();
    app.on_pick_paths(vec![counts.clone()]).unwrap();
    app.press("id:analysis-choose-input").unwrap();
    app.wait_for_gone(
        "text:Choose a table: CSV, TSV, text or Excel, gzipped or not.",
        long,
    )
    .unwrap();

    // Continue: the name and place come from the table.
    app.press("id:analysis-files-continue").unwrap();
    app.wait_for_within("text:Name and place", long).unwrap();
    app.press("id:analysis-create").unwrap();

    // The folder is made beside the table, linking to it.
    let made = lab.join("counts analysis");
    for _ in 0..200 {
        if made.join(".sandhill/analysis.json").exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(made.join(".sandhill/analysis.json").exists());
    let linked = made.join("data/counts.csv");
    assert!(
        std::fs::symlink_metadata(&linked)
            .unwrap()
            .file_type()
            .is_symlink(),
        "data/ links to the table, it isn't copied"
    );

    // It opens in a project window (trusted: Sandhill made it), which
    // asks once which R and Python to use; Not now.
    app.wait_for_within("text:Which R and Python should counts analysis use?", long)
        .unwrap();
    app.press("id:settings-cancel").unwrap();
    // The Guide is the first tab, in front, with the steps.
    app.wait_for_within("id:guide-tab", long).unwrap();
    app.wait_for_within("id:guide-header", long).unwrap();
    app.wait_for_within("text:Bulk RNA-seq", long).unwrap();
    app.wait_for_within("text:1 Your samples", long).unwrap();
    app.wait_for_within("text:2 Quality check", long).unwrap();
    app.wait_for_within("id:guided-footer", long).unwrap();
    // Claude Code is installed but not signed in: the right column opens
    // anyway, on Plots, and the AI tab says how to sign in (Juanjose,
    // 2026-11-29, question 390), with one Open Agents: the message box's
    // when it says the chosen agent isn't installed, else the line's own.
    app.wait_for_within("id:right-tabs", long).unwrap();
    app.wait_for_within("id:plots-pane", long).unwrap();
    app.wait_for_gone("id:agents-pane", long).unwrap();
    app.press("id:tab-ai").unwrap();
    app.wait_for_within("id:agent-sign-in", long).unwrap();
    let screen = app.screen();
    let in_box = screen.count("id:agent-missing").unwrap();
    let in_line = screen
        .count("id:agent-sign-in >> text:Open Agents")
        .unwrap();
    assert_eq!(in_box + in_line, 1, "one Open Agents");
    // Who receives the messages waits until an agent is signed in.
    app.wait_for_gone("id:explore-without-ai", long).unwrap();
    app.press("id:tab-plots").unwrap();
    app.wait_for_within("id:plots-pane", long).unwrap();
    // The step shown is raised and neutral, like the picked tab (white in
    // light, as the headless driver draws), not the accent's soft fill.
    app.press("id:guided-step-1").unwrap();
    app.wait_until("the step shown is raised", long, |screen| {
        screen
            .view_style("id:guided-step-1")
            .ok()
            .flatten()
            .is_some_and(|style| style.background_color == Some(0xFFFFFFFF))
    })
    .unwrap();

    // The panes are remembered for this project once they change, in the
    // shared settings, as today's app writes them.
    let path = made.canonicalize().unwrap().to_string_lossy().into_owned();
    // The ☰ menu: Full layout opens every pane, Guided layout goes back.
    app.press("id:main-menu").unwrap();
    app.press("id:mm-guided-layout").unwrap();
    wait_settings(&home, |s| {
        let panes = &s["projectPanes"]["local"][path.as_str()];
        panes["guided"] == false && panes["files"] == true && panes["middle"] == "split"
    });
    app.press("id:main-menu").unwrap();
    app.press("id:mm-guided-layout").unwrap();
    wait_settings(&home, |s| {
        let panes = &s["projectPanes"]["local"][path.as_str()];
        panes["guided"] == true && panes["files"] == false && panes["middle"] == "top"
    });

    // Close Guide hides the tab; Show Guide brings it back, in front.
    app.press("id:main-menu").unwrap();
    app.press("text:Close Guide").unwrap();
    app.wait_for_gone("id:guide-tab", long).unwrap();
    wait_settings(&home, |s| {
        s["projectPanes"]["local"][path.as_str()]["guideHiddenByUser"] == true
    });
    app.press("id:main-menu").unwrap();
    app.press("text:Show Guide").unwrap();
    app.wait_for_within("id:guide-tab", long).unwrap();
    app.wait_for_within("id:guided-footer", long).unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
