//! After Stop, the turn taken back out and its message edited and sent
//! again, and an earlier message edited (Juanjose, 2026-12-16, E1 B, E2 A,
//! E3 A, E4 A; `docs/design/agent-stop-edit-plan.md`), against a fresh
//! home, an isolated daemon and the Codex stand-in. It never contacts a
//! provider.

#![cfg(target_os = "macos")]

use std::{os::unix::fs::PermissionsExt as _, process::Stdio, time::Duration};

use nsh_core::{
    element::Root,
    geometry::{px, size},
    platform::Os,
};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::Value;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

const ANALYSIS: &str = "# Dexamethasone vs untreated\nres <- results(dds)\nplot(res)\n";
const TIDY: &str = "Tidy the first cell";
const STOPPED: &str = "Plot the genes that change, with the top 20 labelled";

fn config<C: nsh_core::element::Component>() -> EngineConfig
where
    C::Props: Default,
{
    let mut config = EngineConfig::new(Root::of::<C>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(2560.0), px(1440.0));
    config
}

/// The round button once it says `label` (Send, or Stop while a turn runs).
fn press_round(app: &mut Headless, label: &str, wait: Duration) {
    app.wait_until(&format!("the round button to say {label}"), wait, |s| {
        s.accessibility(Some("id:agent-send"))
            .ok()
            .flatten()
            .and_then(|button| button.label)
            .as_deref()
            == Some(label)
    })
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press("id:agent-send").unwrap();
}

/// What the message box holds, through Select All and Copy (the test's
/// own clipboard).
fn box_text(app: &mut Headless) -> String {
    app.press("id:agent-composer").unwrap();
    app.press_key("mod+a").unwrap();
    app.press_key("mod+c").unwrap();
    app.screen().clipboard().unwrap_or_default().to_owned()
}

/// The first cell's code in the notebook on disk.
fn first_cell(path: &std::path::Path) -> String {
    let nb: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    match &nb["cells"][0]["source"] {
        Value::Array(lines) => lines.iter().filter_map(Value::as_str).collect(),
        other => other.as_str().unwrap_or_default().to_owned(),
    }
}

