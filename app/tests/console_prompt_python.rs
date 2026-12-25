//! Enter on unfinished Python while the kernel is busy (Juanjose,
//! 2026-12-17, Q1458 B), with a real ipykernel, against a home and a daemon
//! of the test's own: right after a run whose Variables read isn't over, and
//! while code runs, unfinished code gets its `...` line, with Python's
//! indent, said by the session's own Python started apart from the kernel,
//! and doesn't run; finished, it runs.
//!
//! Skips (with a message) without sandhilld, or without a Python with
//! ipykernel.

#![cfg(target_os = "macos")]

use std::{path::Path, process::Stdio, time::Duration};

use nsh_testing::Headless;
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// The draft: the prompt editor's text, as its input reports it.
fn draft(screen: &nsh_testing::Screen) -> String {
    screen
        .input_text("id:console-input")
        .unwrap()
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn the_console_continues_unfinished_python_while_the_kernel_is_busy() {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let Some(python) = common::python_with_ipykernel() else {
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
        "prompt-test-python",
        json!({"argv": [python, "-m", "ipykernel_launcher", "-f", "{connection_file}"],
               "display_name": "Prompt Test Python", "language": "python"}),
    );
    std::fs::create_dir_all(project.join(".sandhill")).unwrap();
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\npython = \"prompt-test-python\"\n",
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
    // Variables, read after each run, says when the kernel is ready.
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

    // Python is busy until the test makes a file, however slow the Mac is.
    // First with a variable that takes that long to read: the Variables
    // list's read after each run.
    let (read, ran) = (root.join("read"), root.join("ran"));
    let until = |file: &Path| {
        let file = file.display();
        format!("[time.sleep(0.05) for _ in iter(pathlib.Path(\"{file}\").exists, True)]")
    };
    app.type_text(
        "id:console-input",
        &format!(
            "import pathlib, time; Slow = type(\"Slow\", (), {{\"__repr__\": lambda self: \
             ({}, \"slow\")[1]}}); slow = Slow(); \"bound\"",
            until(&read)
        ),
    )
    .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:console-runs >> text:'bound'", slow)
        .unwrap();
    app.wait_for_within("id:console-input-box >> id:console-prompt-mark", wait)
        .unwrap();
    // Typed at once: Python is still busy after Enter's second, and the
    // session's own Python says the code isn't finished, with the next
    // line's indent, long before the read ends.
    app.type_text("id:console-input", "for i in range(3):")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_until("Python's indent", wait, |s| {
        draft(s) == "for i in range(3):\n    "
    })
    .unwrap();
    std::fs::write(read, "").unwrap();
    assert!(
        app.screen()
            .matches("id:console-input-box >> text:/^\\.\\.\\./")
            .unwrap()
    );
    assert!(
        !app.screen()
            .matches("id:console-runs >> text:/for i in range/")
            .unwrap()
    );
    // A block ends with an empty line, as in IPython.
    app.type_text("id:console-input", "print(i * 2, end=\" \")")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_until("another indented line", wait, |s| {
        draft(s) == "for i in range(3):\n    print(i * 2, end=\" \")\n    "
    })
    .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:console-runs >> text:/0 2 4/", slow)
        .unwrap();

    // While code runs, unfinished code gets its `...` line, and isn't
    // queued; finished, it is, and runs after. (The editor closes the
    // brackets typed, so the unfinished code is a block.)
    app.type_text("id:console-input", &format!("del slow; {}", until(&ran)))
        .unwrap();
    app.press_key("enter").unwrap();
    // Enter asks Python first when the run before is still being read.
    app.wait_until("the code to be sent", wait, |s| draft(s).is_empty())
        .unwrap();
    app.wait_for_within("id:console-input-box >> id:console-busy", wait)
        .unwrap();
    app.type_text("id:console-input", "for k in range(2):")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_until("an indented line", wait, |s| {
        draft(s) == "for k in range(2):\n    "
    })
    .unwrap();
    assert!(
        app.screen()
            .matches("id:console-input-box >> id:console-busy")
            .unwrap()
    );
    assert!(
        !app.screen()
            .matches("id:console-runs >> text:/for k in range/")
            .unwrap()
    );
    app.type_text("id:console-input", "print(k + 10, end=\" \")")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_until("another indented line", wait, |s| {
        draft(s).ends_with("\n    ")
    })
    .unwrap();
    app.press_key("enter").unwrap();
    std::fs::write(ran, "").unwrap();
    app.wait_for_within("id:console-runs >> text:/10 11/", slow)
        .unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
