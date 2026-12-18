//! The latest reply's suggestions add up in the message box (Juanjose,
//! 2026-12-16: "ai输入框上面的建议选了一个之后，再选另一个会把前一个覆盖，
//! 能否同时两个建议都选"): each pick goes on a line of its own after what
//! the box holds, typed text too, and its chip shows a check; picked again,
//! its line comes back out and the others stay; sending sends them all and
//! empties the box. Before, a pick took the place of whatever was there.
//!
//! Against a fresh home, an isolated daemon and the tests' Codex stand-in,
//! whose reply ends with two suggestions; it never contacts a provider.

#![cfg(target_os = "macos")]

use std::{path::Path, process::Stdio, time::Duration};

use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// Sends the check aid a command and returns its answer: the `n`th line
/// holding `answer`, `n` being how often the command was sent.
fn check(checks: &Path, sent: &mut String, command: &str, answer: &str) -> String {
    sent.push_str(command);
    sent.push('\n');
    std::fs::write(checks.join("commands"), sent.as_bytes()).unwrap();
    let asked = sent.lines().filter(|l| *l == command).count();
    let log = checks.join("log");
    for _ in 0..600 {
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        let answers: Vec<&str> = text.lines().filter(|l| l.contains(answer)).collect();
        if answers.len() >= asked {
            return answers[asked - 1].to_string();
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!(
        "the check aid never said {answer:?}: {}",
        std::fs::read_to_string(&log).unwrap_or_default()
    );
}

/// The message box's text, as the check aid's `agent state` quotes it.
fn box_text(checks: &Path, sent: &mut String) -> String {
    let said = check(checks, sent, "agent state", "agent-state:");
    let start = said.find("box \"").expect("no box in the state") + 5;
    let end = start + said[start..].find("\" · ").expect("the box's quote ends");
    said[start..end].to_owned()
}

/// Whether suggestion chip `n` (from 0) shows its check.
fn checked(app: &Headless, n: usize) -> bool {
    app.screen()
        .matches(&format!("id:agent-next-{n} >> id:agent-next-check"))
        .unwrap()
}

#[test]
fn picked_suggestions_add_up_in_the_message_box() {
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
    let checks = root.join("checks");
    for folder in [&home, &project, &bin, &checks, &project.join(".sandhill")] {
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
        std::env::set_var("SANDHILL_CHECKS", &checks);
        support::set_daemon(&temp, &exe, &state, false);
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let mut app = Headless::start(support::app_config(1650.0, 962.0)).unwrap();
    let wait = Duration::from_secs(45);
    let mut sent = String::new();
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    // The stand-in's reply ends with two suggestions.
    app.type_text("id:agent-composer", "Compare treated and control")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:agent-next-1", wait).unwrap();
    assert!(
        app.screen()
            .matches("id:agent-next-0 >> text:Run pathway enrichment")
            .unwrap()
    );
    assert!(
        app.screen()
            .matches("id:agent-next-1 >> text:List the top 20 genes")
            .unwrap()
    );
    assert!(!checked(&app, 0) && !checked(&app, 1));

    // Typed text first, then both picks: each on its own line after it.
    app.type_text("id:agent-composer", "Use the airway counts.")
        .unwrap();
    app.press("id:agent-next-0").unwrap();
    app.wait_until("chip 1 shows its check", wait, |s| {
        s.matches("id:agent-next-0 >> id:agent-next-check")
            .unwrap_or(false)
    })
    .unwrap();
    app.press("id:agent-next-1").unwrap();
    app.wait_until("chip 2 shows its check", wait, |s| {
        s.matches("id:agent-next-1 >> id:agent-next-check")
            .unwrap_or(false)
    })
    .unwrap();
    assert_eq!(
        box_text(&checks, &mut sent),
        "Use the airway counts.\\nRun pathway enrichment\\nList the top 20 genes"
    );

    // The first picked again: its line comes back out, the rest stay.
    app.press("id:agent-next-0").unwrap();
    app.wait_until("chip 1 loses its check", wait, |s| {
        !s.matches("id:agent-next-0 >> id:agent-next-check")
            .unwrap_or(true)
    })
    .unwrap();
    assert!(checked(&app, 1));
    assert_eq!(
        box_text(&checks, &mut sent),
        "Use the airway counts.\\nList the top 20 genes"
    );

    // Sending sends what the box holds and empties it, as before.
    app.press("id:agent-send").unwrap();
    for _ in 0..100 {
        if box_text(&checks, &mut sent).is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(box_text(&checks, &mut sent), "");
    // The sent message: the typed line and the picked one, in that order,
    // each on its own line (its line break kept, not flowed into a space).
    app.wait_for_within(
        "text:/^Use the airway counts\\.\\nList the top 20 genes$/",
        wait,
    )
    .unwrap();
    let sent = app
        .screen()
        .layout("text:/^Use the airway counts/")
        .unwrap()
        .unwrap()
        .bounds
        .size
        .height
        .0;
    // One line of a message, the first one sent: a reply's lines are
    // further apart since 2026-12-18 (Q1477).
    let one = app
        .screen()
        .layout("id:agent-sent >> text:Compare treated and control")
        .unwrap()
        .unwrap()
        .bounds
        .size
        .height
        .0;
    assert!(
        sent > 1.8 * one,
        "the sent message is {sent} points high where one line is {one}"
    );
    app.wait_for_within("text:Local agent reply.", wait)
        .unwrap();
    // The new reply has no suggestions: the old chips are gone.
    assert!(!app.screen().matches("id:agent-next-0").unwrap());

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
