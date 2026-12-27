//! Claude Code's sign-in in its three parts (Juanjose, 2026-12-16, Q1420
//! B): Sandhill's first page, Claude Code's own screen beside its steps,
//! the current one read from the screen, and Sandhill's finish with the
//! account and its plan. The sheet finishes once Claude Code shows its own
//! prompt and the account says it is signed in: Sandhill runs Claude Code's
//! whole first run, which goes on from the sign-in to its prompt and waits
//! there instead of ending (Juanjose, 2026-12-16). Cancel is heard while
//! the program prints without end (2026-12-27). On nsh's headless
//! driver, against a test-owned sandhilld, a temporary home and a stand-in
//! Claude Code that signs itself in; it never contacts a provider.
//!
//! Skips when sandhilld is missing.

use std::{os::unix::fs::PermissionsExt as _, process::Stdio, time::Duration};

use nsh_testing::Headless;

use crate::{common, support};

/// A stand-in for Claude Code: `auth status` says whether it is signed in;
/// run with nothing, it shows its sign-in, signs in, shows the note after
/// it and then its own prompt, boxed by two rules with nothing under them
/// (the default mode), and waits there, as Claude Code 2.1.351 does. With
/// the file `pours` beside it, it prints without end instead, once, and
/// deletes the file when 200,000 lines have gone. Its first screen stays
/// until the test has `seen` it.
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
if [ -f "$here/pours" ]; then
  /usr/bin/yes 'Select login method:' | /usr/bin/head -n 200000
  rm "$here/pours"
  exec /usr/bin/yes 'Select login method:'
fi
printf 'Select login method:\r\n\r\n❯ 1. Claude account with subscription\r\n'
while [ ! -f "$here/seen" ]; do sleep 0.1; done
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

fn wait_ended(pid: &str, wait: Duration) {
    let since = std::time::Instant::now();
    while running(pid) && since.elapsed() < wait {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(!running(pid), "Claude Code's first run was left running");
}

#[test]
fn claude_codes_sign_in_finishes_at_its_own_prompt() {
    let Some(exe) = support::sandhilld() else {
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
    let pours = bin.join("pours");
    std::fs::write(&pours, "").unwrap();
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
    // Not signed in, once the page has asked.
    app.wait_for_within("id:welcome-agent-claude >> text:Not signed in", long)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    let sign_in = "id:welcome-agent-claude >> text:Sign In…";
    app.wait_for_within(sign_in, long).unwrap();
    app.press(sign_in).unwrap();

    // Sandhill's first page says what Claude Code will ask; nothing runs
    // until Start.
    app.wait_for_within(
        "id:agent-sign-in-start >> text:Sign in to Claude Code",
        long,
    )
    .unwrap();
    assert!(
        !bin.join("first-run.pid").exists(),
        "Claude Code started before Start"
    );
    app.press("id:agent-sign-in-start >> text:Start").unwrap();

    // A program that prints without end leaves the window its turns: Cancel
    // is heard, and ends it.
    let first_run = |bin: &std::path::Path| {
        let pid = std::fs::read_to_string(bin.join("first-run.pid")).unwrap();
        pid.trim().to_owned()
    };
    let since = std::time::Instant::now();
    while pours.exists() {
        assert!(
            since.elapsed() < long,
            "Claude Code never printed its lines"
        );
        app.wait(Duration::from_millis(100)).unwrap();
    }
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("id:agent-sign-in-terminal", long)
        .unwrap_or_else(|err| {
            // A window that never gets a turn wouldn't close either.
            let _ = serve.kill();
            panic!("Cancel wasn't heard: {err}")
        });
    wait_ended(&first_run(&bin), long);
    app.press(sign_in).unwrap();
    app.wait_for_within("id:agent-sign-in-start >> text:Start", long)
        .unwrap();
    app.press("id:agent-sign-in-start >> text:Start").unwrap();

    // Claude Code's own screen beside its steps, the current one read from
    // the screen; then the sheet finishes by itself once its prompt shows,
    // and closes the program left waiting there.
    app.wait_for_within("id:agent-sign-in-terminal", long)
        .unwrap();
    app.wait_for_within(
        "id:agent-sign-in-step-now >> text:Choose how to sign in",
        long,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    std::fs::write(bin.join("seen"), "").unwrap();
    app.wait_for_within(
        "id:agent-sign-in-done >> text:Signed in to Claude Code",
        long,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within(
        "id:agent-sign-in-done >> text:stand-in@example.org · Team plan",
        long,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within(
        "id:agent-sign-in-done >> text:New conversations with Claude Code use this account.",
        long,
    )
    .unwrap();
    assert!(bin.join("signed-in").is_file());
    wait_ended(&first_run(&bin), long);

    // Done closes it; the account is signed in, with its plan and no
    // Sign In… left.
    app.press("id:agent-sign-in-done >> text:Done").unwrap();
    app.wait_for_gone("id:agent-sign-in-done", long).unwrap();
    app.wait_for_gone(sign_in, long).unwrap();
    app.wait_for_within(
        "id:welcome-agent-claude >> text:Signed in as stand-in@example.org",
        long,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within("id:welcome-agent-claude >> text:Team plan", long)
        .unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
