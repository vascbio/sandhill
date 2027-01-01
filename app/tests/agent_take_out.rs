//! After Stop, the turn taken back out (Juanjose, 2026-12-16, E1 B, E3 A,
//! E4 A; `docs/design/agent-stop-edit-plan.md`), and an earlier message
//! edited in place and sent as a version (2026-12-18, Q1512;
//! `docs/design/ai-branches-plan.md`), against a fresh home, an isolated
//! daemon and the Codex stand-in. It never contacts a provider.

use std::{os::unix::fs::PermissionsExt as _, process::Stdio, time::Duration};

use nsh_core::{
    element::Root,
    geometry::{px, size},
    platform::Os,
};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::Value;

use crate::{common, support};

const ANALYSIS: &str = "# Dexamethasone vs untreated\nres <- results(dds)\nplot(res)\n";
const TIDY: &str = "Tidy the first cell";
const STOPPED: &str = "Plot the genes that change, with the top 20 labelled";
const KEEP: &str = "Leave the first cell as it was";
const NAMES: &str = "Name the samples by donor";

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
            && s.enabled("id:agent-send") == Ok(true)
    })
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    support::click(app, "id:agent-send");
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

/// Waits for a condition on files, looking every 100 ms: the harness's
/// own waits look again only when the screen changes.
fn poll(
    app: &mut Headless,
    what: &str,
    wait: Duration,
    mut done: impl FnMut() -> bool,
) -> Result<(), String> {
    let start = std::time::Instant::now();
    while start.elapsed() < wait {
        if done() {
            return Ok(());
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    Err(format!("{what} never happened in {} ms", wait.as_millis()))
}

fn lines(bin: &std::path::Path, name: &str) -> Vec<Value> {
    std::fs::read_to_string(bin.join(name))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn reverts(bin: &std::path::Path) -> Vec<Value> {
    lines(bin, "reverts.jsonl")
}

/// Every conversation's chat, for a failure.
fn chats(state: &std::path::Path) -> String {
    std::fs::read_dir(state.join("terminals"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|dir| std::fs::read_to_string(dir.path().join("chat.jsonl")).ok())
        .collect::<Vec<_>>()
        .join("\n----\n")
}

#[test]
fn a_stopped_turn_is_taken_out_and_an_earlier_message_edited_as_a_version() {
    let (Some(exe), Some(python)) = (support::sandhilld(), common::python()) else {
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

    let mut app = Headless::start(config::<sandhill::App>()).unwrap();
    let wait = Duration::from_secs(45);
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_open_dialog(vec![project.clone()]).unwrap();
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

    // Remove asks in place; Cancel leaves everything as it was, and so
    // does Escape from the box.
    app.press("id:agent-take-out-remove").unwrap();
    app.wait_for_within(
        "id:agent-take-out-question >> text:Take this turn out of the conversation?",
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
    app.press("id:agent-take-out-remove").unwrap();
    app.wait_for_within("id:agent-take-out-question", wait)
        .unwrap();
    app.press("id:agent-composer").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:agent-take-out-question", wait)
        .unwrap();
    assert!(reverts(&bin).is_empty());

    // Remove: Codex reverts before the stopped turn, the file comes back
    // on disk (the open copy never saw the change), one line says so, and
    // nothing goes in the box.
    app.press("id:agent-take-out-remove").unwrap();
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
    assert_eq!(box_text(&mut app), "");
    // The open analysis.qmd holds the text now on disk: a save goes
    // through instead of refusing a file changed on disk.
    app.press_key("mod+s").unwrap();
    app.wait(Duration::from_millis(800)).unwrap();
    assert!(
        !app.screen()
            .shows("Not saved: the file changed on disk. Reopen it to see the change.")
    );
    assert_eq!(std::fs::read_to_string(&qmd).unwrap(), ANALYSIS);

    // Edit under an earlier message makes a version since 2026-12-18
    // (Q1512): the message turns into a box in place, nothing is asked
    // first and nothing is red; the notebook's cell, which its turn
    // changed, is named with a tick (E4 A kept).
    app.press("text:sample.ipynb >> nth=0").unwrap();
    app.wait_for_within("id:close-sample.ipynb", wait).unwrap();
    // It comes beside the bubble: nothing in the conversation moves
    // (Juanjose, 2027-01-01).
    app.hover("id:agent-composer").unwrap();
    app.wait_for_gone("id:agent-message-edit", wait).unwrap();
    let rows = |app: &Headless| {
        let rows = app.screen().layout("id:agent-transcript-items").unwrap();
        rows.expect("the conversation's rows").bounds
    };
    let before = rows(&app);
    app.hover(&format!("id:agent-transcript >> text:{TIDY}"))
        .unwrap();
    app.wait_for_within("id:agent-message-edit", wait).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(rows(&app), before, "the rows moved as Edit came");
    app.press("id:agent-message-edit").unwrap();
    app.wait_for_within(
        "id:agent-versions-edit >> text:Sending makes version 2. Version 1 stays.",
        wait,
    )
    .unwrap();
    app.wait_for_within(
        "id:agent-versions-edit-files >> text:/Also put back sample.ipynb/",
        wait,
    )
    .unwrap();
    assert!(!app.screen().matches("id:agent-take-out-question").unwrap());
    // Escape is Cancel: the message is back as it was.
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:agent-versions-edit", wait).unwrap();
    app.wait_for_within(&format!("id:agent-sent >> text:{TIDY}"), wait)
        .unwrap();
    // The pointer comes back over the message.
    app.hover("id:agent-composer").unwrap();
    app.hover(&format!("id:agent-transcript >> text:{TIDY}"))
        .unwrap();
    app.press("id:agent-message-edit").unwrap();
    app.wait_for_within("id:agent-versions-edit-text", wait)
        .unwrap();
    app.clear("id:agent-versions-edit-text").unwrap();
    app.type_text("id:agent-versions-edit-text", KEEP).unwrap();
    app.press("id:agent-versions-edit-send").unwrap();
    // Version 2: the cell put back before the message went, Codex's thread
    // copied through the turn before it, the version shown with ‹ 2/2 ›.
    app.wait_for_within(&format!("id:agent-sent >> text:{KEEP}"), wait)
        .unwrap();
    app.wait_for_within("text:Local agent reply.", wait)
        .unwrap();
    app.wait_for_within("id:agent-versions >> text:2/2", wait)
        .unwrap_or_else(|err| panic!("{err}\n{}", chats(&state)));
    assert_eq!(first_cell(&ipynb), "x = 1");
    let forks = lines(&bin, "forks.jsonl");
    assert_eq!(forks.len(), 1, "{forks:?}");
    assert_eq!(forks[0]["lastTurnId"], "test-turn-1");
    assert_eq!(reverts(&bin).len(), 1);
    assert!(
        !app.screen()
            .matches(&format!("id:agent-transcript >> text:{TIDY}"))
            .unwrap()
    );
    // Version 1 is kept. ‹ asks first, in the row, as its cell would move
    // (Q1513): Escape is Cancel. The arrows wait for version 2's reply.
    app.wait_until("the arrows to wake", wait, |s| {
        s.press_target("id:agent-versions-previous")
            .ok()
            .flatten()
            .is_some()
    })
    .unwrap();
    app.press("id:agent-versions-previous").unwrap();
    app.wait_for_within(
        "id:agent-versions-switch >> text:Show version 1 of this message?",
        wait,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within(
        "id:agent-versions-switch-files >> text:Also put sample.ipynb back as version 1 left it (+3 −1)",
        wait,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:agent-versions-switch", wait).unwrap();
    app.wait_for_within("id:agent-versions >> text:2/2", wait)
        .unwrap();
    assert_eq!(first_cell(&ipynb), "x = 1");
    // Show Version 1: the cell as version 1 left it, then its messages.
    app.press("id:agent-versions-previous").unwrap();
    app.wait_for_within("id:agent-versions-switch-confirm", wait)
        .unwrap();
    app.press("id:agent-versions-switch-confirm").unwrap();
    app.wait_for_within(&format!("id:agent-sent >> text:{TIDY}"), wait)
        .unwrap();
    app.wait_for_within("text:Tidied the first cell.", wait)
        .unwrap();
    app.wait_for_within("id:agent-versions >> text:1/2", wait)
        .unwrap();
    poll(&mut app, "version 1's cell", wait, || {
        first_cell(&ipynb) == "x = 2\ny = x * 3\nz = y - 1"
    })
    .unwrap();
    // And back: unticked, the cell stays as it is.
    app.press("id:agent-versions-next").unwrap();
    app.wait_for_within(
        "id:agent-versions-switch-files >> text:Also put sample.ipynb back as version 2 left it (+1 −3)",
        wait,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press("id:agent-versions-switch-files").unwrap();
    app.press("id:agent-versions-switch-confirm").unwrap();
    app.wait_for_within(&format!("id:agent-sent >> text:{KEEP}"), wait)
        .unwrap();
    assert_eq!(first_cell(&ipynb), "x = 2\ny = x * 3\nz = y - 1");
    // Left as version 1 had it, so going back has nothing to move: no
    // question.
    app.press("id:agent-versions-previous").unwrap();
    app.wait_for_within(&format!("id:agent-sent >> text:{TIDY}"), wait)
        .unwrap();
    assert!(!app.screen().matches("id:agent-versions-switch").unwrap());
    assert_eq!(first_cell(&ipynb), "x = 2\ny = x * 3\nz = y - 1");

    // A version made with the tick off keeps the cell as it is, and
    // carries version 1's change with it: switching between the two moves
    // nothing, and from it to version 2 puts the cell back.
    app.hover("id:agent-composer").unwrap();
    app.hover(&format!("id:agent-transcript >> text:{TIDY}"))
        .unwrap();
    app.press("id:agent-message-edit").unwrap();
    app.wait_for_within(
        "id:agent-versions-edit >> text:Sending makes version 3. Versions 1 and 2 stay.",
        wait,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press("id:agent-versions-edit-files").unwrap();
    app.clear("id:agent-versions-edit-text").unwrap();
    app.type_text("id:agent-versions-edit-text", NAMES).unwrap();
    app.press("id:agent-versions-edit-send").unwrap();
    app.wait_for_within(&format!("id:agent-sent >> text:{NAMES}"), wait)
        .unwrap();
    app.wait_for_within("id:agent-versions >> text:3/3", wait)
        .unwrap_or_else(|err| panic!("{err}\n{}", chats(&state)));
    assert_eq!(first_cell(&ipynb), "x = 2\ny = x * 3\nz = y - 1");
    // ‹ from version 3 opens version 2 (the side before), whose cell is
    // put back: asked. The arrows wait for version 3's reply, as for
    // version 2's above (under a full test run it can still be working).
    app.wait_until("the arrows to wake again", wait, |s| {
        s.press_target("id:agent-versions-previous")
            .ok()
            .flatten()
            .is_some()
    })
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press("id:agent-versions-previous").unwrap();
    app.wait_for_within(
        "id:agent-versions-switch-files >> text:Also put sample.ipynb back as version 2 left it (+1 −3)",
        wait,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press("id:agent-versions-switch-confirm").unwrap();
    app.wait_for_within(&format!("id:agent-sent >> text:{KEEP}"), wait)
        .unwrap();
    poll(&mut app, "version 2's cell", wait, || {
        first_cell(&ipynb) == "x = 1"
    })
    .unwrap();
    // › back to version 3: its carried change comes back with it.
    app.press("id:agent-versions-next").unwrap();
    app.wait_for_within(
        "id:agent-versions-switch-files >> text:Also put sample.ipynb back as version 3 left it (+3 −1)",
        wait,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press("id:agent-versions-switch-confirm").unwrap();
    app.wait_for_within(&format!("id:agent-sent >> text:{NAMES}"), wait)
        .unwrap();
    poll(&mut app, "version 3's cell", wait, || {
        first_cell(&ipynb) == "x = 2\ny = x * 3\nz = y - 1"
    })
    .unwrap();
    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
