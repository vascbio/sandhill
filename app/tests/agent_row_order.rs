//! Settings → Agents keeps its agents in the order they had when the page
//! opened: switching an agent off or on, or saving another setting, leaves
//! the rows where they are; opened again, the page lists the agents that
//! are on first (the decision of 2026-11-16: the order is set when the page
//! opens). Each save makes the page again, which sorted the rows anew, so
//! an agent switched off jumped below the others (Juanjose, 2026-12-17).
//! The other setting saved is Light/Dark, through the check aid's `welcome
//! theme`. On nsh's headless driver, against a test-owned sandhilld, a
//! temporary home and a stand-in Claude Code, with Codex not installed; it
//! never contacts a provider.
//!
//! Skips when sandhilld is missing. A file of its own, so its `HOME` is its
//! own process's.

#![cfg(target_os = "macos")]

use std::{os::unix::fs::PermissionsExt as _, path::Path, process::Stdio, time::Duration};

use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

const LONG: Duration = Duration::from_secs(60);
const SWITCH: &str = "id:welcome-agent-claude >> role:switch[Claude Code]";
const ADD: &str = "id:welcome-agent-claude >> text:+ Add Account…";

/// A stand-in for Claude Code 2.1.351, signed in: its version and `auth
/// status`. Nothing here signs in.
fn stand_in(bin: &Path) {
    let script = r#"#!/bin/sh
case "$1" in
  --version) printf '2.1.351 (Claude Code)\n' ;;
  --help) printf 'Usage: claude [options] [prompt]\n' ;;
  auth) printf '{"loggedIn":true,"authMethod":"claude.ai","email":"stand-in@example.org","subscriptionType":"team","orgId":"org-1"}\n' ;;
esac
exit 0
"#;
    let claude = bin.join("claude");
    std::fs::write(&claude, script).unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();
}

/// Saves Light/Dark, the `n`th save of the test, and waits until it ran
/// and the page was made again.
fn save(app: &mut Headless, checks: &Path, n: usize) {
    let theme = if n % 2 == 1 { "dark" } else { "light" };
    let file = checks.join("commands");
    let mut commands = std::fs::read_to_string(&file).unwrap_or_default();
    commands.push_str(&format!("welcome theme {theme}\n"));
    std::fs::write(&file, commands).unwrap();
    support::wait_outside(app, "the save", LONG, || {
        std::fs::read_to_string(checks.join("log"))
            .is_ok_and(|log| log.matches("did: welcome theme").count() >= n)
    });
    app.settle();
}

/// Waits until the page shows both agents, Claude Code with its accounts
/// while it is on and without them while it is off.
fn drawn(app: &mut Headless, claude_on: bool) {
    if claude_on {
        app.wait_for_within(ADD, LONG)
    } else {
        app.wait_for_gone(ADD, LONG)
    }
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within("id:welcome-agent-codex >> text:Install…", LONG)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within(SWITCH, LONG).unwrap();
    assert_eq!(
        app.screen().matches(ADD).unwrap(),
        claude_on,
        "{:?}",
        app.screen().texts()
    );
}

/// The agents' boxes, from the top of the page.
fn order(app: &Headless) -> Vec<&'static str> {
    let top = |kind: &str| {
        app.screen()
            .layout(&format!("id:welcome-agent-{kind}"))
            .unwrap()
            .unwrap_or_else(|| panic!("no box for {kind}"))
            .bounds
            .origin
            .y
            .0
    };
    let mut kinds = vec!["claude", "codex"];
    kinds.sort_by(|a, b| top(a).total_cmp(&top(b)));
    kinds
}

/// Leaves the page for General and opens it again.
fn open_again(app: &mut Headless) {
    app.press("id:page-general").unwrap();
    app.wait_for_gone("id:welcome-agents-page", LONG).unwrap();
    app.press("id:page-accounts").unwrap();
}

#[test]
fn the_agents_keep_their_order_while_the_page_shows() {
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
    app.wait_for_within("id:welcome-sidebar", LONG).unwrap();
    app.press("id:page-accounts").unwrap();
    drawn(&mut app, true);
    assert_eq!(order(&app), ["claude", "codex"]);

    // Claude Code off, then another setting saved: its box stays first.
    app.press(SWITCH).unwrap();
    drawn(&mut app, false);
    assert_eq!(order(&app), ["claude", "codex"], "switched off");
    save(&mut app, &checks, 1);
    drawn(&mut app, false);
    assert_eq!(order(&app), ["claude", "codex"], "a save");

    // Opened again: the agents that are on first.
    open_again(&mut app);
    drawn(&mut app, false);
    assert_eq!(order(&app), ["codex", "claude"], "opened again");

    // Claude Code on, then another setting saved: its box stays last until
    // the page opens again.
    app.press(SWITCH).unwrap();
    drawn(&mut app, true);
    assert_eq!(order(&app), ["codex", "claude"], "switched on");
    save(&mut app, &checks, 2);
    drawn(&mut app, true);
    assert_eq!(order(&app), ["codex", "claude"], "a save");
    open_again(&mut app);
    drawn(&mut app, true);
    assert_eq!(order(&app), ["claude", "codex"], "opened again");

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
