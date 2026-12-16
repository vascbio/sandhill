//! The title bar's tabs stay inside the middle column (Juanjose,
//! 2026-12-16: "中间栏的标题栏如果打开胶囊过多不能超过中间栏和右边栏的分界线，
//! 所有胶囊保持在中间栏内"), on nsh's headless driver with a home and a
//! daemon of the test's own:
//!
//! - in a 1650-point window, three files: their tabs at their own width,
//!   which is the width the app works out for them, all of it before the
//!   line between the middle and right columns, 6 points short of it at
//!   most;
//! - twelve files: the tabs fold into one tab naming the file in front,
//!   the `+` after it, still short of the line; its list has every file,
//!   a row brings its file in front and its × closes it;
//! - a narrow window and the narrowest one: still folded, still inside;
//! - the right column hidden: the buttons are the end of the room;
//! - three files again in a wide window: the tabs come back.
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
/// starting `answer`, `n` being how often the command was sent.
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

/// Left and right, in points.
fn edges(s: &nsh_testing::Screen, selector: &str) -> (f32, f32) {
    let b = s
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
        .bounds;
    (b.origin.x.0, b.origin.x.0 + b.size.width.0)
}

/// The points the app works out the tabs need, from the check aid's
/// `title-tabs` line ("title tabs: tabs · need 454.5 · room 690.0").
fn need(line: &str) -> f32 {
    line.split(" · need ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no need in {line:?}"))
}

/// Everything in the title bar's room for the projects ends `GAP_6` short
/// of `end` (the line between the middle and right columns, or the
/// buttons' start): the + last of all, the tabs or the folded tab before
/// it.
fn inside(s: &nsh_testing::Screen, end: f32, what: &str) {
    let plus = edges(s, "id:new-project");
    assert!(
        plus.1 <= end - sandhill::look::GAP_6 + 0.5,
        "{what}: the + ends at {} where the room ends at {end}",
        plus.1
    );
    for tabs in ["id:file-tabs", "id:title-tabs-folded"] {
        if s.matches(tabs).unwrap() {
            let (_, right) = edges(s, tabs);
            assert!(
                right <= plus.0,
                "{what}: {tabs} ends at {right}, past the + at {}",
                plus.0
            );
        }
    }
}

/// The line between the middle and right columns: where the title bar's
/// backdrop over the right column starts.
fn line(s: &nsh_testing::Screen) -> f32 {
    edges(s, "id:title-right").0
}

const FILES: [&str; 12] = [
    "dexamethasone_deseq2.R",
    "volcano_plot.R",
    "heatmap_top50.R",
    "gene_sets_hallmark.R",
    "pbmc3k_quality.py",
    "pbmc3k_clusters.py",
    "methods.md",
    "report.qmd",
    "western_blot_notes.md",
    "tp53_targets.txt",
    "marker_genes_notes.md",
    "README.md",
];

