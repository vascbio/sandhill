//! The Console while code runs (Juanjose, 2026-12-07, Q926,
//! `docs/design/done/running-indicator-plan.md`), with a real Python kernel
//! against a home and a daemon of the test's own: the working spinner in
//! the prompt mark's place, "running 4s" at the line's end only from 3
//! seconds, then "took 5.0s" in its place and after the run's first line
//! until something is typed; a quick command says neither, a quick failure
//! still says "failed after" (Juanjose, 2026-12-07, Q932), and the Console
//! tab's spinner and time while the Terminal is in front. Python only, so
//! no R starts.
//!
//! Skips (with a message) without sandhilld, or without a Python with
//! ipykernel (`SANDHILL_TEST_PYTHON` or `tests/.venv`).

#![cfg(target_os = "macos")]

use std::{process::Stdio, time::Duration};

use nsh_testing::Headless;
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// How many texts on screen start with `words` ("running ", "took ").
fn starting(screen: &nsh_testing::Screen, words: &str) -> usize {
    screen
        .texts()
        .iter()
        .filter(|t| t.starts_with(words))
        .count()
}

#[test]
fn the_console_shows_a_command_running_and_how_long_it_took() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let Some(python) = common::python_with_ipykernel() else {
        eprintln!("skipping: no Python with ipykernel");
        return;
    };
    let temp = common::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    let project = root.join("project");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let jupyter = root.join("jupyter");
    for folder in [&home, &project, &jupyter] {
        std::fs::create_dir_all(folder).unwrap();
    }
    support::write_kernelspec(
        &jupyter,
        "running-test-python",
        json!({"argv": [python, "-m", "ipykernel_launcher", "-f", "{connection_file}"],
               "display_name": "Running Test Python", "language": "python"}),
    );
    std::fs::create_dir_all(project.join(".sandhill")).unwrap();
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\npython = \"running-test-python\"\n",
    )
    .unwrap();
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("JUPYTER_PATH", &jupyter)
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

    let config = support::app_config(1650.0, 962.0);
    let mut app = Headless::start(config).unwrap();
    let wait = Duration::from_secs(60);
    let slow = Duration::from_secs(120);
    support::open_project(&mut app, &project, wait);
    support::trust_project(&mut app, wait);
    app.press("id:tab-console").unwrap();
    // Variables says when the kernel is the Console's and ready.
    app.press("id:tab-variables").unwrap();
    app.wait_for_within(
        "id:console-empty >> id:start-offered-kernel >> text:/^Start Python /",
        wait,
    )
    .unwrap();
    app.press("id:console-empty >> id:start-offered-kernel")
        .unwrap();
    app.wait_for_within("id:console-input", wait).unwrap();
    app.wait_for_within("text:No variables yet.", slow).unwrap();
    app.type_text("id:console-input", "print('python ' + 'ready')")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:python ready", slow).unwrap();
    // A quick command says neither "running" nor "took" (Q932).
    app.wait_for_gone("id:console-input-box >> id:console-busy", wait)
        .unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    assert_eq!(
        starting(app.screen(), "took "),
        0,
        "{:?}",
        app.screen().texts()
    );
    assert_eq!(starting(app.screen(), "running "), 0);
    // A quick failure still says "failed after", at the prompt's end and
    // after its line.
    app.type_text("id:console-input", "1 / 0").unwrap();
    app.press_key("enter").unwrap();
    app.wait_until("failed after a quick failure", wait, |s| {
        starting(s, "failed after ") == 2
    })
    .unwrap();

    // A long one: the spinner at once, the time only from 3 seconds.
    app.type_text("id:console-input", "import time; time.sleep(5)")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within(
        "id:console-input-box >> id:console-busy >> id:spinner",
        wait,
    )
    .unwrap();
    assert_eq!(
        starting(app.screen(), "running "),
        0,
        "no time before 3 seconds: {:?}",
        app.screen().texts()
    );
    app.wait_until("running from 3 seconds", wait, |s| {
        starting(s, "running ") == 1
    })
    .unwrap();

    // The Terminal in front: the Console tab carries the spinner and time.
    app.press("id:tab-terminal").unwrap();
    app.wait_for_within("id:tab-console >> id:spinner", wait)
        .unwrap();
    app.wait_for_within("id:tab-console >> id:console-tab-time", wait)
        .unwrap();
    app.press("id:tab-console").unwrap();
    app.wait_for_gone("id:tab-console >> id:spinner", wait)
        .unwrap();

    // It ends: the prompt mark is back, "took" in the spinner's time's
    // place and after the run's first line.
    app.wait_for_gone("id:console-input-box >> id:console-busy", slow)
        .unwrap();
    // At the prompt's end and after the run's first line.
    app.wait_until("took at the prompt", wait, |s| starting(s, "took ") == 2)
        .unwrap();
    assert!(
        app.screen()
            .matches("id:console-runs >> id:console-run-took")
            .unwrap()
            && starting(app.screen(), "took 5") == 2,
        "{:?}",
        app.screen().texts()
    );
    // Typing takes the prompt's "took" away; the run keeps its own.
    app.type_text("id:console-input", "x").unwrap();
    app.wait_until("took gone once typing", wait, |s| starting(s, "took ") == 1)
        .unwrap();
    assert!(
        app.screen()
            .matches("id:console-runs >> id:console-run-took")
            .unwrap()
    );

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
