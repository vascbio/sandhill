//! Closing as before 2026-12-01, stage 3 of
//! `docs/design/done/welcome-back-plan.md`, on nsh's headless driver: Window →
//! New Window shows Welcome as it was left, and closing Welcome while the
//! main window is open hides it. Closing the main window closes its
//! projects one by one, each asking what its × asks: a project with an
//! unsaved file asks "Close …?", and Cancel keeps the window with the
//! projects not yet closed; an edited linked data file asks "Save changes
//! to the original?", whose Cancel keeps the window too; answered Save
//! Original, the last project closes, the main window with it, and Welcome
//! comes back as it was left. The last project's × does the same.
//! Closing Welcome alone asks "Quit Sandhill?".
//!
//! Against a test-owned sandhilld and a home of the test's own; the
//! analysis's `data/TP53.tsv` links to `lab/` outside it, as an analysis's
//! data links do. Skips (with a message) when sandhilld isn't built. A file
//! of its own, so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nsh_testing::{DialogAnswer, Headless};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::menu_bar::{choose_from, watch_menu_bar};

/// Sends the check aid a command and returns its answer: the first line
/// containing `answer` logged after it was sent.
fn check(checks: &Path, sent: &mut String, command: &str, answer: &str) -> String {
    let log = checks.join("log");
    let answers = || -> Vec<String> {
        fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .filter(|l| l.contains(answer))
            .map(str::to_string)
            .collect()
    };
    let before = answers().len();
    sent.push_str(command);
    sent.push('\n');
    fs::write(checks.join("commands"), sent.as_bytes()).unwrap();
    for _ in 0..600 {
        let now = answers();
        if now.len() > before {
            return now[before].clone();
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!(
        "the check aid never said {answer:?}: {}",
        fs::read_to_string(&log).unwrap_or_default()
    );
}

/// Whether window `id` is open and showing.
fn shows(app: &mut Headless, id: &str) -> bool {
    app.window_state(id)
        .unwrap()
        .is_some_and(|state| state.visible)
}

/// Waits until window `id` shows, or until it doesn't.
fn wait_window(app: &mut Headless, id: &str, showing: bool) {
    for _ in 0..600 {
        if shows(app, id) == showing {
            return;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    panic!(
        "the {id} window {}: {:?}",
        if showing { "never showed" } else { "stayed" },
        app.window_state(id)
    );
}

/// The raised, selected row of Welcome's sidebar (white in light, as the
/// headless driver draws), by its test id.
fn raised_row(app: &Headless) -> Option<String> {
    let screen = app.screen();
    let rows: Vec<String> = screen
        .layout_nodes()
        .iter()
        .filter_map(|n| n.test_id.as_deref())
        .filter(|t| t.starts_with("page-") || t.starts_with("device-"))
        .map(str::to_string)
        .collect();
    rows.into_iter().find(|row| {
        screen
            .view_style(&format!("id:welcome-sidebar >> id:{row}"))
            .ok()
            .flatten()
            .is_some_and(|s| s.background_color == Some(0xFFFFFFFF))
    })
}

/// Waits until `id` is Welcome's selected sidebar row.
fn wait_raised(app: &mut Headless, id: &str) {
    for _ in 0..600 {
        if raised_row(app).as_deref() == Some(id) {
            return;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    panic!(
        "{id} never became the selected row: {:?} is",
        raised_row(app)
    );
}

/// The project settings question, when it is asked: Not now.
fn not_now_if_asked(app: &mut Headless, wait: Duration) {
    if app
        .wait_for_within("text:Not now", Duration::from_secs(5))
        .is_ok()
    {
        app.press("text:Not now").unwrap();
        app.wait_for_gone("text:Not now", wait).unwrap();
    }
}

#[test]
fn closing_brings_welcome_back_as_before() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    // This is the only test in its process. A caught panic on the engine
    // thread can leave Welcome usable and still needs to fail the test.
    let panicked = Arc::new(AtomicBool::new(false));
    let seen = panicked.clone();
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        seen.store(true, Ordering::Relaxed);
        report(info);
    }));
    let dir = common::tempdir().unwrap();
    // As the daemon names it (/var is /private/var).
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let checks = root.join("checks");
    let gbm = root.join("projects/gbm");
    let analysis = root.join("projects/TP53 analysis");
    let lab = root.join("lab");
    for folder in [&home, &checks, &gbm, &analysis.join("data"), &lab] {
        fs::create_dir_all(folder).unwrap();
    }
    fs::write(gbm.join("analysis.R"), "x <- 1\n").unwrap();
    let original = lab.join("TP53.tsv");
    let first = "gene\tlog2fc\nTP53\t1.2\n";
    fs::write(&original, first).unwrap();
    let (linked_rel, notes_rel) = ("data/TP53.tsv", "notes.txt");
    symlink(&original, analysis.join(linked_rel)).unwrap();
    let notes = analysis.join(notes_rel);
    fs::write(&notes, "TP53 targets\n").unwrap();
    // R and Python's set-up put off, and neither project asks for its
    // settings.
    fs::create_dir_all(home.join(".sandhill/app")).unwrap();
    fs::write(
        home.join(".sandhill/app/gpui.json"),
        serde_json::json!({
            "environmentSetupDeferred": true,
            "settingsAsked": [gbm.display().to_string(), analysis.display().to_string()],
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
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    sandhill::init().unwrap();

    let config = support::app_config(1650.0, 962.0);
    let mut app = Headless::start(config).unwrap();
    let bar = watch_menu_bar(&mut app);
    let long = Duration::from_secs(60);
    let mut sent = String::new();
    // Each question asked ("Close …?") and its description, answered with
    // `answer`.
    let asked = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
    let answer = Arc::new(Mutex::new("Cancel".to_string()));
    let (seen, pressed) = (asked.clone(), answer.clone());
    app.on_dialog(move |d| {
        seen.lock().unwrap().push((
            d.title.clone().unwrap_or_default(),
            d.message.clone().unwrap_or_default(),
        ));
        DialogAnswer::Press(pressed.lock().unwrap().clone())
    });
    let asked_count = |asked: &Arc<Mutex<Vec<(String, String)>>>| asked.lock().unwrap().len();

    // gbm opens from Welcome (File → Open Folder… on This Mac), and
    // Welcome steps aside on This Mac's page.
    app.wait_for_within("id:welcome-sidebar", long).unwrap();
    app.on_pick_paths(vec![gbm.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    support::trust_project(&mut app, long);
    not_now_if_asked(&mut app, long);
    app.wait_for_within("id:project-capsule-gbm", long).unwrap();
    wait_window(&mut app, "welcome", false);

    // Window → New Window: Welcome, as it was left, then left on General.
    choose_from(&mut app, &bar, "Window", "New Window");
    wait_window(&mut app, "welcome", true);
    wait_raised(&mut app, "device-local");
    app.press("id:welcome-sidebar >> id:page-general").unwrap();
    wait_raised(&mut app, "page-general");
    // Closing it while the main window is open hides it, asking nothing.
    app.press_window_close("welcome").unwrap();
    wait_window(&mut app, "welcome", false);
    assert!(shows(&mut app, "main"));
    assert!(!app.screen().matches("id:quit-card").unwrap());
    assert!(!app.quit());

    // The analysis beside gbm (the check aid's window 2 until gbm closes),
    // its notes edited and not saved.
    app.on_pick_paths(vec![analysis.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    support::trust_project(&mut app, long);
    not_now_if_asked(&mut app, long);
    app.wait_for_within("id:project-capsule-TP53 analysis", long)
        .unwrap();
    check(
        &checks,
        &mut sent,
        &format!("@2 open {notes_rel}"),
        &format!("did: open {notes_rel}"),
    );
    app.wait_for_within("id:document >> text:/TP53 targets/", long)
        .unwrap();
    app.type_text("id:document", "ATM\n").unwrap();
    let tabs = |sent: &mut String, n: usize| {
        check(&checks, sent, &format!("@{n} file-tabs"), "file-tabs:")
    };
    let said = tabs(&mut sent, 2);
    assert!(said.contains(&format!("{notes_rel} (unsaved)")), "{said}");

    // Closing the main window: gbm closes, the analysis asks, and Cancel
    // keeps the window with the analysis, its file still unsaved.
    app.press_window_close("main").unwrap();
    app.wait_until("the close question", long, |_| asked_count(&asked) == 1)
        .unwrap();
    assert_eq!(
        asked.lock().unwrap()[0],
        (
            "Close TP53 analysis?".to_string(),
            "1 unsaved file will be saved.".to_string()
        )
    );
    app.wait_for_gone("id:project-capsule-gbm", long).unwrap();
    app.wait_for_within("id:project-capsule-TP53 analysis", long)
        .unwrap();
    assert!(shows(&mut app, "main"));
    assert!(!shows(&mut app, "welcome"));
    let said = tabs(&mut sent, 1);
    assert!(said.contains(&format!("{notes_rel} (unsaved)")), "{said}");

    // The linked data file edited too: closing the window, Save and Close
    // asks "Save changes to the original?"; its Cancel keeps the window,
    // the edit unsaved and the original as it was.
    check(
        &checks,
        &mut sent,
        &format!("open {linked_rel}"),
        &format!("did: open {linked_rel}"),
    );
    app.wait_for_within("id:csv-question", long).unwrap();
    app.press("id:csv-open").unwrap();
    app.wait_for_gone("id:csv-question", long).unwrap();
    app.wait_for_within("id:document >> text:/TP53/", long)
        .unwrap();
    app.type_text("id:document", "MDM2\n").unwrap();
    *answer.lock().unwrap() = "Save and Close".to_string();
    app.press_window_close("main").unwrap();
    app.wait_until("the close question again", long, |_| {
        asked_count(&asked) == 2
    })
    .unwrap();
    assert_eq!(
        asked.lock().unwrap()[1],
        (
            "Close TP53 analysis?".to_string(),
            "2 unsaved files will be saved.".to_string()
        )
    );
    let card = format!(
        "id:linked-card >> text:{}",
        support::literal(&original.display().to_string())
    );
    app.wait_for_within(&card, long).unwrap();
    assert!(
        app.screen()
            .matches("id:linked-card >> text:Save changes to the original?")
            .unwrap()
    );
    app.press("id:linked-cancel").unwrap();
    app.wait_for_gone("id:linked-card", long).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(shows(&mut app, "main"));
    app.wait_for_within("id:project-capsule-TP53 analysis", long)
        .unwrap();
    let said = tabs(&mut sent, 1);
    assert!(said.contains(&format!("{linked_rel} (unsaved)")), "{said}");
    assert_eq!(fs::read_to_string(&original).unwrap(), first);
    assert_eq!(fs::read_link(analysis.join(linked_rel)).unwrap(), original);

    // The window closed again, Save and Close, then Save Original: the
    // original is written, the last project closes, the main window closes
    // and Welcome comes back as it was left, on General.
    app.press_window_close("main").unwrap();
    app.wait_until("the close question a third time", long, |_| {
        asked_count(&asked) == 3
    })
    .unwrap();
    app.wait_for_within(&card, long).unwrap();
    app.press("id:linked-save").unwrap();
    wait_window(&mut app, "main", false);
    wait_window(&mut app, "welcome", true);
    wait_raised(&mut app, "page-general");
    assert!(
        fs::read_to_string(&original).unwrap().contains("MDM2"),
        "{}",
        fs::read_to_string(&original).unwrap()
    );
    assert_eq!(fs::read_link(analysis.join(linked_rel)).unwrap(), original);
    assert!(fs::read_to_string(&notes).unwrap().contains("ATM"));
    assert!(!app.screen().matches("id:quit-card").unwrap());

    // gbm again, then its × with nothing unsaved: the last project closes,
    // asking nothing, the main window with it, and Welcome comes back.
    app.on_pick_paths(vec![gbm.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:project-capsule-gbm", long).unwrap();
    wait_window(&mut app, "main", true);
    app.press("id:close-project-gbm").unwrap();
    wait_window(&mut app, "main", false);
    wait_window(&mut app, "welcome", true);
    assert_eq!(asked_count(&asked), 3);

    // Closing Welcome alone asks to quit; Cancel keeps it.
    app.press_window_close("welcome").unwrap();
    app.wait_for_within("id:quit-card >> text:Quit Sandhill?", long)
        .unwrap();
    app.press("id:quit-cancel").unwrap();
    app.wait_for_gone("id:quit-card", long).unwrap();
    assert!(shows(&mut app, "welcome"));
    assert!(!app.quit());

    drop(app); // Joins the engine thread before checking for panics.
    let _ = serve.kill();
    let _ = serve.wait();
    assert!(
        !panicked.load(Ordering::Relaxed),
        "a thread panicked during the closing test"
    );
}
