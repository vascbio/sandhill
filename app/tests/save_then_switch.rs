//! A save whose answer comes after its tab was left (2026-12-21), on nsh's
//! headless driver with a home and a daemon of the test's own: Save on a
//! script with unsaved changes, another tab brought in front before the
//! daemon answers (the daemon held still, so the answer surely comes
//! after), then the answer.
//!
//! - The tab left is saved, not marked unsaved.
//! - Closing the project then asks nothing. Before, it asked to save the
//!   tab, offering Save and Close where the test presses Close: what
//!   `headless.rs` hit now and then, when its next click beat the answer
//!   to a save.
//!
//! Skips (with a message) when sandhilld isn't built. A file of its own,
//! so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// Sends the check aid a command and returns its answer: the `n`th line
/// containing `answer`, `n` being how often the command was sent.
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

/// Asks the check aid for the tabs ("file-tabs: *analysis.R (unsaved) |
/// other.R · …") until `done` holds for them, `wait` at most.
fn tabs_until(
    app: &mut Headless,
    checks: &Path,
    sent: &mut String,
    what: &str,
    wait: Duration,
    done: impl Fn(&str) -> bool,
) {
    let start = std::time::Instant::now();
    loop {
        let said = check(checks, sent, "file-tabs", "file-tabs:");
        let tabs = said.split(" · ").next().unwrap_or_default().to_string();
        if done(&tabs) {
            return;
        }
        assert!(start.elapsed() < wait, "{what}: {tabs}");
        app.wait(Duration::from_millis(100)).unwrap();
    }
}

/// Holds the daemon still (`STOP`) or lets it go on (`CONT`).
fn signal(pid: u32, which: &str) {
    let status = std::process::Command::new("/bin/kill")
        .args([&format!("-{which}"), &pid.to_string()])
        .status()
        .unwrap();
    assert!(status.success(), "kill -{which} {pid}");
}

#[test]
fn a_save_answered_after_its_tab_was_left_leaves_it_saved() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let checks = root.join("checks");
    let project = root.join("airway");
    for folder in [&home, &checks, &project] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let script = project.join("analysis.R");
    std::fs::write(&script, "x <- 1\n").unwrap();
    std::fs::write(project.join("other.R"), "a <- 1\n").unwrap();
    support::settings_already_asked(&home, &project);
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &socket,
    );
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("SANDHILL_CHECKS", &checks);
        support::set_daemon(&dir, &exe, &state, false);
        std::env::set_var("SANDHILL_GLASS", "0");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    sandhill::init().unwrap();

    let mut app = Headless::start(support::app_config(1650.0, 962.0)).unwrap();
    let wait = Duration::from_secs(60);
    let mut sent = String::new();
    support::open_project(&mut app, &project, wait);
    support::trust_project(&mut app, wait);

    // Both scripts in tabs, analysis.R in front with an unsaved line.
    for rel in ["analysis.R", "other.R", "analysis.R"] {
        check(
            &checks,
            &mut sent,
            &format!("open {rel}"),
            &format!("did: open {rel}"),
        );
        tabs_until(
            &mut app,
            &checks,
            &mut sent,
            &format!("{rel} in front"),
            wait,
            |tabs| tabs.contains(&format!("*{rel}")),
        );
    }
    app.wait_for_within("id:document", wait).unwrap();
    app.type_text("id:document", "y <- 2\n").unwrap();
    tabs_until(
        &mut app,
        &checks,
        &mut sent,
        "the line unsaved",
        wait,
        |tabs| tabs.contains("*analysis.R (unsaved)"),
    );

    // Save, and other.R in front before the daemon answers.
    let pid = serve.id();
    signal(pid, "STOP");
    app.press("id:save").unwrap();
    app.press("id:file-tab-other.R").unwrap();
    tabs_until(
        &mut app,
        &checks,
        &mut sent,
        "other.R in front",
        wait,
        |tabs| tabs.contains("*other.R"),
    );
    signal(pid, "CONT");

    // Written, and its tab saved.
    support::wait_outside(&mut app, "the save written", wait, || {
        std::fs::read_to_string(&script).is_ok_and(|t| t == "y <- 2\nx <- 1\n")
    });
    tabs_until(
        &mut app,
        &checks,
        &mut sent,
        "analysis.R saved in its tab",
        wait,
        |tabs| tabs.contains("analysis.R") && !tabs.contains("(unsaved)"),
    );

    // Closing the project asks nothing to save: a question would offer
    // Save and Close, not the Close pressed here, and fail as `headless.rs`
    // did.
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let seen = asked.clone();
    app.on_dialog(move |d| {
        seen.lock()
            .unwrap()
            .push(d.title.clone().unwrap_or_default());
        nsh_testing::DialogAnswer::Press("Close".into())
    });
    app.press("id:close-project-airway").unwrap();
    support::welcome_back(&mut app, wait);
    assert!(
        asked.lock().unwrap().is_empty(),
        "{:?}",
        asked.lock().unwrap()
    );

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
