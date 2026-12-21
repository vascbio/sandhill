//! The title bar's tabs come to rest at every width (Juanjose, 2026-12-21,
//! Q1547: "修"), on nsh's headless driver with a home and a daemon of the
//! test's own.
//!
//! At text size 18 in a 1650-point window, with another project open and
//! one file in front, the right column dragged from 880 points to 960 and
//! back, 5 points at a time: at each width the window settles within the
//! driver's 2 seconds and builds nothing more, the tabs neither folding nor
//! opening again on their own; on the way they fold, and they come back.
//! Before the fix, from about 910 points the open tab didn't fit and
//! folded, and the folded tab, wider than the open one, took room from the
//! other project's name and opened again, every frame: about 150% of the
//! processor and 30 MB more memory a second in the app.
//!
//! Skips (with a message) when sandhilld isn't built. A file of its own,
//! so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{px, size};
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

/// The check aid's `title-tabs` line ("title tabs: tabs · need 161.0 ·
/// room 190.0"): folded or not, the points the tabs need and their room.
fn title_tabs(line: &str) -> (bool, f32, f32) {
    let number = |after: &str| -> f32 {
        line.split(after)
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("no {after:?} in {line:?}"))
    };
    (
        line.starts_with("title tabs: folded"),
        number(" · need "),
        number(" · room "),
    )
}

#[test]
fn the_title_bars_tabs_come_to_rest_at_every_width() {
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
    let second = root.join("second");
    let airway = root.join("airway");
    for folder in [&home, &checks, &second, &airway] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(second.join("genes.csv"), "gene,count\nCD3E,12\n").unwrap();
    std::fs::write(
        airway.join("analysis.qmd"),
        "# Dexamethasone against untreated\nres <- results(dds)\n",
    )
    .unwrap();
    // Text size 18, and the R and Python question already asked in both
    // projects.
    let app_dir = home.join(sandhill_proto::APP_PATH);
    std::fs::create_dir_all(&app_dir).unwrap();
    let asked: Vec<String> = [&second, &airway]
        .iter()
        .map(|p| p.display().to_string())
        .collect();
    std::fs::write(
        app_dir.join("gpui.json"),
        serde_json::json!({
            "fonts": {"interfaceSize": 18, "codeSize": 14, "version": 2},
            "settingsAsked": asked,
        })
        .to_string(),
    )
    .unwrap();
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
    // Another project first, then airway in front of it, one file open.
    support::open_project(&mut app, &second, wait);
    support::trust_project(&mut app, wait);
    // The main window opens at 1470 points whatever the config says.
    app.set_viewport(size(px(1650.0), px(962.0))).unwrap();
    let open = format!("welcome open local {}", airway.display());
    check(&checks, &mut sent, &open, &format!("did: {open}"));
    support::trust_project(&mut app, wait);
    check(
        &checks,
        &mut sent,
        "@2 open analysis.qmd",
        "did: open analysis.qmd",
    );
    app.wait_for_within("id:file-tab-analysis.qmd", wait)
        .unwrap();

    // The right column from its 495 points to 880.
    check(
        &checks,
        &mut sent,
        "@2 drag right -385",
        "did: drag right -385",
    );
    let at_rest = |app: &mut Headless, sent: &mut String, width: u32| -> bool {
        assert!(
            app.settle(),
            "with the right column at {width} points the window never comes to rest"
        );
        let built = app.work_counts().unwrap().mount_items;
        let said = check(&checks, sent, "@2 title-tabs", "title tabs:");
        app.wait(Duration::from_millis(300)).unwrap();
        let again = check(&checks, sent, "@2 title-tabs", "title tabs:");
        let more = app.work_counts().unwrap().mount_items - built;
        assert_eq!(
            said, again,
            "at {width} points the tabs changed on their own"
        );
        assert!(
            more < 20,
            "at {width} points the window built {more} things more while nothing changed"
        );
        let (folded, need, room) = title_tabs(&said);
        if !folded {
            assert!(need <= room + 0.5, "at {width} points: {said}");
        }
        folded
    };

    // Narrower and narrower: they fold on the way, and rest everywhere.
    let mut width = 880;
    let mut seen = vec![at_rest(&mut app, &mut sent, width)];
    while width < 960 {
        check(&checks, &mut sent, "@2 drag right -5", "did: drag right -5");
        width += 5;
        seen.push(at_rest(&mut app, &mut sent, width));
    }
    assert!(!seen[0], "at 880 points the tab should fit: {seen:?}");
    assert!(
        *seen.last().unwrap(),
        "at 960 points it should fold: {seen:?}"
    );
    // And back: they come back, resting everywhere.
    while width > 880 {
        check(&checks, &mut sent, "@2 drag right 5", "did: drag right 5");
        width -= 5;
        seen.push(at_rest(&mut app, &mut sent, width));
    }
    assert!(!seen.last().unwrap(), "back at 880 points: {seen:?}");

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
