//! The new conversation page's Start with follows the Console (Juanjose,
//! 2026-12-17, Q1443). Its reading of the project's sessions and of a
//! table in the Console's session ran once, as the window opened with no
//! daemon yet, and never again: the live sessions went unnamed and
//! "Summarise …" never showed. Now the page reads again when the Console's
//! session changes, when a run of one's own ends in it while the page
//! shows, and when the page comes back.
//!
//! Against a fresh home, an isolated daemon, stand-ins for both agents and
//! the tests' own Python kernel; it never contacts a provider.

#![cfg(target_os = "macos")]

use std::{os::unix::fs::PermissionsExt as _, process::Stdio, time::Duration};

use nsh_testing::Headless;
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// Types `code` into the Console, runs it and waits for `printed`.
fn run(app: &mut Headless, code: &str, printed: &str, wait: Duration) {
    app.type_text("id:console-input", code).unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within(&format!("text:{printed}"), wait)
        .unwrap();
}

#[test]
fn start_with_follows_the_consoles_tables() {
    let (Some(exe), Some(python)) = (support::sandhilld(), common::python()) else {
        eprintln!("skipping: build sandhilld and install Python first");
        return;
    };
    let temp = common::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    let project = root.join("airway");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let bin = root.join("bin");
    let jupyter = root.join("jupyter");
    let old = project.join(".sandhill/agents/42");
    for folder in [&home, &bin, &old] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let has_kernel = support::interpreter_probe(&python, &["-IB", "-c", "import ipykernel"], &home)
        .is_some_and(|output| output.status.success());
    if !has_kernel {
        eprintln!("skipping: the test Python has no ipykernel");
        return;
    }
    // Stand-ins for both agents come first on PATH, so the daemon never
    // finds a real one.
    support::fake_codex(&bin.join("codex"), &python);
    let claude = bin.join("claude");
    std::fs::write(&claude, "#!/bin/sh\nprintf '1.0.0 (test CLI)\\n'\n").unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o700)).unwrap();
    let search = std::env::join_paths([bin.clone()].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    support::write_kernelspec(
        &jupyter,
        "start-test-python",
        json!({"argv": [python, "-m", "ipykernel_launcher", "-f", "{connection_file}"],
               "display_name": "Start Test Python", "language": "python"}),
    );
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\npython = \"start-test-python\"\n",
    )
    .unwrap();
    // A saved conversation to open, so the page can be left and come back.
    std::fs::write(
        old.join("conversation.json"),
        json!({"id": "42", "kind": "retired-agent", "title": "Old conversation",
               "created_ms": 1, "updated_ms": 2})
        .to_string(),
    )
    .unwrap();
    let saved = [
        json!({"kind": "prompt", "turn": "old", "text": "An earlier question"}),
        json!({"kind": "text", "turn": "old", "message": "reply", "index": 0, "text": "Saved reply."}),
    ]
    .into_iter()
    .enumerate()
    .map(|(seq, event)| format!("{}\n", json!({"seq": seq, "event": event})))
    .collect::<String>();
    std::fs::write(old.join("chat.jsonl"), saved).unwrap();
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("PATH", search)
            .env("JUPYTER_PATH", &jupyter)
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
    let wait = Duration::from_secs(60);
    // What never came before the fix; short, so a failing run ends soon.
    let page = Duration::from_secs(20);
    support::open_project(&mut app, &project, wait);
    support::trust_project(&mut app, wait);
    app.wait_for_within("id:agent-start >> text:Works on all of airway.", wait)
        .unwrap();
    assert!(!app.screen().matches("id:agent-starters").unwrap());
    // An ordinary project has one layout: no Guided | Full capsule
    // (Juanjose, 2026-12-21, Q1543).
    assert!(app.screen().matches("id:title-buttons").unwrap());
    assert!(!app.screen().matches("id:layout-capsule").unwrap());

    // Python starts in the Console: the page names the live session.
    // Variables stays in front, so it reads the session after each run as
    // the page does.
    app.press("id:tab-variables").unwrap();
    app.press("id:tab-console").unwrap();
    app.wait_for_within(
        "id:console-empty >> id:start-offered-kernel >> text:/^Start Python /",
        wait,
    )
    .unwrap();
    app.press("id:console-empty >> id:start-offered-kernel")
        .unwrap();
    app.wait_for_within("id:console-input", wait).unwrap();
    app.wait_for_within("text:No variables yet.", Duration::from_secs(120))
        .unwrap();
    app.wait_for_within(
        "id:agent-start >> text:Works on all of airway and its live sessions.",
        page,
    )
    .unwrap();

    // A table made while the page shows: Start with offers it. The tests'
    // Python has no pandas; the daemon takes a value whose type is named
    // DataFrame and has `iloc` for a table, so a stand-in does.
    run(
        &mut app,
        "DataFrame = type('DataFrame', (), {'iloc': None}); genes = DataFrame(); print('table ' + 'made')",
        "table made",
        wait,
    );
    app.wait_for_within("id:agent-starter >> text:Summarise", page)
        .unwrap();
    assert!(
        app.screen()
            .matches("id:agent-starter >> text:genes")
            .unwrap()
    );

    // One made while a conversation shows is offered once the page comes
    // back.
    app.press("id:agent-history").unwrap();
    app.wait_for_within("id:agent-history-item >> text:Read only", wait)
        .unwrap();
    app.press("id:agent-history-item").unwrap();
    app.wait_for_within("id:agent-transcript >> text:Saved reply.", wait)
        .unwrap();
    run(
        &mut app,
        "del genes; counts = DataFrame(); print('table ' + 'swapped')",
        "table swapped",
        wait,
    );
    app.press("id:agent-new").unwrap();
    app.wait_for_within("id:agent-starter >> text:counts", page)
        .unwrap();
    assert!(
        !app.screen()
            .matches("id:agent-starter >> text:genes")
            .unwrap()
    );
    // Pressed, it fills the box with the table as an @ chip and sends
    // nothing.
    app.press("id:agent-starter >> text:Summarise").unwrap();
    app.wait_for_within(
        "text:Summarise counts: its columns, missing values and anything odd.",
        wait,
    )
    .unwrap();
    app.wait_for_within("id:agent-refs >> text:counts", wait)
        .unwrap();
    assert!(!bin.join("messages.jsonl").exists());

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
