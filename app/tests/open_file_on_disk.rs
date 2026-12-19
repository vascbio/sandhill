//! An open script or text file follows changes made to it on disk
//! (Juanjose, 2026-12-19; `app/src/on_disk.rs`), on nsh's headless driver
//! with a test-owned sandhilld and a home of the test's own.
//!
//! - A script with no unsaved edits takes up a change by itself: the caret
//!   stays on its line, the scroll stays, and ⌘Z takes the change back.
//! - With unsaved edits it is not overwritten: the line over the editor
//!   offers Reload and Keep Mine; Keep Mine hides it until the next change,
//!   and Reload's change is taken back by ⌘Z, the edits returning.
//! - Saving over a change asks in the same line: Cancel, then Save Over,
//!   which writes the edits; Sandhill's own save says nothing.
//! - A tab shown again takes up a change made while another showed, in
//!   its editor, so the next save keeps the change.
//! - A text file deleted on disk says so; Keep leaves it unsaved, and a
//!   save writes it again.
//! - A CSV saved with Windows line ends takes up changes by itself and is
//!   not left unsaved.
//!
//! Skips (with a message) when sandhilld isn't built. A file of its own,
//! so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::fs;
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

/// The shown script's editor as the check aid reports it.
struct Doc {
    line: u32,
    column: u32,
    scroll: f32,
    undo: bool,
    dirty: bool,
    text: String,
}

fn field<'a>(said: &'a str, name: &str) -> &'a str {
    let start = said.find(&format!(" {name}=")).unwrap() + name.len() + 2;
    let rest = &said[start..];
    rest.split(' ').next().unwrap()
}

fn document(checks: &Path, sent: &mut String) -> Doc {
    let said = check(checks, sent, "document", "document:");
    let (line, column) = field(&said, "caret").split_once(':').unwrap();
    let quoted = &said[said.find(" text=").unwrap() + 6..];
    Doc {
        line: line.parse().unwrap(),
        column: column.parse().unwrap(),
        scroll: field(&said, "scroll").parse().unwrap(),
        undo: field(&said, "undo") == "true",
        dirty: field(&said, "dirty") == "true",
        text: serde_json::from_str(quoted).unwrap(),
    }
}

