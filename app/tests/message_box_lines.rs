//! Shift+Return in the AI pane's message box starts a new line where the
//! caret is, in place of a selection, and the box grows with it; Option+
//! Return does the same; Return then sends every line, and Codex gets the
//! line breaks (Juanjose, 2026-12-18: "Shift + Return不管用"). While the
//! model popup is open it keeps the keys. Against a fresh home, an isolated
//! daemon and a Codex stand-in; it never contacts a provider.

#![cfg(target_os = "macos")]

use std::{path::Path, process::Stdio, time::Duration};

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

fn config<C: nsh_core::element::Component>() -> EngineConfig
where
    C::Props: Default,
{
    let mut config = EngineConfig::new(Root::of::<C>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1650.0), px(962.0));
    config
}

/// The message box's text area's height.
fn box_height(app: &Headless) -> f32 {
    app.screen()
        .layout("id:agent-composer")
        .unwrap()
        .unwrap()
        .bounds
        .size
        .height
        .0
}

/// What the Codex stand-in was sent, turn by turn.
fn sent(bin: &Path) -> Vec<String> {
    std::fs::read_to_string(bin.join("messages.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|line| {
            let input: Value = serde_json::from_str(line).unwrap();
            input[0]["text"].as_str().unwrap_or_default().to_owned()
        })
        .collect()
}

#[test]
fn shift_return_starts_a_new_line_and_return_sends_every_line() {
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
    for folder in [&home, &project, &bin, &project.join(".sandhill")] {
        std::fs::create_dir_all(folder).unwrap();
    }
    support::fake_codex(&bin.join("codex"), &python);
    let search = std::env::join_paths([bin.clone()].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\npython = \"python3\"\n",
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
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    // Shift+Return in place of a selection: "XX" goes, the caret starts
    // the second line, and the box is a line taller.
    app.type_text("id:agent-composer", "First lineXX").unwrap();
    let one_line = box_height(&app);
    app.press_key("shift+left").unwrap();
    app.press_key("shift+left").unwrap();
    app.press_key("shift+enter").unwrap();
    app.type_text("id:agent-composer", "Second line").unwrap();
    app.wait_for_within("id:agent-composer >> text:/^Second line$/", wait)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    assert!(
        app.screen()
            .matches("id:agent-composer >> text:/^First line$/")
            .unwrap(),
        "the first line is not a line of its own: {:?}",
        app.screen().texts()
    );
    let two_lines = box_height(&app);
    assert!(
        two_lines > one_line,
        "the box did not grow: {one_line} then {two_lines}"
    );

    // Option+Return does the same.
    app.press_key("alt+enter").unwrap();
    app.type_text("id:agent-composer", "Third line").unwrap();
    app.wait_for_within("id:agent-composer >> text:/^Third line$/", wait)
        .unwrap();
    assert!(box_height(&app) > two_lines);
    assert!(sent(&bin).is_empty(), "a line break sent the message");

    // While the model popup is open it keeps the keys: Shift+Return adds
    // no line to the box.
    let three_lines = box_height(&app);
    app.press("id:agent-model").unwrap();
    app.wait_for_within("id:model-picker", wait).unwrap();
    app.press_key("shift+enter").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(box_height(&app), three_lines);
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:model-picker", wait).unwrap();

    // Return sends the three lines as one message, line breaks and all.
    app.press("id:agent-composer").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:Local agent reply.", wait)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    assert_eq!(sent(&bin), ["First line\nSecond line\nThird line"]);
    // The box is one line again.
    assert_eq!(box_height(&app), one_line);

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
