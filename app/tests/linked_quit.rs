//! Quitting with an unsaved edit to a linked data file (Juanjose,
//! 2026-12-05, `docs/decisions/devices.md`, the analysis links entry) on
//! nsh's headless driver, with a test-owned sandhilld and a home of the
//! test's own. An analysis's `data/TP53.tsv` and `data/BRCA1.tsv` link to
//! `lab/` outside it; `notes.txt` is its own.
//!
//! The quit card's Keep Running and Quit saves first, and a linked file
//! asks in the quit card's place, one at a time: Escape and Cancel stop
//! the quit and the edits stay unsaved. Save Original writes the original,
//! keeps the link and goes on to the next file; an original changed on
//! disk is the save conflict, and the quit stops with the edit kept. Once
//! each linked file is answered with Save Original, the quit goes on: the
//! ordinary file is saved as before, and Sandhill quits.
//!
//! Skips (with a message) when sandhilld isn't built. A file of its own,
//! so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime};

use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// Sends the check aid a command and returns its answer: the `n`th line
/// containing `answer` for the `n`th time `command` is sent.
fn check(checks: &Path, sent: &mut String, command: &str, answer: &str) -> String {
    sent.push_str(command);
    sent.push('\n');
    fs::write(checks.join("commands"), sent.as_bytes()).unwrap();
    let asked = sent.lines().filter(|l| *l == command).count();
    let log = checks.join("log");
    for _ in 0..600 {
        let text = fs::read_to_string(&log).unwrap_or_default();
        let answers: Vec<&str> = text.lines().filter(|l| l.contains(answer)).collect();
        if answers.len() >= asked {
            return answers[asked - 1].to_string();
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!(
        "the check aid never said {answer:?}: {}",
        fs::read_to_string(&log).unwrap_or_default()
    );
}

#[test]
fn quitting_asks_about_each_linked_data_file() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    // As the daemon names it (/var is /private/var).
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let checks = root.join("checks");
    let project = root.join("TP53 analysis");
    let lab = root.join("lab");
    for folder in [&home, &checks, &project.join("data"), &lab] {
        fs::create_dir_all(folder).unwrap();
    }
    let tp53 = lab.join("TP53.tsv");
    let brca1 = lab.join("BRCA1.tsv");
    let tp53_first = "gene\tlog2fc\nTP53\t1.2\n";
    let brca1_first = "gene\tlog2fc\nBRCA1\t-0.4\n";
    fs::write(&tp53, tp53_first).unwrap();
    fs::write(&brca1, brca1_first).unwrap();
    let (tp53_rel, brca1_rel, notes_rel) = ("data/TP53.tsv", "data/BRCA1.tsv", "notes.txt");
    symlink(&tp53, project.join(tp53_rel)).unwrap();
    symlink(&brca1, project.join(brca1_rel)).unwrap();
    let notes = project.join(notes_rel);
    fs::write(&notes, "TP53 targets\n").unwrap();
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
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    sandhill::init().unwrap();

    let config = support::app_config(1650.0, 962.0);
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);
    let mut sent = String::new();

    support::open_project(&mut app, &project, long);
    support::trust_project(&mut app, long);
    if app
        .wait_for_within("text:Not now", Duration::from_secs(5))
        .is_ok()
    {
        app.press("text:Not now").unwrap();
        app.wait_for_gone("text:Not now", long).unwrap();
    }

    // Each file opened as text and edited: BRCA1's table, the notes, then
    // TP53's table, which stays in front and is saved first.
    let open = |app: &mut Headless, sent: &mut String, rel: &str, shows: &str| {
        check(
            &checks,
            sent,
            &format!("open {rel}"),
            &format!("did: open {rel}"),
        );
        if rel.ends_with(".tsv") {
            app.wait_for_within("id:csv-question", long).unwrap();
            app.press("id:csv-open").unwrap();
            app.wait_for_gone("id:csv-question", long).unwrap();
        }
        app.wait_for_within(&format!("id:document >> text:/{shows}/"), long)
            .unwrap();
    };
    open(&mut app, &mut sent, brca1_rel, "BRCA1");
    app.type_text("id:document", "RAD51\n").unwrap();
    open(&mut app, &mut sent, notes_rel, "TP53 targets");
    app.type_text("id:document", "ATM\n").unwrap();
    open(&mut app, &mut sent, tp53_rel, "TP53");
    app.type_text("id:document", "MDM2\n").unwrap();

    let tabs = |sent: &mut String| check(&checks, sent, "file-tabs", "file-tabs:");
    let all_unsaved = |said: &str| {
        for rel in [tp53_rel, brca1_rel, notes_rel] {
            assert!(said.contains(&format!("{rel} (unsaved)")), "{said}");
        }
    };
    all_unsaved(&tabs(&mut sent));
    // The originals and the links as they were.
    let untouched = |original: &Path, rel: &str, text: &str| {
        assert_eq!(fs::read_to_string(original).unwrap(), text);
        assert_eq!(fs::read_link(project.join(rel)).unwrap(), original);
    };
    let asks_about = |original: &Path| {
        format!(
            "id:linked-card >> text:{}",
            support::literal(&original.display().to_string())
        )
    };
    let quit_and_keep = |app: &mut Headless| {
        app.quit_request().unwrap();
        app.wait_for_within("id:quit-card", long).unwrap();
        app.press("id:quit-keep-running-and-quit").unwrap();
    };
    // The quit stopped: no card, and Sandhill still open.
    let stopped = |app: &mut Headless| {
        app.wait_for_gone("id:linked-card", long).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        {
            let s = app.screen();
            assert!(!s.matches("id:quit-card").unwrap(), "{:?}", s.texts());
            assert!(!s.matches("id:linked-card").unwrap());
        }
        assert!(!app.quit());
    };

    // Quitting asks about the linked file in front, in the quit card's
    // place; Escape stops the quit and keeps every edit.
    quit_and_keep(&mut app);
    app.wait_for_within("id:linked-card", long).unwrap();
    {
        let s = app.screen();
        assert!(
            s.matches("id:linked-card >> text:Save changes to the original?")
                .unwrap()
        );
        assert!(s.matches(&asks_about(&tp53)).unwrap(), "{:?}", s.texts());
        assert!(!s.matches("id:quit-card").unwrap());
    }
    app.press_key("escape").unwrap();
    stopped(&mut app);
    all_unsaved(&tabs(&mut sent));
    untouched(&tp53, tp53_rel, tp53_first);
    untouched(&brca1, brca1_rel, brca1_first);

    // Cancel does the same.
    quit_and_keep(&mut app);
    app.wait_for_within(&asks_about(&tp53), long).unwrap();
    app.press("id:linked-cancel").unwrap();
    stopped(&mut app);
    all_unsaved(&tabs(&mut sent));
    untouched(&tp53, tp53_rel, tp53_first);
    untouched(&brca1, brca1_rel, brca1_first);

    // Save Original writes TP53's original, keeps its link and goes on to
    // the next linked file. BRCA1's original changed on disk meanwhile:
    // its Save Original is the save conflict, and the quit stops with the
    // edit kept.
    quit_and_keep(&mut app);
    app.wait_for_within(&asks_about(&tp53), long).unwrap();
    app.press("id:linked-save").unwrap();
    app.wait_for_within(&asks_about(&brca1), long).unwrap();
    assert!(!app.screen().matches("id:quit-card").unwrap());
    let saved = fs::read_to_string(&tp53).unwrap();
    assert!(
        saved.contains("TP53\t1.2") && saved.contains("MDM2"),
        "{saved:?}"
    );
    untouched(&tp53, tp53_rel, &saved);
    let theirs = "gene\tlog2fc\nBRCA1\t-0.9\n";
    fs::write(&brca1, theirs).unwrap();
    fs::File::options()
        .write(true)
        .open(&brca1)
        .unwrap()
        .set_times(
            fs::FileTimes::new()
                .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
        )
        .unwrap();
    app.press("id:linked-save").unwrap();
    app.wait_for_within(
        "text:Not saved: the file changed on disk. Reopen it to see the change.",
        long,
    )
    .unwrap();
    stopped(&mut app);
    untouched(&brca1, brca1_rel, theirs);
    let said = tabs(&mut sent);
    assert!(said.contains(&format!("{brca1_rel} (unsaved)")), "{said}");
    assert!(!said.contains(&format!("{tp53_rel} (unsaved)")), "{said}");
    assert!(app.screen().matches("id:document >> text:/RAD51/").unwrap());

    // BRCA1's edit closed unsaved, TP53 edited again: the quit asks about
    // TP53 alone, and after Save Original it goes on, saves the notes as
    // before, and Sandhill quits.
    check(
        &checks,
        &mut sent,
        &format!("close-tab {brca1_rel}"),
        &format!("did: close-tab {brca1_rel}"),
    );
    app.wait_for_within("id:close-card", long).unwrap();
    app.press("id:save-discard").unwrap();
    app.wait_for_gone(&format!("id:file-tab-{brca1_rel}"), long)
        .unwrap();
    check(
        &checks,
        &mut sent,
        &format!("show-tab {tp53_rel}"),
        &format!("did: show-tab {tp53_rel}"),
    );
    app.wait_for_within("id:document >> text:/MDM2/", long)
        .unwrap();
    app.type_text("id:document", "CDKN1A\n").unwrap();
    quit_and_keep(&mut app);
    app.wait_for_within(&asks_about(&tp53), long).unwrap();
    app.press("id:linked-save").unwrap();
    let start = Instant::now();
    while !app.quit() {
        assert!(
            start.elapsed() < long,
            "the quit stalled after Save Original"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let saved = fs::read_to_string(&tp53).unwrap();
    assert!(
        saved.contains("MDM2") && saved.contains("CDKN1A"),
        "{saved:?}"
    );
    untouched(&tp53, tp53_rel, &saved);
    untouched(&brca1, brca1_rel, theirs);
    let notes_saved = fs::read_to_string(&notes).unwrap();
    assert!(
        notes_saved.contains("ATM") && notes_saved.contains("TP53 targets"),
        "{notes_saved:?}"
    );

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
