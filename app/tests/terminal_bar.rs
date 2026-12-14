//! The Terminal's one bar (Juanjose, 2026-12-14, Q1354–Q1358,
//! `docs/design/terminal-redesign-plan.md`), with a home, a daemon and a
//! shell of the test's own:
//!
//! - the only terminal's shell ends: its screen stays, with "Shell exited
//!   (0)" and New Terminal, which puts a new shell in its place (Q1358);
//! - one terminal: no tab and no row of its own; "+" is in the Console,
//!   Terminal, Jobs bar, and the terminal starts right under the bar's
//!   padding (Q1354, Q1357: the lines are drawn from its top edge,
//!   `sandhill-terminal`'s own tests);
//! - three terminals: their tabs are in that bar, the picked one with its
//!   ×, and the terminal starts where it did (Q1355);
//! - a narrow window: the tabs fold into one capsule, whose list has every
//!   terminal with its × and New Terminal (Q1356), and come back when
//!   there is room;
//! - the Console and Jobs keep their bar as it was.
//!
//! The shell is a plain `/bin/sh` that reads nobody's startup files. Skips
//! (with a message) without sandhilld.

#![cfg(target_os = "macos")]

use std::{os::unix::fs::PermissionsExt, process::Stdio, time::Duration};

use nsh_core::geometry::{px, size};
use nsh_testing::Headless;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// Top and bottom, in points.
fn rows(s: &nsh_testing::Screen, selector: &str) -> (f32, f32) {
    let b = s
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
        .bounds;
    (b.origin.y.0, b.origin.y.0 + b.size.height.0)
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

/// The terminal starts right under the bar: the bar's bottom, then the
/// terminal's padding (`look::GAP_6`), and nothing between them.
fn starts_under_the_bar(s: &nsh_testing::Screen) {
    let head = rows(s, "id:console-head");
    let grid = rows(s, "id:terminal-grid");
    assert!(
        (grid.0 - (head.1 + sandhill::look::GAP_6)).abs() < 0.01,
        "the terminal starts at {} under a bar that ends at {}",
        grid.0,
        head.1
    );
}

#[test]
fn the_terminal_has_one_bar() {
    let Some(exe) = support::sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let temp = common::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    let project = root.join("project");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    for folder in [&home, &project] {
        std::fs::create_dir_all(folder).unwrap();
    }
    // The test's shell: it ends at once while `end-now` is beside it, and
    // is a plain sh otherwise, with no startup file of anyone's.
    let shell = root.join("test-shell");
    let end_now = root.join("end-now");
    std::fs::write(
        &shell,
        "#!/bin/sh\n\
         if [ -f \"$(dirname \"$0\")/end-now\" ]; then echo bye; exit 0; fi\n\
         exec /usr/bin/env -u ENV -u BASH_ENV PS1='$ ' /bin/sh\n",
    )
    .unwrap();
    std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(&end_now, "").unwrap();
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("SHELL", &shell)
            .envs(common::daemon_env(temp.path(), false))
            .stdin(Stdio::null())
            .stderr(log),
        &socket,
    );
    // This is the only test in its process.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&temp, &exe, &state, false);
        std::env::set_var("SANDHILL_GLASS", "0");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let mut app = Headless::start(support::app_config(1650.0, 962.0)).unwrap();
    let wait = Duration::from_secs(60);
    support::open_project(&mut app, &project, wait);
    support::trust_project(&mut app, wait);
    app.press("id:tab-terminal").unwrap();

    // The only terminal's shell ends: its screen stays, with what happened
    // and New Terminal under it. It has no tab, so no × either.
    app.wait_for_within("id:terminal-ended >> text:Shell exited (0)", wait)
        .unwrap();
    let s = app.screen();
    assert!(s.matches("id:terminal-grid").unwrap());
    assert!(
        s.matches("id:terminal-ended >> id:terminal-again >> text:New Terminal")
            .unwrap()
    );
    assert_eq!(s.count("id:terminal-close").unwrap(), 0);
    assert_eq!(s.count("id:terminal-tabs").unwrap(), 0);
    let ended = rows(s, "id:terminal-ended");
    let screen = rows(s, "id:terminal-grid");
    assert!(
        screen.1 <= ended.0 + 0.5,
        "the line is under the screen: {screen:?} {ended:?}"
    );
    starts_under_the_bar(s);

    // New Terminal puts a new shell in the ended one's place: still one
    // terminal, so still no tab.
    std::fs::remove_file(&end_now).unwrap();
    app.press("id:terminal-again").unwrap();
    app.wait_for_gone("id:terminal-ended", wait).unwrap();
    app.wait_for_within("id:terminal-grid", wait).unwrap();

    // One terminal: "+" is in the Console, Terminal, Jobs bar, before the
    // fold button; no tab, no capsule, and no row between the bar and the
    // terminal.
    let s = app.screen();
    assert!(s.matches("id:console-head >> id:terminal-new").unwrap());
    assert_eq!(s.count("id:terminal-tabs").unwrap(), 0);
    assert_eq!(s.count("id:terminal-1").unwrap(), 0);
    assert_eq!(s.count("id:terminal-list").unwrap(), 0);
    assert_eq!(s.count("id:terminal-close").unwrap(), 0);
    let (plus, fold, head) = (
        edges(s, "id:terminal-new"),
        edges(s, "id:console-fold"),
        edges(s, "id:console-head"),
    );
    assert!(
        plus.1 <= fold.0 + 0.5 && fold.1 <= head.1,
        "{plus:?} {fold:?}"
    );
    assert!(
        head.1 - plus.1 < 40.0,
        "+ is at the bar's right end: {plus:?} {head:?}"
    );
    starts_under_the_bar(s);
    let one = rows(s, "id:terminal-grid");

    // Three terminals: their tabs are in the same bar, after the Console,
    // Terminal and Jobs tabs, the picked one with its ×; the terminal
    // starts where it did.
    app.press("id:terminal-new").unwrap();
    app.wait_for_within("id:console-head >> id:terminal-2", wait)
        .unwrap();
    app.press("id:terminal-new").unwrap();
    app.wait_for_within("id:console-head >> id:terminal-3", wait)
        .unwrap();
    let s = app.screen();
    for tab in ["terminal-1", "terminal-2", "terminal-3", "terminal-close"] {
        assert!(
            s.matches(&format!("id:console-head >> id:terminal-tabs >> id:{tab}"))
                .unwrap(),
            "{tab}"
        );
    }
    assert!(
        s.matches("id:terminal-1 >> text:/^Terminal$/").unwrap()
            && s.matches("id:terminal-3 >> text:Terminal 3").unwrap(),
        "{:?}",
        s.texts()
    );
    assert_eq!(s.count("id:terminal-list").unwrap(), 0);
    let (bar, tabs, pane_tabs, plus) = (
        rows(s, "id:console-head"),
        rows(s, "id:terminal-tabs"),
        edges(s, "id:console-tabs"),
        edges(s, "id:terminal-new"),
    );
    assert!(bar.0 <= tabs.0 && tabs.1 <= bar.1, "{bar:?} {tabs:?}");
    let across = edges(s, "id:terminal-tabs");
    assert!(
        pane_tabs.1 <= across.0 && across.1 <= plus.0 + 0.5,
        "the tabs stand between the pane's tabs and +: {pane_tabs:?} {across:?} {plus:?}"
    );
    assert_eq!(rows(s, "id:terminal-grid"), one);
    starts_under_the_bar(s);
    // A tab picks its terminal: the × moves to it.
    app.press("id:terminal-1").unwrap();
    app.wait_until("the first terminal picked", wait, |s| {
        let (tab, x) = (edges(s, "id:terminal-1"), edges(s, "id:terminal-close"));
        (x.0 - tab.1).abs() < 1.0
    })
    .unwrap();

    // A narrow window: the tabs don't fit and fold into one capsule that
    // names the picked terminal; "+" and the fold button stay whole.
    app.set_viewport(size(px(800.0), px(962.0))).unwrap();
    app.wait_for_within("id:console-head >> id:terminal-list", wait)
        .unwrap();
    let s = app.screen();
    assert_eq!(s.count("id:terminal-tabs").unwrap(), 0);
    assert_eq!(s.count("id:terminal-1").unwrap(), 0);
    assert_eq!(s.count("id:terminal-close").unwrap(), 0);
    assert_eq!(s.count("id:terminal-menu").unwrap(), 0);
    assert!(
        s.matches("id:terminal-list >> text:/^Terminal$/").unwrap(),
        "{:?}",
        s.texts()
    );
    let (pane_tabs, capsule, plus, fold, head) = (
        edges(s, "id:console-tabs"),
        edges(s, "id:terminal-list"),
        edges(s, "id:terminal-new"),
        edges(s, "id:console-fold"),
        edges(s, "id:console-head"),
    );
    assert!(
        pane_tabs.1 <= capsule.0
            && capsule.1 <= plus.0 + 0.5
            && plus.1 <= fold.0 + 0.5
            && fold.1 <= head.1,
        "{pane_tabs:?} {capsule:?} {plus:?} {fold:?} {head:?}"
    );
    assert!(s.matches("id:console-tabs >> id:tab-jobs").unwrap());
    starts_under_the_bar(s);

    // Its list: every terminal, each with its ×, then New Terminal. A row
    // picks its terminal and closes the list.
    app.press("id:terminal-list").unwrap();
    app.wait_for_within("id:terminal-menu", wait).unwrap();
    let s = app.screen();
    for row in [
        "terminal-menu-1",
        "terminal-menu-2",
        "terminal-menu-3",
        "terminal-menu-close-1",
        "terminal-menu-close-2",
        "terminal-menu-close-3",
        "terminal-menu-new",
    ] {
        assert!(
            s.matches(&format!("id:terminal-menu >> id:{row}")).unwrap(),
            "{row}"
        );
    }
    let menu = s.layout("id:terminal-menu").unwrap().unwrap();
    assert!(!menu.clipped, "the list is cut");
    assert!(
        s.matches("id:terminal-menu-new >> text:New Terminal")
            .unwrap()
    );
    app.press("id:terminal-menu-2").unwrap();
    app.wait_for_gone("id:terminal-menu", wait).unwrap();
    app.wait_for_within("id:terminal-list >> text:Terminal 2", wait)
        .unwrap();
    // Escape closes it; a row's × closes that terminal.
    app.press("id:terminal-list").unwrap();
    app.wait_for_within("id:terminal-menu", wait).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:terminal-menu", wait).unwrap();
    app.press("id:terminal-list").unwrap();
    app.wait_for_within("id:terminal-menu", wait).unwrap();
    app.press("id:terminal-menu-close-3").unwrap();
    app.wait_for_gone("id:terminal-menu-3", wait).unwrap();
    assert!(app.screen().matches("id:terminal-menu-2").unwrap());
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:terminal-menu", wait).unwrap();

    // Room again: the tabs come back in the bar.
    app.set_viewport(size(px(1650.0), px(962.0))).unwrap();
    app.wait_for_within("id:console-head >> id:terminal-tabs >> id:terminal-2", wait)
        .unwrap();
    let s = app.screen();
    assert_eq!(s.count("id:terminal-list").unwrap(), 0);
    assert_eq!(s.count("id:terminal-3").unwrap(), 0);
    starts_under_the_bar(s);

    // Down to one terminal: its tab goes with the other's.
    app.press("id:terminal-close").unwrap();
    app.wait_for_gone("id:terminal-tabs", wait).unwrap();
    let s = app.screen();
    assert!(s.matches("id:terminal-grid").unwrap());
    assert!(s.matches("id:console-head >> id:terminal-new").unwrap());
    assert_eq!(s.count("id:terminal-close").unwrap(), 0);

    // The Console and Jobs keep their bar: no "+" of the Terminal's there.
    app.press("id:tab-console").unwrap();
    app.wait_for_gone("id:terminal-new", wait).unwrap();
    assert!(
        app.screen()
            .matches("id:console-head >> id:console-kernel")
            .unwrap()
    );
    app.press("id:tab-jobs").unwrap();
    app.wait_for_within("id:job-new", wait).unwrap();
    assert_eq!(app.screen().count("id:terminal-new").unwrap(), 0);
    assert_eq!(app.screen().count("id:console-kernel").unwrap(), 0);
    app.press("id:tab-terminal").unwrap();
    app.wait_for_within("id:console-head >> id:terminal-new", wait)
        .unwrap();
    app.wait_for_within("id:terminal-grid", wait).unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
