//! The message box's row of pills at the width where the model pill
//! changes to its short form (`NARROW_ROW` in `src/agents/view.rs`, moved
//! with the box's 20-point margins, Q1382): with a long model name at
//! Extra high, Send stays inside the box on both sides of that width.
//!
//! Against a fresh home, an isolated daemon and a Codex stand-in whose
//! one model has a longer name than any real one; nothing is sent, and it
//! never contacts a provider.

#![cfg(target_os = "macos")]

use std::{os::unix::fs::PermissionsExt as _, path::Path, process::Stdio, time::Duration};

use nsh_core::geometry::{Bounds, Points, point, px};
use nsh_testing::Headless;
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// The AI pane's width where the row of pills is `NARROW_ROW` (363)
/// wide: the box 20 points in on each side (Juanjose, 2026-12-16, A and
/// C), then KokonutUI's tray, 4 points, and the card's 1-point ring
/// (2026-12-18, Q1468): 413, the same width of the pane as before.
const SWITCH: f32 =
    363.0 + 2.0 * 20.0 + 2.0 * (sandhill::look::AI_TRAY_PAD + sandhill::look::AI_RING);

fn bounds(app: &Headless, selector: &str) -> Bounds<Points> {
    app.screen()
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("no {selector}"))
        .bounds
}

fn right(b: Bounds<Points>) -> f32 {
    b.origin.x.0 + b.size.width.0
}

/// Drags the right column's line until the AI pane is `width` wide.
fn pane_width(app: &mut Headless, width: f32) {
    let now = bounds(app, "id:right-column").size.width.0;
    app.drag(
        "label:Right panes' width",
        point(px(now - width), px(0.0)),
        nsh_testing::DragOptions::default(),
    )
    .unwrap();
    app.wait_until(
        &format!("the right column {width} wide"),
        Duration::from_secs(10),
        |s| {
            s.layout("id:right-column")
                .ok()
                .flatten()
                .is_some_and(|n| n.bounds.size.width.0 == width)
        },
    )
    .unwrap_or_else(|err| panic!("{err}: {}", bounds(app, "id:right-column").size.width.0));
}

/// Send inside the box and clear of the model pill.
fn send_inside(app: &Headless, what: &str) {
    let (message_box, model, send) = (
        bounds(app, "id:agent-box"),
        bounds(app, "id:agent-model"),
        bounds(app, "id:agent-send"),
    );
    assert!(
        right(send) <= right(message_box) - 1.0,
        "{what}: Send {send:?} past the box {message_box:?}"
    );
    assert!(
        send.origin.x.0 >= right(model),
        "{what}: Send {send:?} over the model {model:?}"
    );
}

#[test]
fn send_stays_in_the_box_where_the_model_pill_shortens() {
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
    let claude = bin.join("claude");
    std::fs::write(&claude, "#!/bin/sh\nprintf '1.0.0 (test CLI)\\n'\n").unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();
    let search =
        std::env::join_paths([bin.as_path(), Path::new("/usr/bin"), Path::new("/bin")]).unwrap();
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\npython = \"python3\"\n",
    )
    .unwrap();
    // "Codex Max Preview 6.2", at Extra high: longer than any model's
    // name Sandhill shows today ("Codex Max 6.2", "Sonnet 5.5").
    let efforts: Vec<_> = ["low", "medium", "high", "xhigh"]
        .iter()
        .map(|e| json!({"reasoningEffort": e}))
        .collect();
    let models = json!([{
        "id": "gpt-6.2-codex-max-preview", "model": "gpt-6.2-codex-max-preview",
        "displayName": "GPT-6.2-Codex-Max-Preview", "isDefault": true,
        "defaultReasoningEffort": "xhigh",
        "supportedReasoningEfforts": efforts,
    }]);
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("PATH", search)
            .env("CODEX_HOME", home.join("codex"))
            .env("CLAUDE_CONFIG_DIR", home.join("claude"))
            .env("FAKE_CODEX_MODELS", models.to_string())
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

    let mut app = Headless::start(support::app_config(1650.0, 962.0)).unwrap();
    let wait = Duration::from_secs(45);
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();
    // Something typed: Send is the filled button.
    app.type_text("id:agent-composer", "Which genes mark human B cells?")
        .unwrap();
    app.wait_for_within("id:agent-model >> text:Extra high", wait)
        .unwrap();

    // At the width where the full pill still shows: its name shortens,
    // the level stays, and Send stays in the box.
    pane_width(&mut app, SWITCH);
    app.wait_for_within("id:agent-model >> text:Extra high", wait)
        .unwrap();
    send_inside(&app, "at the switch");

    // One point narrower: the short pill (the family and the level as
    // bars), Send still in the box.
    pane_width(&mut app, SWITCH - 1.0);
    app.wait_for_gone("id:agent-model >> text:Extra high", wait)
        .unwrap();
    send_inside(&app, "one point narrower");

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
