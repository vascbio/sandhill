//! Shift+Return in the AI pane's message box starts a new line in a Claude
//! Code conversation too, and Claude Code gets the line breaks: in the
//! first message, which starts it, and in the next, pasted into its
//! terminal (Juanjose, 2026-12-18: "Shift + Return不管用"). Then its context
//! panel is typed in as it opens. Against a fresh home, an isolated daemon
//! and a stand-in Claude Code; it never contacts a provider.

use std::{path::Path, process::Stdio, time::Duration};

use nsh_core::{
    element::Root,
    geometry::{px, size},
    platform::Os,
};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::Value;

use crate::{common, support};

fn config<C: nsh_core::element::Component>() -> EngineConfig
where
    C::Props: Default,
{
    let mut config = EngineConfig::new(Root::of::<C>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(2560.0), px(1440.0));
    config
}

/// The messages the stand-in has had.
fn messages(bin: &Path) -> Vec<String> {
    std::fs::read_to_string(bin.join("state.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|mind| {
            mind["messages"].as_array().map(|all| {
                all.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
        })
        .unwrap_or_default()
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

fn wait_round(app: &mut Headless, label: &str, wait: Duration) {
    app.wait_until(&format!("the round button to say {label}"), wait, |s| {
        s.accessibility(Some("id:agent-send"))
            .ok()
            .flatten()
            .and_then(|button| button.label)
            .as_deref()
            == Some(label)
    })
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
}

/// Types `first`, Shift+Return, `second`, then Return.
fn send_two_lines(app: &mut Headless, first: &str, second: &str, wait: Duration) {
    app.type_text("id:agent-composer", first).unwrap();
    app.press_key("shift+enter").unwrap();
    app.type_text("id:agent-composer", second).unwrap();
    app.wait_for_within(&format!("id:agent-composer >> text:/^{second}$/"), wait)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    wait_round(app, "Send", wait);
    app.press_key("enter").unwrap();
}

#[test]
fn claude_code_gets_the_lines_of_a_message() {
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
    common::write_python_script(
        &bin.join("claude"),
        &python,
        include_str!("fixtures/fake-claude-rewind.py"),
    );
    std::fs::write(
        bin.join("claude.json"),
        serde_json::json!({"daemon": exe, "socket": socket}).to_string(),
    )
    .unwrap();
    std::fs::write(
        bin.join("status.json"),
        r#"{"context_window": {"used_percentage": 46, "context_window_size": 200000}}"#,
    )
    .unwrap();
    let search = std::env::join_paths([bin.clone()].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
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
    // Codex turned off: Claude Code is the pane's agent.
    let settings = home.join(sandhill_proto::APP_PATH).join("gpui.json");
    let mut saved: Value =
        serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    saved["agentsOff"] = serde_json::json!(["codex"]);
    std::fs::write(&settings, saved.to_string()).unwrap();
    sandhill::init().unwrap();

    let mut app = Headless::start(config::<sandhill::App>()).unwrap();
    let wait = Duration::from_secs(45);
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_open_dialog(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    // The first message starts Claude Code.
    send_two_lines(&mut app, "Say hello", "in two lines", wait);
    poll(
        &mut app,
        "Claude Code to have the first message",
        wait,
        || messages(&bin) == ["Say hello\nin two lines"],
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}\n{:?}", messages(&bin), app.screen().texts()));

    // The next one is pasted into its terminal.
    send_two_lines(&mut app, "Say bye", "in two lines too", wait);
    poll(
        &mut app,
        "Claude Code to have the second message",
        wait,
        || messages(&bin).len() == 2,
    )
    .unwrap_or_else(|err| panic!("{err}\n{:?}\n{:?}", messages(&bin), app.screen().texts()));
    assert_eq!(
        messages(&bin),
        ["Say hello\nin two lines", "Say bye\nin two lines too"]
    );

    // The context panel's field has the keyboard as the panel opens, though
    // the message box had it: nsh 0.11.0 gives it to nothing by itself.
    app.wait_for_within("id:agent-context", wait).unwrap();
    app.press("id:agent-context").unwrap();
    app.wait_for_within("id:ctx-note", wait).unwrap();
    app.press_key("k").unwrap();
    assert_eq!(
        app.screen().input_text("id:ctx-note"),
        Ok(Some("k")),
        "typed as the panel opened"
    );

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
