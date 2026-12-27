//! The Console while code runs (Juanjose, 2026-12-07, Q926,
//! `docs/design/done/running-indicator-plan.md`; still since 2026-12-13,
//! Q1292–Q1294, `docs/design/static-running-mark-plan.md`), with a real
//! Python kernel against a home and a daemon of the test's own: the
//! running mark (test id `spinner`) in the prompt mark's place, "running
//! 1.0s" at the line's end from 1 second, then "took 5.0s" in its place and
//! after the run's first line until something is typed; a quick command
//! says neither, a quick failure still says "failed after" (Juanjose,
//! 2026-12-07, Q932), and the Console tab's mark and time while the
//! Terminal is in front. Stop is heard while a loop prints without end, and
//! what comes one line at a time shows whole and in order (2026-12-27).
//! Python only, so no R starts.
//!
//! Skips (with a message) without sandhilld, or without a Python with
//! ipykernel (`SANDHILL_TEST_PYTHON` or `tests/.venv`).

use std::{process::Stdio, time::Duration};

use nsh_testing::Headless;
use serde_json::json;

use crate::{common, support};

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

    // A long one: the running mark at once, the time from 1 second.
    app.type_text("id:console-input", "import time; time.sleep(5)")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within(
        "id:console-input-box >> id:console-busy >> id:spinner",
        wait,
    )
    .unwrap();
    app.wait_until("running from 1 second", wait, |s| {
        starting(s, "running ") == 1
    })
    .unwrap();

    // The Terminal in front: the Console tab carries the mark and time.
    app.press("id:tab-terminal").unwrap();
    app.wait_for_within("id:tab-console >> id:spinner", wait)
        .unwrap();
    app.wait_for_within("id:tab-console >> id:console-tab-time", wait)
        .unwrap();
    app.press("id:tab-console").unwrap();
    app.wait_for_gone("id:tab-console >> id:spinner", wait)
        .unwrap();

    // It ends: the prompt mark is back, "took" in the running time's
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

    // A loop that prints without end leaves the window its turns: Stop is
    // heard.
    app.clear("id:console-input").unwrap();
    let poured = root.join("poured");
    let endless = format!(
        "import itertools; [print('TP53', flush=True) or i == 5000 and open({:?}, 'w').close() for i in itertools.count()]",
        poured.display()
    );
    app.type_text("id:console-input", &endless).unwrap();
    app.press_key("enter").unwrap();
    let since = std::time::Instant::now();
    while !poured.exists() {
        assert!(since.elapsed() < slow, "the loop never printed 5,000 lines");
        app.wait(Duration::from_millis(50)).unwrap();
    }
    app.press("label:Interrupt running code").unwrap();
    app.wait_for_within("id:console-runs >> text:/KeyboardInterrupt/ >> nth=0", wait)
        .unwrap_or_else(|err| {
            // A window that never gets a turn wouldn't close either.
            let _ = serve.kill();
            panic!("Stop wasn't heard: {err}")
        });
    app.wait_for_gone("id:console-input-box >> id:console-busy", wait)
        .unwrap();
    // Many small outputs, one message each: none lost, doubled or moved.
    app.type_text(
        "id:console-input",
        "for i in range(400): print('gene', i, flush=True)",
    )
    .unwrap();
    app.press_key("enter").unwrap();
    let genes: String = (0..400).map(|i| format!("gene {i}\n")).collect();
    app.wait_until("every gene once, in order", slow, |s| {
        s.shows(genes.trim_end())
    })
    .unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
