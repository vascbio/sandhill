//! A sign-in whose program ends badly still finishes when the account is
//! signed in, as Claude Code may when its folder question after the
//! sign-in is answered "No, exit". One that ends before signing in says
//! so. On nsh's headless driver, against a test-owned sandhilld, a
//! temporary home and a stand-in Claude Code; it never contacts a provider.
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
/// run with nothing, its first run ends with 1 before signing in, its
/// second signs in and then ends with 1, as "No, exit" at Claude Code's
/// folder question may.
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
printf 'Select login method:\r\n'
sleep 1
if [ -f "$here/tried" ]; then
  : > "$here/signed-in"
  printf 'Login successful.\r\nQuick safety check: Is this a project you created or one you trust?\r\n'
  sleep 1
else
  : > "$here/tried"
fi
exit 1
"#;
    let claude = bin.join("claude");
    std::fs::write(&claude, script).unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn a_sign_in_that_ends_badly_finishes_when_the_account_is_signed_in() {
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
    let sign_in = "id:welcome-agent-claude >> text:Sign In…";
    app.wait_for_within(sign_in, long).unwrap();
    app.press(sign_in).unwrap();
    app.press("id:agent-sign-in-start >> text:Start").unwrap();

    // Ended before signing in: it says so.
    app.wait_for_within(
        "id:agent-sign-in-ended >> text:Claude Code ended before the sign-in finished.",
        long,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press("id:agent-sign-in-ended >> text:Done").unwrap();
    app.wait_for_gone("id:agent-sign-in-ended", long).unwrap();
    // Signed in, then ended badly: the account is signed in, so it
    // finished.
    app.wait_for_within(sign_in, long).unwrap();
    app.press(sign_in).unwrap();
    app.press("id:agent-sign-in-start >> text:Start").unwrap();
    app.wait_for_within(
        "id:agent-sign-in-done >> text:Signed in to Claude Code",
        long,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    assert!(bin.join("signed-in").is_file());
    app.press("id:agent-sign-in-done >> text:Done").unwrap();
    app.wait_for_gone(sign_in, long).unwrap();
    app.wait_for_within(
        "id:welcome-agent-claude >> text:Signed in as stand-in@example.org",
        long,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