#[test]
fn the_title_bars_tabs_stay_in_the_middle_column() {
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
    for name in FILES {
        std::fs::write(project.join(name), format!("# {name}\n")).unwrap();
    }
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
    // The main window opens at 1470 points whatever the config says.
    app.set_viewport(size(px(1650.0), px(962.0))).unwrap();
    let open = |app: &mut Headless, sent: &mut String, rel: &str| {
        check(
            &checks,
            sent,
            &format!("open {rel}"),
            &format!("did: open {rel}"),
        );
        app.wait_until("the file is open", wait, |s| {
            s.matches(&format!("id:file-tab-{rel}")).unwrap_or(false)
                || s.matches(&format!("id:title-tabs-folded >> text:{rel}"))
                    .unwrap_or(false)
        })
        .unwrap();
    };

    // Three files: their tabs at their own width, the width the app works
    // out for them, all before the line.
    for rel in &FILES[..3] {
        open(&mut app, &mut sent, rel);
    }
    let said = check(&checks, &mut sent, "title-tabs", "title tabs:");
    assert!(said.starts_with("title tabs: tabs"), "{said}");
    let s = app.screen();
    assert_eq!(s.count("id:title-tabs-folded").unwrap(), 0);
    let (left, right) = edges(s, "id:file-tabs");
    assert!(
        (right - left - need(&said)).abs() < 1.0,
        "the tabs take {} where the app works out {}",
        right - left,
        need(&said)
    );
    inside(s, line(s), "three files");

    // Twelve: they don't fit and fold into one tab naming the file in
    // front, still short of the line.
    for rel in &FILES[3..] {
        open(&mut app, &mut sent, rel);
    }
    app.wait_for_within("id:title-tabs-folded >> text:README.md", wait)
        .unwrap();
    let said = check(&checks, &mut sent, "title-tabs", "title tabs:");
    assert!(said.starts_with("title tabs: folded"), "{said}");
    let s = app.screen();
    assert_eq!(s.count("id:file-tabs").unwrap(), 0);
    assert_eq!(s.count("id:file-tab-README.md").unwrap(), 0);
    inside(s, line(s), "twelve files");

    // Its list: every file; a row brings its file in front and closes the
    // list; a × closes its file.
    app.press("id:title-tabs-folded").unwrap();
    app.wait_for_within("id:title-tabs-menu", wait).unwrap();
    let s = app.screen();
    assert!(
        !s.layout("id:title-tabs-menu").unwrap().unwrap().clipped,
        "the list is cut"
    );
    for rel in FILES {
        assert!(
            s.matches(&format!("id:title-tabs-row-file-{rel}")).unwrap(),
            "{rel} is not in the list"
        );
    }
    app.press("id:title-tabs-row-file-heatmap_top50.R").unwrap();
    app.wait_for_gone("id:title-tabs-menu", wait).unwrap();
    app.wait_for_within("id:title-tabs-folded >> text:heatmap_top50.R", wait)
        .unwrap();
    let said = check(&checks, &mut sent, "file-tabs", "file-tabs:");
    assert!(said.contains("| *heatmap_top50.R |"), "{said}");
    app.press("id:title-tabs-folded").unwrap();
    app.wait_for_within("id:title-tabs-menu", wait).unwrap();
    app.press("id:title-tabs-close-file-tp53_targets.txt")
        .unwrap();
    app.wait_for_gone("id:title-tabs-row-file-tp53_targets.txt", wait)
        .unwrap();
    let said = check(&checks, &mut sent, "file-tabs", "file-tabs:");
    assert!(!said.contains("tp53_targets.txt"), "{said}");
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:title-tabs-menu", wait).unwrap();

    // A narrow window and the narrowest: still folded, still inside.
    for (w, h) in [(1100.0, 800.0), (720.0, 600.0)] {
        app.set_viewport(size(px(w), px(h))).unwrap();
        app.wait_until("the window is resized", wait, |s| {
            s.layout("id:title-right")
                .ok()
                .flatten()
                .is_some_and(|n| n.bounds.origin.x.0 + n.bounds.size.width.0 <= w + 0.5)
        })
        .unwrap();
        let s = app.screen();
        assert!(s.matches("id:title-tabs-folded").unwrap());
        inside(s, line(s), &format!("a {w}-point window"));
    }

    // Without the right column the buttons end the room.
    app.set_viewport(size(px(1100.0), px(800.0))).unwrap();
    app.press("id:toggle-right").unwrap();
    app.wait_for_gone("id:title-right", wait).unwrap();
    let s = app.screen();
    inside(s, edges(s, "id:title-buttons").0, "no right column");
    app.press("id:toggle-right").unwrap();
    app.wait_for_within("id:title-right", wait).unwrap();

    // Three files again in a wide window: the tabs come back.
    app.set_viewport(size(px(1650.0), px(962.0))).unwrap();
    for rel in &FILES[3..] {
        if *rel != "tp53_targets.txt" {
            check(
                &checks,
                &mut sent,
                &format!("close-tab {rel}"),
                &format!("did: close-tab {rel}"),
            );
        }
    }
    app.wait_for_within("id:file-tabs", wait).unwrap();
    let s = app.screen();
    assert_eq!(s.count("id:title-tabs-folded").unwrap(), 0);
    for rel in &FILES[..3] {
        assert!(s.matches(&format!("id:file-tab-{rel}")).unwrap(), "{rel}");
    }
    inside(s, line(s), "three files again");

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
