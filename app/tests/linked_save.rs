//! Saving an edit to a linked data file (Juanjose, 2026-12-05,
//! `docs/decisions/devices.md`, the analysis links entry) on nsh's
//! headless driver, with a test-owned sandhilld and a home of the test's
//! own. An analysis's `data/TP53.tsv` links to `lab/TP53.tsv` outside it.
//!
//! A save Sandhill makes by itself (the check aid's `autosave`, the path
//! an agent's edit takes) asks nothing and leaves the edit unsaved. ⌘S
//! shows "Save changes to the original?" with the original's full path,
//! and an agent's edit is refused until it is answered (the check aid's
//! `agent-edit`, the guard its tools meet). Cancel and Escape keep the
//! edit unsaved, and so does Cancel after the
//! close card's Save and Close, which the card replaces. Save Original
//! writes to the original and keeps the link, from ⌘S and from Save and
//! Close. An original changed on disk while the card shows is the save
//! conflict, and the edit stays.
//!
//! Skips (with a message) when sandhilld isn't built. A file of its own,
//! so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, SystemTime};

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
fn a_linked_data_file_asks_before_its_original_is_saved() {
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
    let original = lab.join("TP53.tsv");
    let first = "gene\tlog2fc\nTP53\t1.2\nBRCA1\t-0.4\n";
    fs::write(&original, first).unwrap();
    let link = project.join("data/TP53.tsv");
    symlink(&original, &link).unwrap();
    let rel = "data/TP53.tsv";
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

    // The linked table, opened as text and edited.
    let open_as_text = |app: &mut Headless, sent: &mut String| {
        check(
            &checks,
            sent,
            &format!("open {rel}"),
            &format!("did: open {rel}"),
        );
        app.wait_for_within("id:csv-question", long).unwrap();
        app.press("id:csv-open").unwrap();
        app.wait_for_gone("id:csv-question", long).unwrap();
        app.wait_for_within("id:document", long).unwrap();
        app.wait_for_within("id:document >> text:/TP53/", long)
            .unwrap();
    };
    open_as_text(&mut app, &mut sent);
    app.type_text("id:document", "MDM2\n").unwrap();
    let tabs = |sent: &mut String| check(&checks, sent, "file-tabs", "file-tabs:");
    let unsaved = format!("*{rel} (unsaved)");
    let said = tabs(&mut sent);
    assert!(said.contains(&unsaved), "{said}");

    // The original and the link as they were.
    let untouched = |text: &str| {
        assert_eq!(fs::read_to_string(&original).unwrap(), text);
        assert_eq!(fs::read_link(&link).unwrap(), original);
    };
    let original_text = original.display().to_string();
    let path_shown = format!(
        "id:linked-card >> text:{}",
        support::literal(&original_text)
    );

    // A save Sandhill makes by itself never asks: nothing is written and
    // the edit stays unsaved.
    let said = check(&checks, &mut sent, "autosave", "autosave:");
    assert!(said.ends_with("autosave: written=false"), "{said}");
    assert!(!app.screen().matches("id:linked-card").unwrap());
    let said = tabs(&mut sent);
    assert!(
        said.contains(&unsaved) && said.ends_with("linked=None"),
        "{said}"
    );
    untouched(first);

    // ⌘S asks, with the original's full path and the two buttons.
    app.press_key("mod+s").unwrap();
    app.wait_for_within("id:linked-card", long).unwrap();
    {
        let s = app.screen();
        assert!(
            s.matches("id:linked-card >> text:Save changes to the original?")
                .unwrap()
        );
        assert!(s.matches(&path_shown).unwrap(), "{:?}", s.texts());
        assert!(
            s.matches(
                "id:linked-card >> text:Other analyses that link this file will see the change."
            )
            .unwrap()
        );
        let bounds = |selector: &str| s.layout(selector).unwrap().unwrap().bounds;
        let (card, path, cancel, save) = (
            bounds("id:linked-card"),
            bounds(&path_shown),
            bounds("id:linked-cancel >> text:Cancel"),
            bounds("id:linked-save >> text:Save Original"),
        );
        // The whole path is on the card, wrapped if it must be.
        assert!(
            path.origin.x.0 >= card.origin.x.0
                && path.origin.x.0 + path.size.width.0 <= card.origin.x.0 + card.size.width.0,
            "{path:?} {card:?}"
        );
        assert!(
            cancel.origin.x.0 < save.origin.x.0,
            "Cancel, then Save Original"
        );
        // The floating surface (white in light, as the headless driver
        // draws), and no close card beside it.
        let style = s.view_style("id:linked-card").unwrap().unwrap();
        assert_eq!(style.background_color, Some(0xFFFFFFFF));
        assert!(!s.matches("id:close-card").unwrap());
    }
    let said = tabs(&mut sent);
    assert!(
        said.ends_with(&format!("linked=Some({original_text:?})")),
        "{said}"
    );
    untouched(first);
    // An agent's edit waits for the answer: Save Original writes the
    // document as it is, and would undo a change made meanwhile.
    let said = check(&checks, &mut sent, "agent-edit EGFR", "agent-edit:");
    assert!(
        said.ends_with(
            "agent-edit: refused: Wait for the person to answer whether to save the linked file"
        ),
        "{said}"
    );
    assert!(!app.screen().matches("id:document >> text:/EGFR/").unwrap());

    // Cancel, then Escape: the card closes and the edit stays unsaved.
    app.press("id:linked-cancel").unwrap();
    app.wait_for_gone("id:linked-card", long).unwrap();
    let said = tabs(&mut sent);
    assert!(
        said.contains(&unsaved) && said.ends_with("linked=None"),
        "{said}"
    );
    untouched(first);
    // Answered, the card no longer holds an agent's edit back (a table
    // opened as text has no cells for one, which it says instead).
    let said = check(&checks, &mut sent, "agent-edit EGFR", "agent-edit:");
    assert!(
        said.contains("agent-edit: refused:") && !said.contains("linked file"),
        "{said}"
    );
    app.press_key("mod+s").unwrap();
    app.wait_for_within("id:linked-card", long).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:linked-card", long).unwrap();
    let said = tabs(&mut sent);
    assert!(
        said.contains(&unsaved) && said.ends_with("linked=None"),
        "{said}"
    );
    untouched(first);

    // Closing with unsaved changes: Save and Close asks the same, in the
    // close card's place; Cancel keeps the tab open and unsaved.
    let close = format!("id:close-{rel}");
    app.press(&close).unwrap();
    app.wait_for_within("id:close-card", long).unwrap();
    app.press("id:save-save").unwrap();
    app.wait_for_within("id:linked-card", long).unwrap();
    assert!(!app.screen().matches("id:close-card").unwrap());
    app.press("id:linked-cancel").unwrap();
    app.wait_for_gone("id:linked-card", long).unwrap();
    assert!(!app.screen().matches("id:close-card").unwrap());
    let said = tabs(&mut sent);
    assert!(
        said.contains(&unsaved) && said.contains("asking=None"),
        "{said}"
    );
    untouched(first);

    // Save Original writes to the original and keeps the link; the tab is
    // saved. What was typed while the card showed (the editor keeps the
    // keyboard) is written too, not lost.
    app.press_key("mod+s").unwrap();
    app.wait_for_within("id:linked-card", long).unwrap();
    app.type_text("id:document", "CDKN1A\n").unwrap();
    app.press("id:linked-save").unwrap();
    app.wait_for_gone("id:linked-card", long).unwrap();
    app.wait_until("the original saved", long, |_| {
        fs::read_to_string(&original).is_ok_and(|t| t.contains("MDM2"))
    })
    .unwrap();
    let saved = fs::read_to_string(&original).unwrap();
    assert!(
        saved.contains("TP53\t1.2") && saved.contains("MDM2") && saved.contains("CDKN1A"),
        "{saved:?}"
    );
    assert!(
        app.screen()
            .matches("id:document >> text:/CDKN1A/")
            .unwrap()
    );
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    untouched(&saved);
    let said = tabs(&mut sent);
    assert!(said.contains(&format!("*{rel} ·")), "{said}");

    // Save and Close, then Save Original: written, the tab closes.
    app.type_text("id:document", "EGFR\n").unwrap();
    app.press(&close).unwrap();
    app.wait_for_within("id:close-card", long).unwrap();
    app.press("id:save-save").unwrap();
    app.wait_for_within("id:linked-card", long).unwrap();
    app.press("id:linked-save").unwrap();
    app.wait_for_gone(&format!("id:file-tab-{rel}"), long)
        .unwrap();
    assert!(!app.screen().matches("id:linked-card").unwrap());
    let saved = fs::read_to_string(&original).unwrap();
    assert!(
        saved.contains("EGFR") && saved.contains("MDM2"),
        "{saved:?}"
    );
    untouched(&saved);

    // An original changed on disk while the card shows: Save Original is
    // the save conflict, nothing is written and the edit stays.
    open_as_text(&mut app, &mut sent);
    app.type_text("id:document", "KRAS\n").unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for_within("id:linked-card", long).unwrap();
    let theirs = "gene\tlog2fc\nTP53\t2.1\n";
    fs::write(&original, theirs).unwrap();
    fs::File::options()
        .write(true)
        .open(&original)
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
    app.wait_for_gone("id:linked-card", long).unwrap();
    untouched(theirs);
    let said = tabs(&mut sent);
    assert!(
        said.contains(&unsaved) && said.ends_with("linked=None"),
        "{said}"
    );
    assert!(app.screen().matches("id:document >> text:/KRAS/").unwrap());

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
