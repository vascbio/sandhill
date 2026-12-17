//! Claude Code's sign-in sheet finishes once Claude Code shows its own
//! prompt and the account says it is signed in. Sandhill runs Claude Code's
//! whole first run, which goes on from the sign-in to its prompt and waits
//! there instead of ending, so the sheet stayed on that prompt after a
//! sign-in that had worked (Juanjose, 2026-12-16). On nsh's headless
//! driver, against a test-owned sandhilld, a temporary home and a stand-in
//! Claude Code that signs itself in; it never contacts a provider.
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
/// run with nothing, it shows its sign-in, signs in, shows the note after
/// it and then its own prompt, boxed by two rules with nothing under them
/// (the default mode), and waits there, as Claude Code 2.1.351 does.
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
echo $$ > "$here/first-run.pid"
printf 'Select login method:\r\n\r\n❯ 1. Claude account with subscription\r\n'
sleep 1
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

fn running(pid: &str) -> bool {
    std::process::Command::new("/bin/kill")
        .args(["-0", pid])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[test]
fn claude_codes_sign_in_finishes_at_its_own_prompt() {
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
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    sandhill::init().unwrap();

    let mut app = Headless::start(support::app_config(1008.0, 655.0)).unwrap();
    let long = Duration::from_secs(60);
    app.wait_for_within("id:welcome-sidebar", long).unwrap();
    app.press("id:page-accounts").unwrap();
    app.wait_for_within("id:welcome-agents-page", long).unwrap();
    let sign_in = "id:welcome-agent-claude >> text:Sign In";
    app.wait_for_within(sign_in, long).unwrap();
    app.press(sign_in).unwrap();

    // The sheet shows Claude Code's own screens, then finishes by itself
    // once its prompt shows, and closes the program left waiting there.
    app.wait_for_within("id:agent-sign-in-terminal", long)
        .unwrap();
    app.wait_for_within("text:Sign-in finished.", long)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    assert!(bin.join("signed-in").is_file());
    let pid = std::fs::read_to_string(bin.join("first-run.pid")).unwrap();
    let pid = pid.trim();
    let gone = std::time::Instant::now();
    while running(pid) && gone.elapsed() < long {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(!running(pid), "Claude Code's first run was left running");

    // Done closes it; the account is signed in, with no Sign In left.
    app.press("text:Done").unwrap();
    app.wait_for_gone("text:Sign-in finished.", long).unwrap();
    app.wait_for_gone(sign_in, long).unwrap();
    app.wait_for_within("id:welcome-agent-claude >> text:stand-in@example.org", long)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