/// Asks the check aid until the editor holds `wanted`, for at most 10
/// seconds (the check runs once a second).
fn document_until(
    checks: &Path,
    sent: &mut String,
    what: &str,
    wanted: impl Fn(&Doc) -> bool,
) -> Doc {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let doc = document(checks, sent);
        if wanted(&doc) {
            return doc;
        }
        assert!(
            Instant::now() < end,
            "{what}: the editor holds {:?}",
            doc.text
        );
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Writes `text` to `path` modified later than any write before, so a
/// write in the same millisecond as the last still reads as a change.
fn write_later(path: &Path, text: &str, at: &mut SystemTime) {
    fs::write(path, text).unwrap();
    *at += Duration::from_secs(5);
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(*at)
        .unwrap();
}

/// Whether the file's tab is marked unsaved.
fn unsaved(checks: &Path, sent: &mut String, rel: &str) -> bool {
    check(checks, sent, "file-tabs", "file-tabs:").contains(&format!("{rel} (unsaved)"))
}

const GENES: [&str; 10] = [
    "TP53", "EGFR", "MYC", "KRAS", "BRCA1", "CDKN1A", "MDM2", "GAPDH", "ACTB", "DUSP1",
];

#[test]
fn an_open_script_follows_its_file_on_disk() {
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
    let project = root.join("airway");
    for folder in [&home, &checks, &project] {
        fs::create_dir_all(folder).unwrap();
    }
    // GSE52778's genes, one row each, long enough to scroll.
    let rows: String = (1..=80)
        .map(|i| format!("counts[\"{}\", ] # row {i}\n", GENES[i % GENES.len()]))
        .collect();
    let script = project.join("de.R");
    fs::write(&script, &rows).unwrap();
    let table = project.join("table.csv");
    fs::write(&table, "gene,log2fc\r\nTP53,1.2\r\nEGFR,-0.4\r\n").unwrap();
    let notes = project.join("notes.txt");
    let note = "GSE52778 airway: dexamethasone against untreated\n";
    fs::write(&notes, note).unwrap();
    let mut at = SystemTime::now();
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
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    sandhill::init().unwrap();

    let mut app = Headless::start(support::app_config(1650.0, 962.0)).unwrap();
    let long = Duration::from_secs(60);
    let soon = Duration::from_secs(10);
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

    // The script, scrolled, the caret on row 30.
    check(&checks, &mut sent, "open de.R", "did: open de.R");
    app.wait_for_within("id:document >> text:/# row 1$/", long)
        .unwrap();
    app.scroll("id:document", nsh_core::geometry::px(300.0))
        .unwrap();
    app.wait_for_within("id:document >> text:/# row 30$/", long)
        .unwrap();
    app.press("id:document >> text:/# row 30$/").unwrap();
    let before = document(&checks, &mut sent);
    assert_eq!(before.line, 29, "the caret is on row 30");
    assert!(before.scroll > 0.0, "the script scrolled");
    assert!(!before.dirty && !before.undo);

    // 1. No unsaved edits: a line written above the view is taken up by
    // itself; the caret stays on row 30 and the scroll stays.
    let first = "suppressPackageStartupMessages(library(DESeq2))\n";
    write_later(&script, &format!("{first}{rows}"), &mut at);
    let after = document_until(&checks, &mut sent, "a change on disk", |d| {
        d.text.starts_with(first)
    });
    assert_eq!(
        (after.line, after.column),
        (before.line + 1, before.column),
        "the caret moved with its line"
    );
    assert!(
        (after.scroll - before.scroll).abs() < 1.0,
        "the scroll moved from {} to {}",
        before.scroll,
        after.scroll
    );
    assert!(!after.dirty && after.undo);
    assert!(!unsaved(&checks, &mut sent, "de.R"));
    assert!(!app.screen().matches("id:on-disk").unwrap());
    // ⌘Z takes the change back, as an edit: the script is then unsaved.
    app.press_key("mod+z").unwrap();
    let undone = document_until(&checks, &mut sent, "⌘Z", |d| !d.text.starts_with(first));
    assert_eq!(undone.text, rows);
    assert!(undone.dirty);
    app.press_key("shift+mod+z").unwrap();
    let redone = document_until(&checks, &mut sent, "⇧⌘Z", |d| d.text.starts_with(first));
    assert!(!redone.dirty);

    // 2. Unsaved edits are not overwritten: the line says so.
    app.type_text("id:document", "MDM2 <- 1").unwrap();
    assert!(document(&checks, &mut sent).dirty);
    let second = format!(
        "{first}{}",
        rows.replace("# row 50\n", "# row 50, checked\n")
    );
    write_later(&script, &second, &mut at);
    app.wait_for_within("id:on-disk", soon).unwrap();
    app.wait_for_within("text:de.R changed on disk.", soon)
        .unwrap();
    let kept = document(&checks, &mut sent);
    assert!(kept.text.contains("MDM2 <- 1") && !kept.text.contains("checked"));
    assert!(kept.dirty);
    // Keep Mine: the line goes, the edits stay; a later change says so again.
    app.press("id:on-disk-keep").unwrap();
    app.wait_for_gone("id:on-disk", soon).unwrap();
    assert!(unsaved(&checks, &mut sent, "de.R"));
    let third = second.replace("# row 60\n", "# row 60, checked\n");
    write_later(&script, &third, &mut at);
    app.wait_for_within("id:on-disk-reload", soon).unwrap();
    // Reload: the file as it is now; ⌘Z brings the edits back.
    app.press("id:on-disk-reload").unwrap();
    app.wait_for_gone("id:on-disk", soon).unwrap();
    let reloaded = document_until(&checks, &mut sent, "Reload", |d| d.text == third);
    assert!(!reloaded.dirty);
    assert!(!unsaved(&checks, &mut sent, "de.R"));
    app.press_key("mod+z").unwrap();
    let back = document_until(&checks, &mut sent, "⌘Z after Reload", |d| {
        d.text.contains("MDM2 <- 1")
    });
    assert!(back.dirty);

    // 3. Saving over a change asks in the same line.
    let fourth = third.replace("# row 70\n", "# row 70, checked\n");
    write_later(&script, &fourth, &mut at);
    check(&checks, &mut sent, "save", "did: save");
    app.wait_for_within("text:/^Save over de.R\\?/", soon)
        .unwrap();
    app.wait_for_within("id:on-disk-save-over", soon).unwrap();
    app.press("id:on-disk-cancel").unwrap();
    app.wait_for_gone("id:on-disk-save-over", soon).unwrap();
    assert_eq!(fs::read_to_string(&script).unwrap(), fourth);
    // The change is still there: the line says so again.
    app.wait_for_within("id:on-disk-reload", soon).unwrap();
    check(&checks, &mut sent, "save", "did: save");
    app.wait_for_within("id:on-disk-save-over", soon).unwrap();
    app.press("id:on-disk-save-over").unwrap();
    app.wait_for_gone("id:on-disk", soon).unwrap();
    let mine = document(&checks, &mut sent).text;
    let end = Instant::now() + soon;
    while fs::read_to_string(&script).unwrap() != mine {
        assert!(Instant::now() < end, "Save Over never wrote the edits");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(!unsaved(&checks, &mut sent, "de.R"));
    // Sandhill's own save is not a change on disk.
    let quiet = Instant::now() + Duration::from_millis(2500);
    while Instant::now() < quiet {
        app.wait(Duration::from_millis(250)).unwrap();
        assert!(!app.screen().matches("id:on-disk").unwrap());
    }

    // 4. A change made while another tab shows is taken up when de.R shows
    // again, in its editor: the next save keeps it.
    check(&checks, &mut sent, "open notes.txt", "did: open notes.txt");
    app.wait_for_within("id:document >> text:/dexamethasone/", long)
        .unwrap();
    let behind = format!("{mine}# checked while notes.txt showed\n");
    write_later(&script, &behind, &mut at);
    check(&checks, &mut sent, "open de.R", "did: open de.R");
    let shown = document_until(&checks, &mut sent, "de.R shown again", |d| d.text == behind);
    assert!(!shown.dirty);
    assert!(!unsaved(&checks, &mut sent, "de.R"));
    app.type_text("id:document", "MDM2 <- 2").unwrap();
    check(&checks, &mut sent, "save", "did: save");
    let end = Instant::now() + soon;
    loop {
        let on_disk = fs::read_to_string(&script).unwrap();
        if on_disk.contains("# checked while notes.txt showed") && on_disk.contains("MDM2 <- 2") {
            break;
        }
        assert!(Instant::now() < end, "the save lost the change: {on_disk}");
        std::thread::sleep(Duration::from_millis(100));
    }

    // 5. A text file deleted on disk says so; Keep leaves it unsaved, and a
    // save writes it again.
    check(&checks, &mut sent, "open notes.txt", "did: open notes.txt");
    app.wait_for_within("id:document >> text:/dexamethasone/", long)
        .unwrap();
    fs::remove_file(&notes).unwrap();
    app.wait_for_within("text:notes.txt was deleted on disk.", soon)
        .unwrap();
    app.press("id:on-disk-keep").unwrap();
    app.wait_for_gone("id:on-disk", soon).unwrap();
    assert!(unsaved(&checks, &mut sent, "notes.txt"));
    check(&checks, &mut sent, "save", "did: save");
    let end = Instant::now() + soon;
    while fs::read_to_string(&notes).ok().as_deref() != Some(note) {
        assert!(Instant::now() < end, "the save never wrote notes.txt again");
        std::thread::sleep(Duration::from_millis(100));
    }

    // 6. A CSV with Windows line ends takes up changes by itself, and is not
    // left unsaved by the line ends the editor holds as \n.
    check(&checks, &mut sent, "open table.csv", "did: open table.csv");
    app.wait_for_within("id:csv-question", long).unwrap();
    app.press("id:csv-open").unwrap();
    app.wait_for_gone("id:csv-question", long).unwrap();
    app.wait_for_within("id:document >> text:/TP53/", long)
        .unwrap();
    for (gene, rows) in [
        ("MYC", "gene,log2fc\r\nTP53,1.2\r\nEGFR,-0.4\r\nMYC,2.1\r\n"),
        (
            "KRAS",
            "gene,log2fc\r\nTP53,1.2\r\nEGFR,-0.4\r\nMYC,2.1\r\nKRAS,0.3\r\n",
        ),
    ] {
        write_later(&table, rows, &mut at);
        let taken = document_until(&checks, &mut sent, gene, |d| d.text.contains(gene));
        assert_eq!(taken.text, rows.replace("\r\n", "\n"));
        assert!(!taken.dirty, "{gene}: unsaved after taking it up");
        assert!(!unsaved(&checks, &mut sent, "table.csv"));
        assert!(!app.screen().matches("id:on-disk").unwrap());
    }

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
