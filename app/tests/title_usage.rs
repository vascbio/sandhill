//! The AI usage in the title bar over the right column (Juanjose,
//! 2026-12-16: "将AI面板里输入框下面的AI使用额度美化之后放到右边栏上面的标题
//! 工具栏里"; his answers U1–U8): nothing while nothing is known (U3);
//! once the agent reports its limits, a ring, what is left and when it
//! resets, at the start of the bar's part over the right column, its ring
//! in line with the conversation's text (20 points in), and no line under
//! the message box (U4); gone with the right column (U2), back with it.
//!
//! Against a fresh home, an isolated daemon and the tests' Codex stand-in,
//! which reports "5-hour: 31% used" by itself; it never contacts a
//! provider.

#![cfg(target_os = "macos")]

use std::{process::Stdio, time::Duration};

use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// Left and right, in points.
fn edges(s: &nsh_testing::Screen, selector: &str) -> (f32, f32) {
    let b = s
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
        .bounds;
    (b.origin.x.0, b.origin.x.0 + b.size.width.0)
}

#[test]
fn the_ai_usage_shows_in_the_title_bar_over_the_right_column() {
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

    let mut app = Headless::start(support::app_config(1650.0, 962.0)).unwrap();
    let wait = Duration::from_secs(45);
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    // Nothing known yet: nothing shows.
    assert!(!app.screen().matches("id:title-usage").unwrap());

    app.type_text("id:agent-composer", "Say hello").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:title-usage >> text:69%", wait)
        .unwrap();
    let s = app.screen();
    assert!(s.matches("id:title-usage >> text:/^2h (39|40)m$/").unwrap());
    assert!(!s.matches("id:agent-allowance").unwrap());
    // Over the right column, in the title bar: after the line, before the
    // buttons, its ring (6 points in) in line with the conversation's title.
    let (usage, line) = (edges(s, "id:title-usage"), edges(s, "id:title-right").0);
    let buttons = edges(s, "id:layout-buttons").0;
    let title = edges(s, "id:agent-title").0;
    assert!(
        usage.0 > line && usage.1 < buttons,
        "{usage:?} {line} {buttons}"
    );
    assert!(
        (usage.0 + sandhill::look::GAP_6 - title).abs() < 0.5,
        "the ring starts at {} where the conversation's text starts at {title}",
        usage.0 + sandhill::look::GAP_6
    );
    assert!(
        (usage.0 + sandhill::look::GAP_6 - line - sandhill::look::AI_PAD_X).abs() < 0.5,
        "the ring is {} points from the line",
        usage.0 + sandhill::look::GAP_6 - line
    );

    // It goes with the right column, and comes back with it.
    app.press("id:toggle-right").unwrap();
    app.wait_for_gone("id:title-usage", wait).unwrap();
    app.press("id:toggle-right").unwrap();
    app.wait_for_within("id:title-usage >> text:69%", wait)
        .unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
