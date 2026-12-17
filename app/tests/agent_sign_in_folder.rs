//! Claude Code's sign-in finishes at its question about the folder it runs
//! in, unanswered, once the account says it is signed in, so the home folder
//! it starts in is never offered for trust (Juanjose, 2026-12-16, Q1423 A).
//! On nsh's headless driver, against a test-owned sandhilld, a temporary
//! home and a stand-in Claude Code that signs itself in and then asks about
//! the folder; it never contacts a provider.
//!
//! Skips when sandhilld is missing. A file of its own, so its `HOME` is its
//! own process's.

#![cfg(target_os = "macos")]

use std::{os::unix::fs::PermissionsExt as _, process::Stdio, time::Duration};

use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// A stand-in for Claude Code 2.1.351's first run, with its own words: it
/// signs in, then asks about the folder and waits for an answer, noting one
/// in `answered` if it ever comes.
fn stand_in(bin: &std::path::Path) {
    let script = r#"#!/bin/sh
here=$(dirname "$0")
case "$1" in
  --version) printf '2.1.351 (Claude Code)\n'; exit 0 ;;
  --help) printf 'Usage: claude [options] [prompt]\n'; exit 0 ;;
  auth)
    if [ -f "$here/signed-in" ]; then
      printf '{"loggedIn":true,"authMethod":"claude.ai","email":"stand-in@example.org","subscriptionType":"team","orgId":"org-1"}\n'
    else
      printf '{"loggedIn":false,"authMethod":"none"}\n'
    fi
    exit 0 ;;
esac
echo $$ > "$here/first-run.pid"
printf 'Select login method:\r\n\r\n❯ 1. Claude account with subscription\r\n'
sleep 2
: > "$here/signed-in"
printf '\033[2J\033[HLogin successful. Press Enter to continue…\r\n'
sleep 1
printf '\033[2J\033[H Accessing workspace:\r\n\r\n ~\r\n\r\n Quick safety check: Is this a project you created or one you trust?\r\n\r\n ❯ 1. Yes, I trust this folder\r\n   2. No, exit\r\n\r\n Enter to confirm · Esc to cancel\r\n'
IFS= read -r answer
: > "$here/answered"
sleep 600
"#;
    let claude = bin.join("claude");
    std::fs::write(&claude, script).unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();
}

fn running(pid: &str) -> bool {
    std::process::Command::new("/bin/kill")
        .args(["-0", pid.trim()])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[test]
fn claude_codes_sign_in_finishes_at_the_folder_question_unanswered() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let bin = dir.path().join("bin");
    for folder in [&home, &bin] {
        std::fs::create_dir_all(folder).unwrap();
    }
    stand_in(&bin);
    let search = std::env::join_paths([bin.clone(), "/usr/bin".into(), "/bin".into()]).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("PATH", search)
            .env("CLAUDE_CONFIG_DIR", home.join("claude"))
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
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    sandhill::init().unwrap();

    let mut app = Headless::start(support::app_config(1008.0, 655.0)).unwrap();
    let long = Duration::from_secs(60);
    app.wait_for_within("id:welcome-sidebar", long).unwrap();
    app.press("id:page-accounts").unwrap();
    let sign_in = "id:welcome-agent-claude >> text:Sign In…";
    app.wait_for_within(sign_in, long).unwrap();
    app.press(sign_in).unwrap();
    app.press("id:agent-sign-in-start >> text:Start").unwrap();
    app.wait_for_within("id:agent-sign-in-terminal", long)
        .unwrap();
    app.wait_for_within(
        "id:agent-sign-in-steps >> text:Press Return after “Login successful”. This closes by itself.",
        long,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));

    // The folder question shows; the sheet finishes without an answer and
    // closes Claude Code there.
    app.wait_for_within(
        "id:agent-sign-in-done >> text:Signed in to Claude Code",
        long,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    let pid = std::fs::read_to_string(bin.join("first-run.pid")).unwrap();
    app.wait_until("Claude Code is closed", long, |_| !running(&pid))
        .unwrap();
    assert!(
        !bin.join("answered").exists(),
        "Sandhill answered Claude Code's folder question"
    );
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
