//! Changing Light/Dark during an agent's sign-in keeps the sign-in: the
//! sheet stays, and it finishes once the agent has signed in. Saving the
//! appearance (as any setting) makes the page again, its sizes read from
//! the settings, and the sign-in, made in the page's task, went with it:
//! the Agents page said "Reading…" for good and the sign-in could not
//! finish (Juanjose, 2026-12-16, Q1425). The appearance is changed through
//! the check aid's `welcome theme`, which calls the function General's
//! Theme and the sun/moon button call (the sheet covers both). On nsh's
//! headless driver, against a test-owned sandhilld, a temporary home and a
//! stand-in Claude Code; it never contacts a provider.
//!
//! Skips when sandhilld is missing. A file of its own, so its `HOME` is its
//! own process's.

#![cfg(target_os = "macos")]

use std::{os::unix::fs::PermissionsExt as _, process::Stdio, time::Duration};

use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// A stand-in for Claude Code: `auth status` says whether it is signed in;
/// run with nothing, it shows its sign-in and waits there until the test
/// has changed the appearance (`go`), then signs in and shows its own
/// prompt, as Claude Code 2.1.351 does.
fn stand_in(bin: &std::path::Path) {
    let rule = "─".repeat(60);
    let script = format!(
        r#"#!/bin/sh
here=$(dirname "$0")
case "$1" in
  --version) printf '2.1.351 (Claude Code)\n'; exit 0 ;;
  --help) printf 'Usage: claude [options] [prompt]\n'; exit 0 ;;
  auth)
    if [ -f "$here/signed-in" ]; then
      printf '{{"loggedIn":true,"authMethod":"claude.ai","email":"stand-in@example.org","subscriptionType":"team","orgId":"org-1"}}\n'
    else
      printf '{{"loggedIn":false,"authMethod":"none"}}\n'
    fi
    exit 0 ;;
esac
printf 'Select login method:\r\n\r\n❯ 1. Claude account with subscription\r\n'
while [ ! -f "$here/go" ]; do sleep 0.2; done
: > "$here/signed-in"
printf '\033[2J\033[HLogin successful. Press Enter to continue\r\n'
sleep 1
printf '\033[2J\033[H Claude Code v2.1.351\r\n\r\n{rule}\r\n❯ \r\n{rule}\r\n'
while :; do sleep 1; done
"#
    );
    let claude = bin.join("claude");
    std::fs::write(&claude, script).unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn changing_light_or_dark_keeps_an_agents_sign_in() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let bin = dir.path().join("bin");
    let checks = dir.path().join("checks");
    for folder in [&home, &bin, &checks] {
        std::fs::create_dir_all(folder).unwrap();
    }
    stand_in(&bin);
    // Only the stand-in: no Codex, nothing of this Mac's own agents.
    let search = std::env::join_paths([bin.clone(), "/usr/bin".into(), "/bin".into()]).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("PATH", search)
            .env("CODEX_HOME", home.join("codex"))
            .env("CLAUDE_CONFIG_DIR", home.join("claude"))
            .env_remove("OPENAI_API_KEY")
            .env_remove("ANTHROPIC_API_KEY")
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
        std::env::remove_var("SANDHILL_APPEARANCE");
        std::env::set_var("SANDHILL_CHECKS", &checks);
    }
    sandhill::init().unwrap();

    let mut app = Headless::start(support::app_config(1008.0, 655.0)).unwrap();
    let long = Duration::from_secs(60);
    app.wait_for_within("id:welcome-sidebar", long).unwrap();
    app.press("id:page-accounts").unwrap();
    app.wait_for_within("id:welcome-agents-page", long).unwrap();
    let sign_in = "id:welcome-agent-claude >> text:Sign In…";
    app.wait_for_within(sign_in, long).unwrap();
    app.press(sign_in).unwrap();
    app.press("id:agent-sign-in-start >> text:Start").unwrap();
    app.wait_for_within("id:agent-sign-in-terminal", long)
        .unwrap();

    // Dark, then Light again, while Claude Code waits at its sign-in.
    let mut commands = String::new();
    for theme in ["dark", "light"] {
        commands.push_str(&format!("welcome theme {theme}\n"));
        std::fs::write(checks.join("commands"), &commands).unwrap();
        let done = format!("did: welcome theme {theme}");
        app.wait_until("the appearance changes", long, |_| {
            std::fs::read_to_string(checks.join("log")).is_ok_and(|log| log.contains(&done))
        })
        .unwrap();
        app.wait_for_within("id:welcome-agents-page", long)
            .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
        app.wait_for_within("id:agent-sign-in-terminal", long)
            .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    }
    assert!(
        !app.screen().texts().contains(&"Reading…"),
        "the Agents page stopped at Reading…: {:?}",
        app.screen().texts()
    );

    // Claude Code signs in; the same sheet finishes by itself.
    std::fs::write(bin.join("go"), "").unwrap();
    app.wait_for_within(
        "id:agent-sign-in-done >> text:Signed in to Claude Code",
        long,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press("id:agent-sign-in-done >> text:Done").unwrap();
    app.wait_for_within(
        "id:welcome-agent-claude >> text:Signed in as stand-in@example.org",
        long,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
