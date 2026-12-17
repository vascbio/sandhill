//! Codex's sign-in through its app-server, all on Sandhill's own pages
//! (Juanjose, 2026-12-16, Q1420 B, Q1421 A, Q1422 A): the page asks each
//! account whether it is signed in as it opens ("Checking…"); Sign In…
//! shows Sandhill's first page, Continue in Browser opens Codex's own page
//! in the browser and waits, closing by itself with the account and its
//! plan; an added account's sign-in starts from Add Account, and Cancel
//! asks Codex to stop. On nsh's headless driver (which records the pages
//! it is asked to open instead of opening them), against a test-owned
//! sandhilld, a temporary home and a stand-in Codex; it never contacts a
//! provider.
//!
//! Skips when sandhilld is missing. A file of its own, so its `HOME` is its
//! own process's.

#![cfg(target_os = "macos")]

use std::{os::unix::fs::PermissionsExt as _, process::Stdio, time::Duration};

use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// The page Codex's stand-in signs in on.
const PAGE: &str = "https://auth.example.test/oauth/authorize?state=1";

/// A stand-in `codex`: its version, and `app-server` answering the account
/// read (a moment late, so "Checking…" shows), its limits, and a browser
/// sign-in that completes once the test writes `authorized` (keeping a mark
/// in its home that the account read then reports); Cancel is noted in
/// `cancelled`.
fn stand_in(bin: &std::path::Path) {
    let script = r#"#!/bin/sh
here=$(dirname "$0")
home="${CODEX_HOME:-$HOME/.codex}"
case "$1" in
  --version) printf 'codex-cli 0.178.0\n'; exit 0 ;;
  --help) printf 'Usage: codex [OPTIONS] [PROMPT]\n'; exit 0 ;;
esac
main=$$
while IFS= read -r line; do
  case "$line" in
    *'"method":"initialize"'*) echo '{"id":1,"result":{}}' ;;
    *'"method":"account/read"'*)
      sleep 1
      if [ -f "$home/stand-in-login" ]; then
        echo '{"id":2,"result":{"account":{"type":"chatgpt","email":"spare@example.org","planType":"plus"}}}'
      else
        echo '{"id":2,"result":{"account":null}}'
      fi ;;
    *'"method":"account/rateLimits/read"'*)
      echo '{"id":3,"result":{"rateLimits":{"primary":{"usedPercent":10,"resetsAt":2000000000,"windowDurationMins":300}}}}' ;;
    *'"method":"account/login/start"'*)
      echo "{\"id\":2,\"result\":{\"type\":\"chatgpt\",\"loginId\":\"login-$main\",\"authUrl\":\"https://auth.example.test/oauth/authorize?state=1\"}}"
      (
        while [ ! -f "$here/authorized" ] && kill -0 "$main" 2>/dev/null; do sleep 0.1; done
        if kill -0 "$main" 2>/dev/null; then
          rm -f "$here/authorized"
          mkdir -p "$home" && : > "$home/stand-in-login"
          echo "{\"method\":\"account/login/completed\",\"params\":{\"loginId\":\"login-$main\",\"success\":true,\"error\":null}}"
        fi
      ) &
      ;;
    *'"method":"account/login/cancel"'*)
      printf '%s\n' "$CODEX_HOME" >> "$here/cancelled"
      echo '{"id":3,"result":{"status":"canceled"}}' ;;
  esac
done
"#;
    let codex = bin.join("codex");
    std::fs::write(&codex, script).unwrap();
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn codex_signs_in_through_sandhills_own_pages() {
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
    // Only the stand-in: no Claude Code, nothing of this Mac's own agents.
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

    // The page asks as it opens, saying so meanwhile.
    app.wait_for_within("id:welcome-agent-codex >> text:Checking…", long)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within("id:welcome-agent-codex >> text:Not signed in", long)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within(
        "id:welcome-agent-codex >> text:Uses your ChatGPT plan · version 0.178.0",
        long,
    )
    .unwrap();

    // Sandhill's first page, then Codex's own page in the browser.
    let sign_in = "id:welcome-agent-codex >> text:Sign In…";
    app.press(sign_in).unwrap();
    app.wait_for_within("id:agent-sign-in-start >> text:Sign in to Codex", long)
        .unwrap();
    app.press("id:agent-sign-in-start >> text:Continue in Browser")
        .unwrap();
    app.wait_for_within(
        "id:agent-sign-in-browser >> text:Finish signing in in your browser",
        long,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_until("the browser opens Codex's page", long, |screen| {
        screen.opened_urls().iter().any(|url| url == PAGE)
    })
    .unwrap();

    // Signed in in the browser: it closes by itself into Sandhill's finish.
    std::fs::write(bin.join("authorized"), "").unwrap();
    app.wait_for_within("id:agent-sign-in-done >> text:Signed in to Codex", long)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within(
        "id:agent-sign-in-done >> text:spare@example.org · Plus plan",
        long,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press("id:agent-sign-in-done >> text:Done").unwrap();
    app.wait_for_gone("id:agent-sign-in-done", long).unwrap();
    app.wait_for_within(
        "id:welcome-agent-codex >> text:Signed in as spare@example.org",
        long,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within("id:welcome-agent-codex >> text:Plus plan", long)
        .unwrap();
    assert!(!app.shows("Sign In…"));

    // An added account: its sign-in starts from Add Account; Cancel asks
    // Codex to stop, in the account's own home.
    app.press("id:welcome-agent-codex >> text:+ Add Account…")
        .unwrap();
    app.type_text("id:agent-account-name", "Spare").unwrap();
    app.press("id:welcome-agent-codex >> text:Add Account")
        .unwrap();
    app.wait_for_within("id:agent-sign-in-start >> text:Sign in to Codex", long)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within(
        "id:agent-sign-in-start >> text:Spare · Codex 0.178.0 on This Mac",
        long,
    )
    .unwrap();
    app.press("id:agent-sign-in-start >> text:Continue in Browser")
        .unwrap();
    app.wait_for_within(
        "id:agent-sign-in-browser >> text:Sign in to Codex · Spare",
        long,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press("id:agent-sign-in-browser >> text:Cancel")
        .unwrap();
    app.wait_for_gone("id:agent-sign-in-browser", long).unwrap();
    support::wait_outside(&mut app, "Codex is asked to stop", long, || {
        std::fs::read_to_string(bin.join("cancelled")).is_ok_and(|homes| {
            homes
                .lines()
                .any(|home| home.contains("accounts") && home.contains("codex"))
        })
    });
    // Two accounts: each by name, the one used for new chats saying so.
    app.wait_for_within(
        "id:welcome-agent-codex >> text:Signed in as spare@example.org · Plus plan · used for new chats",
        long,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within("id:welcome-agent-codex >> text:Spare", long)
        .unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