fn reverts(bin: &std::path::Path) -> Vec<Value> {
    std::fs::read_to_string(bin.join("reverts.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn a_stopped_turn_is_taken_out_and_an_earlier_message_edited() {
    let (Some(exe), Some(python)) = (support::sandhilld(), common::python()) else {
        eprintln!("skipping: build sandhilld and install Python first");
        return;
    };
    let temp = common::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    let project = root.join("project");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let bin = root.join("bin");
    for folder in [&home, &project, &bin] {
        std::fs::create_dir_all(folder).unwrap();
    }
    support::fake_codex(&bin.join("codex"), &python);
    let claude = bin.join("claude");
    std::fs::write(&claude, "#!/bin/sh\nprintf '1.0.0 (test CLI)\\n'\n").unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();
    let search = std::env::join_paths([bin.clone()].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    let qmd = project.join("analysis.qmd");
    std::fs::write(&qmd, ANALYSIS).unwrap();
    let ipynb = project.join("sample.ipynb");
    std::fs::write(
        &ipynb,
        serde_json::json!({
            "cells": [{"cell_type": "code", "id": "first", "metadata": {}, "outputs": [],
                "execution_count": null, "source": "x = 1"}],
            "metadata": {}, "nbformat": 4, "nbformat_minor": 5
        })
        .to_string(),
    )
    .unwrap();
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("PATH", search)
            .env("CODEX_HOME", home.join("codex"))
            .env("CLAUDE_CONFIG_DIR", home.join("claude"))
            .env_remove("OPENAI_API_KEY")
            .env_remove("ANTHROPIC_API_KEY")
            .envs(common::daemon_env(temp.path(), false))
            .stdin(Stdio::null())
            .stderr(log),
        &socket,
    );
    // This is the only test in its process.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&temp, &exe, &state, false);
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();
    sandhill::agents::notify::record_instead();

    let mut app = Headless::start(config::<sandhill::App>()).unwrap();
    let wait = Duration::from_secs(45);
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    app.type_text("id:agent-composer", "Say hello").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:Local agent reply.", wait)
        .unwrap();
    // A turn that ended well offers nothing under it.
    assert!(!app.screen().matches("id:agent-take-out").unwrap());

    // Sandhill's own edit_cell, through the open notebook (how Codex
    // changes the document in front).
    app.press("text:sample.ipynb").unwrap();
    app.wait_for_within("id:close-sample.ipynb", wait).unwrap();
    app.type_text("id:agent-composer", TIDY).unwrap();
    press_round(&mut app, "Send", wait);
    app.wait_for_within("text:Tidied the first cell.", wait)
        .unwrap();
    app.wait_for_within("id:agent-made-file >> text:sample.ipynb", wait)
        .unwrap();
    assert_eq!(first_cell(&ipynb), "x = 2\ny = x * 3\nz = y - 1");

    // analysis.qmd is open in front while the agent changes it on disk,
    // then keeps writing until Stop.
    app.press("text:analysis.qmd").unwrap();
    app.wait_for_within("id:close-analysis.qmd", wait).unwrap();
    app.type_text("id:agent-composer", STOPPED).unwrap();
    press_round(&mut app, "Send", wait);
    app.wait_for_within("text:/Next I will draw the volcano plot/", wait)
        .unwrap();
    press_round(&mut app, "Stop", wait);
    // E1 B: the stopped turn stays, with Edit and Resend and Remove.
    app.wait_for_within("id:agent-take-out-resend", wait)
        .unwrap();
    app.wait_for_within(
        "id:agent-take-out >> text:This turn stays until you choose.",
        wait,
    )
    .unwrap();
    assert!(app.screen().matches("id:agent-take-out-remove").unwrap());
    assert_ne!(std::fs::read_to_string(&qmd).unwrap(), ANALYSIS);

    // Asked in place; Cancel leaves everything as it was, and so does
    // Escape from the box.
    app.press("id:agent-take-out-resend").unwrap();
    app.wait_for_within(
        "id:agent-take-out-question >> text:Take this turn out and put your message back in the box?",
        wait,
    )
    .unwrap();
    app.wait_for_within(
        "id:agent-take-out-files >> text:Also put back analysis.qmd as it was before (+2 −1)",
        wait,
    )
    .unwrap();
    assert!(app.screen().shows(
        "Code it ran in your R or Python session stays: its variables, plots and the files that code wrote."
    ));
    app.press("id:agent-take-out-cancel").unwrap();
    app.wait_for_gone("id:agent-take-out-question", wait)
        .unwrap();
    app.press("id:agent-take-out-resend").unwrap();
    app.wait_for_within("id:agent-take-out-question", wait)
        .unwrap();
    app.press("id:agent-composer").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:agent-take-out-question", wait)
        .unwrap();
    assert!(reverts(&bin).is_empty());

    // Take Out: Codex reverts before the stopped turn, the file comes
    // back on disk (the open copy never saw the change), one line says so,
    // and the message is back in the box.
    app.press("id:agent-take-out-resend").unwrap();
    app.wait_for_within("id:agent-take-out-confirm", wait)
        .unwrap();
    app.press("id:agent-take-out-confirm").unwrap();
    app.wait_for_within(
        "id:agent-taken-out >> text:Took out the stopped turn and put back analysis.qmd.",
        wait,
    )
    .unwrap();
    assert_eq!(std::fs::read_to_string(&qmd).unwrap(), ANALYSIS);
    let asked = reverts(&bin);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0]["beforeTurnId"], "test-turn-3");
    assert!(
        !app.screen()
            .matches(&format!("id:agent-transcript >> text:{STOPPED}"))
            .unwrap()
    );
    assert!(!app.screen().matches("id:agent-take-out").unwrap());
    assert_eq!(box_text(&mut app), STOPPED);
    // The open analysis.qmd holds the text now on disk: a save goes
    // through instead of refusing a file changed on disk.
    app.press_key("mod+s").unwrap();
    app.wait(Duration::from_millis(800)).unwrap();
    assert!(
        !app.screen()
            .shows("Not saved: the file changed on disk. Reopen it to see the change.")
    );
    assert_eq!(std::fs::read_to_string(&qmd).unwrap(), ANALYSIS);

    // E2 A: Edit under an earlier message takes it and the turns after it
    // out; the notebook's cell comes back through the open notebook.
    app.clear("id:agent-composer").unwrap();
    app.press("text:sample.ipynb >> nth=0").unwrap();
    app.wait_for_within("id:close-sample.ipynb", wait).unwrap();
    app.hover(&format!("id:agent-transcript >> text:{TIDY}"))
        .unwrap();
    app.press("id:agent-message-edit").unwrap();
    app.wait_for_within(
        "id:agent-take-out-question >> text:Edit this message? It and its reply leave the conversation.",
        wait,
    )
    .unwrap();
    app.wait_for_within(
        "id:agent-take-out-files >> text:/Also put back sample.ipynb as it was before/",
        wait,
    )
    .unwrap();
    app.press("id:agent-take-out-confirm").unwrap();
    app.wait_for_within(
        "id:agent-taken-out >> text:Took out your message and its reply and put back sample.ipynb.",
        wait,
    )
    .unwrap();
    assert_eq!(first_cell(&ipynb), "x = 1");
    let asked = reverts(&bin);
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert_eq!(asked[1]["beforeTurnId"], "test-turn-2");
    assert_eq!(box_text(&mut app), TIDY);

    // Nothing it changed: no tick.
    app.clear("id:agent-composer").unwrap();
    app.hover("id:agent-transcript >> text:Say hello").unwrap();
    app.press("id:agent-message-edit").unwrap();
    app.wait_for_within("id:agent-take-out-question", wait)
        .unwrap();
    assert!(!app.screen().matches("id:agent-take-out-files").unwrap());
    app.press("id:agent-take-out-confirm").unwrap();
    app.wait_for_within(
        "id:agent-taken-out >> text:Took out your message and its reply.",
        wait,
    )
    .unwrap();
    let asked = reverts(&bin);
    assert_eq!(asked.len(), 3, "{asked:?}");
    assert_eq!(asked[2]["beforeTurnId"], "test-turn-1");
    assert!(
        !app.screen()
            .matches("id:agent-transcript >> text:Say hello")
            .unwrap()
    );
    assert_eq!(box_text(&mut app), "Say hello");
    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
