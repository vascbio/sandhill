//! A question open in a row of Settings → Agents (Install…, Add Account,
//! Rename, Remove) stays open when a setting is saved, with the name typed
//! in it kept, and Escape still cancels it. Saving any setting draws the
//! page again, which closed the question and lost what was typed (Juanjose,
//! 2026-12-17). The setting saved is Light/Dark, through the check aid's
//! `welcome theme`, which calls the function General's Theme and the
//! sun/moon button call. Leaving the page, or turning its agent off, still
//! closes the question. On nsh's headless driver, against a test-owned
//! sandhilld, a temporary home and a stand-in Claude Code, with Codex not
//! installed for its Install…; it never contacts a provider, and no
//! installer runs.
//!
//! Skips when sandhilld is missing. A file of its own, so its `HOME` is its
//! own process's.

#![cfg(target_os = "macos")]

use std::{
    os::unix::fs::PermissionsExt as _,
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};

use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

const LONG: Duration = Duration::from_secs(60);

/// A stand-in for Claude Code 2.1.351, signed in, in every account's home:
/// its version and `auth status`. Nothing here signs in.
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

/// Saves a setting, Dark and Light in turn, and waits until it ran and the
/// window has drawn what it changed (the page made again).
fn save(app: &mut Headless, checks: &Path, saves: &mut usize) {
    *saves += 1;
    let theme = if *saves % 2 == 1 { "dark" } else { "light" };
    let file = checks.join("commands");
    let mut commands = std::fs::read_to_string(&file).unwrap_or_default();
    commands.push_str(&format!("welcome theme {theme}\n"));
    std::fs::write(&file, commands).unwrap();
    // Read here between short waits: a wait for a file rechecks only as the
    // window draws.
    let deadline = Instant::now() + LONG;
    while !std::fs::read_to_string(checks.join("log"))
        .is_ok_and(|log| log.matches("did: welcome theme").count() >= *saves)
    {
        assert!(Instant::now() < deadline, "the save {saves} did not run");
        app.wait(Duration::from_millis(100)).unwrap();
    }
    app.settle();
}

/// The name in the open question's field.
fn typed(app: &Headless) -> Option<String> {
    app.screen()
        .input_text("id:agent-account-name")
        .unwrap()
        .map(str::to_owned)
}

#[test]
fn a_save_keeps_a_question_open_in_an_agents_row() {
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
    let mut saves = 0;
    app.wait_for_within("id:welcome-sidebar", LONG).unwrap();
    app.press("id:page-accounts").unwrap();
    app.wait_for_within(
        "id:welcome-agent-claude >> text:Signed in as stand-in@example.org",
        LONG,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));

    // Install…, asked and never answered: no installer runs.
    let install = "id:welcome-agent-codex >> text:/own installer/";
    app.press("id:welcome-agent-codex >> text:Install…")
        .unwrap();
    app.wait_for_within(install, LONG).unwrap();
    save(&mut app, &checks, &mut saves);
    app.wait_for_within(install, LONG)
        .unwrap_or_else(|err| panic!("Install… closed: {err}\n{:?}", app.screen().texts()));
    app.press_key("escape").unwrap();
    app.wait_for_gone(install, LONG).unwrap();
    app.wait_for_within("id:welcome-agent-codex >> text:Install…", LONG)
        .unwrap();

    // Add Account, with a name typed.
    let add = "id:welcome-agent-claude >> text:+ Add Account…";
    app.press(add).unwrap();
    app.type_text("id:agent-account-name", "Lab").unwrap();
    save(&mut app, &checks, &mut saves);
    app.wait_for_within("id:agent-account-name", LONG)
        .unwrap_or_else(|err| panic!("Add Account closed: {err}\n{:?}", app.screen().texts()));
    assert_eq!(typed(&app).as_deref(), Some("Lab"));
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:agent-account-name", LONG).unwrap();

    // Leaving the page still closes it.
    app.press(add).unwrap();
    app.type_text("id:agent-account-name", "Lab").unwrap();
    app.press("id:page-general").unwrap();
    app.wait_for_gone("id:welcome-agents-page", LONG).unwrap();
    app.press("id:page-accounts").unwrap();
    app.wait_for_within(add, LONG).unwrap();
    assert!(
        typed(&app).is_none(),
        "Add Account stayed open after leaving"
    );

    // Turning its agent off closes it with the agent's rows: on again, the
    // question isn't back.
    let switch = "id:welcome-agent-claude >> role:switch[Claude Code]";
    app.press(add).unwrap();
    app.type_text("id:agent-account-name", "Lab").unwrap();
    app.press(switch).unwrap();
    app.wait_for_gone("id:agent-account-name", LONG).unwrap();
    app.wait_for_gone(add, LONG).unwrap();
    app.press(switch).unwrap();
    app.wait_for_within(add, LONG)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    assert!(
        typed(&app).is_none(),
        "Add Account came back with its agent"
    );

    // A second account, for Rename and Remove: added, its sign-in not
    // started.
    app.press(add).unwrap();
    app.type_text("id:agent-account-name", "Lab").unwrap();
    app.press("id:welcome-agent-claude >> text:Add Account")
        .unwrap();
    app.wait_for_within("id:agent-sign-in-start", LONG)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press("id:agent-sign-in-start >> text:Cancel").unwrap();
    app.wait_for_gone("id:agent-sign-in-start", LONG).unwrap();
    app.wait_for_within("id:welcome-agent-claude >> text:Lab", LONG)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));

    // Rename, with the name changed.
    app.press("id:agent-account-actions").unwrap();
    app.choose_menu_item("Rename…").unwrap();
    app.wait_for_within("id:agent-account-name", LONG).unwrap();
    assert_eq!(typed(&app).as_deref(), Some("Lab"));
    app.type_text("id:agent-account-name", " bench").unwrap();
    save(&mut app, &checks, &mut saves);
    app.wait_for_within("id:agent-account-name", LONG)
        .unwrap_or_else(|err| panic!("Rename closed: {err}\n{:?}", app.screen().texts()));
    assert_eq!(typed(&app).as_deref(), Some("Lab bench"));
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:agent-account-name", LONG).unwrap();
    app.wait_for_within("id:welcome-agent-claude >> text:Lab", LONG)
        .unwrap();

    // Remove, its question in the row.
    let remove = "id:welcome-agent-claude >> text:Remove Lab?";
    app.press("id:agent-account-actions").unwrap();
    app.choose_menu_item("Remove…").unwrap();
    app.wait_for_within(remove, LONG).unwrap();
    save(&mut app, &checks, &mut saves);
    app.wait_for_within(remove, LONG)
        .unwrap_or_else(|err| panic!("Remove closed: {err}\n{:?}", app.screen().texts()));
    app.press_key("escape").unwrap();
    app.wait_for_gone(remove, LONG).unwrap();
    app.wait_for_within("id:welcome-agent-claude >> text:Lab", LONG)
        .unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
