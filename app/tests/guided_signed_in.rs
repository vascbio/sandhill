//! A guided analysis opens its right column on the AI when an agent is
//! signed in, and View → Guided Layout puts the AI back in front; with
//! none signed in it opens on Plots, which `guided.rs` checks (Juanjose,
//! 2026-11-29, question 390). On nsh's headless driver, against a
//! test-owned sandhilld and a temporary home.
//!
//! Skips when sandhilld is missing. A file of its own, so its `HOME` is its
//! own process's.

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

#[test]
fn a_guided_analysis_opens_on_the_ai_when_an_agent_is_signed_in() {
    let Some(exe) = sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let project = dir.path().join("counts analysis");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(project.join(".sandhill")).unwrap();
    // A guided analysis's record: the window opens the folder in the
    // guided layout.
    std::fs::write(project.join(sandhill_proto::GUIDED_RECORD), "{}\n").unwrap();
    // Claude Code installed, a stand-in that only says its version, and
    // its own login signed in as Sandhill last saw it.
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let claude = bin.join("claude");
    std::fs::write(&claude, "#!/bin/sh\nprintf '1.0.0 (test CLI)\\n'\n").unwrap();
    std::fs::set_permissions(&claude, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let accounts = home.join(sandhill_proto::ACCOUNTS_PATH);
    std::fs::create_dir_all(&accounts).unwrap();
    std::fs::write(
        accounts.join("snapshots.json"),
        serde_json::json!({"claude": {"signed_in": true}}).to_string(),
    )
    .unwrap();
    let search = std::env::join_paths([bin].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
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
        .envs(common::daemon_env(dir.path(), false))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, false);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let mut config = EngineConfig::new(nsh_core::element::Root::of::<sandhill::App>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1008.0), px(655.0));
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    app.wait_for_within("text:File → Open Folder… (⌘O) to open a project.", long)
        .unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    // Restricted: nothing of the analysis runs, the layout is the same.
    app.wait_for_within("id:trust-restricted", long).unwrap();
    app.press("id:trust-restricted").unwrap();
    app.wait_for_gone("id:trust-restricted", long).unwrap();

    // The guided layout: the Guide in front, the left column hidden, the
    // right column on the AI, which says nothing about signing in.
    app.wait_for_within("id:guide-tab", long).unwrap();
    app.wait_for_gone("id:left-tabs", long).unwrap();
    app.wait_for_within("id:right-tabs", long).unwrap();
    app.wait_for_within("id:agents-pane", long).unwrap();
    app.wait_for_gone("id:plots-pane", long).unwrap();
    assert_eq!(app.screen().count("id:agent-sign-in").unwrap(), 0);

    // Plots picked by hand stays; Full Layout keeps it, and Guided Layout
    // puts the AI back in front.
    app.press("id:tab-plots").unwrap();
    app.wait_for_within("id:plots-pane", long).unwrap();
    app.press("id:main-menu").unwrap();
    app.press("id:mm-guided-layout").unwrap();
    app.wait_for_within("id:left-tabs", long).unwrap();
    app.wait_for_within("id:plots-pane", long).unwrap();
    app.press("id:main-menu").unwrap();
    app.press("id:mm-guided-layout").unwrap();
    app.wait_for_gone("id:left-tabs", long).unwrap();
    app.wait_for_within("id:agents-pane", long).unwrap();
    app.wait_for_gone("id:plots-pane", long).unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
