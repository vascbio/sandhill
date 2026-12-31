//! The AI pane after KokonutUI (Juanjose, 2026-12-18, Q1466–Q1479, A to
//! every one; `docs/design/ai-pane-kokonut-plan.md`), in Light and then
//! in Dark: a turn's kinds of work as circles before "Worked for …", a
//! thread between its steps, the agent's to-do list as a card over them
//! with no "Updated the to-do list" lines (Q1475), a failed command's last
//! lines on a panel dark in both (Q1476, Q1479) whose Show all opens the
//! step's details, "46% of context" on the message box's tray opening the
//! context panel with Compact in ink, and an approval's one main choice in
//! ink beside its command in a field (Q1469, Q1470).
//!
//! Against a fresh home, an isolated daemon and the tests' Codex stand-in,
//! whose turn fits DESeq2 on GEO's GSE52778 and fails to shrink for want
//! of apeglm; it never contacts a provider.

use std::{path::Path, process::Stdio, time::Duration};

use nsh_testing::Headless;

use crate::{common, support};

/// Sends the check aid a command and waits for its answer.
fn check(checks: &Path, sent: &mut String, command: &str, answer: &str) {
    sent.push_str(command);
    sent.push('\n');
    std::fs::write(checks.join("commands"), sent.as_bytes()).unwrap();
    let asked = sent.lines().filter(|l| *l == command).count();
    let log = checks.join("log");
    for _ in 0..600 {
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        if text.lines().filter(|l| l.contains(answer)).count() >= asked {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!(
        "the check aid never said {answer:?}: {}",
        std::fs::read_to_string(&log).unwrap_or_default()
    );
}

/// The view's background, `0xRRGGBBAA`.
fn background(app: &Headless, selector: &str) -> Option<u32> {
    app.screen()
        .view_style(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("no {selector}"))
        .background_color
}

/// The look's opacities, as the screen keeps them: an alpha byte.
fn alpha(share: f32) -> u32 {
    (share * 255.0).round() as u32
}

/// The fill of a tray (the message box's, a card's) and of the raised card
/// in it, in Light or Dark. On Liquid Glass the tray is the glass, with
/// nothing laid on it in Light and a little of the card's grey in Dark, and
/// the card has no fill of its own, so that the one glass shows.
fn tray_and_card(dark: bool) -> (Option<u32>, Option<u32>) {
    match (support::surfaces::on_glass(), dark) {
        (false, false) => (Some(0x0A0A0A00 | alpha(0.035)), Some(0xFFFFFFFF)),
        (false, true) => (Some(0xFFFFFF00 | alpha(0.035)), Some(0x171717FF)),
        (true, false) => (None, None),
        (true, true) => (Some(0x17171700 | alpha(0.3)), None),
    }
}

#[test]
fn the_ai_pane_draws_kokonutuis_parts() {
    let (Some(exe), Some(python)) = (support::sandhilld(), common::python()) else {
        return;
    };
    let temp = common::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    let project = root.join("project");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let bin = root.join("bin");
    let checks = root.join("checks");
    for folder in [&home, &project, &bin, &checks, &project.join(".sandhill")] {
        std::fs::create_dir_all(folder).unwrap();
    }
    support::fake_codex(&bin.join("codex"), &python);
    let search = std::env::join_paths([bin.clone()].into_iter().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    std::fs::write(
        project.join(".sandhill/project.toml"),
        "[kernels]\npython = \"python3\"\n",
    )
    .unwrap();
    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .env("PATH", search)
            .env("CODEX_HOME", home.join("codex"))
            .env("CLAUDE_CONFIG_DIR", home.join("claude"))
            .env_remove("OPENAI_API_KEY")
            .env_remove("ANTHROPIC_API_KEY")
            .envs(common::daemon_env(temp.path(), false))
            .stdin(Stdio::null())
            .stderr(log),
        &socket,
    );
    // This is the only test in its process.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("SANDHILL_CHECKS", &checks);
        support::set_daemon(&temp, &exe, &state, false);
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let mut app = Headless::start(support::app_config(1650.0, 962.0)).unwrap();
    let wait = Duration::from_secs(45);
    let mut sent = String::new();
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_open_dialog(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    // No page of its own: the right column's sidebar shows through, as
    // the left column's (Juanjose, 2026-12-19, withdrawing Q1467's plain
    // page); the message box's tray, its card white (Q1468).
    let (tray, card) = tray_and_card(false);
    assert_eq!(background(&app, "id:agents-pane"), None);
    assert!(
        app.screen()
            .matches("id:right-column >> id:agents-pane")
            .unwrap()
    );
    assert_eq!(background(&app, "id:agent-box"), card);
    assert_eq!(background(&app, "id:agent-box-tray"), tray);

    app.type_text(
        "id:agent-composer",
        "Fit DESeq2 and shrink the fold changes",
    )
    .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:/^The fit worked/", wait).unwrap();

    // The ended turn's line: a circle for each kind of work done, the
    // read and the runs (Q1478).
    app.wait_for_within("id:agent-work >> text:/^Worked for /", wait)
        .unwrap();
    assert_eq!(app.screen().count("id:agent-work-kind").unwrap(), 2);
    app.press("id:agent-work").unwrap();

    // The to-do list as a card over the steps, its latest state, and no
    // "Updated the to-do list" lines (Q1475).
    app.wait_for_within("id:agent-todos", wait).unwrap();
    assert_eq!(app.screen().count("id:agent-todos").unwrap(), 1);
    assert!(app.screen().matches("text:1 of 4").unwrap());
    assert_eq!(app.screen().count("id:agent-todo-done").unwrap(), 1);
    assert_eq!(app.screen().count("id:agent-todo-now").unwrap(), 1);
    assert_eq!(app.screen().count("id:agent-todo-later").unwrap(), 2);
    assert!(
        app.screen()
            .matches("id:agent-todo-now >> text:Shrink the fold changes with apeglm")
            .unwrap()
    );
    // The one in hand has the running mark, still (Q1294); a done one is
    // struck through.
    assert!(
        app.screen()
            .matches("id:agent-todo-now >> id:spinner")
            .unwrap()
    );
    let done = app
        .screen()
        .span_style("id:agent-todo-done >> text:Fit DESeq2 with the donor in the model")
        .unwrap();
    assert!(done.decoration.line_through, "{done:?}");
    assert!(!app.screen().matches("text:/to-do list/").unwrap());

    // A thread between each step and the next (Q1473): the read, the fit
    // and the shrink.
    assert_eq!(app.screen().count("id:agent-step").unwrap(), 3);
    assert_eq!(app.screen().count("id:agent-step-thread").unwrap(), 2);

    // The failed command's last three of its six lines, numbered, on the
    // dark panel in Light too (Q1476, Q1479).
    app.wait_for_within("id:agent-failed", wait).unwrap();
    assert_eq!(app.screen().count("id:agent-failed-line").unwrap(), 3);
    for (number, line) in [
        (
            4,
            "Error in loadNamespace(x) : there is no package called ‘apeglm’",
        ),
        (
            5,
            "Calls: lfcShrink ... loadNamespace -> withRestarts -> withOneRestart -> doWithOneRestart",
        ),
        (6, "Execution halted"),
    ] {
        assert!(
            app.screen()
                .matches(&format!("id:agent-failed >> text:/^{number}$/"))
                .unwrap()
        );
        assert!(
            app.screen()
                .matches(&format!("id:agent-failed >> text:{line}"))
                .unwrap(),
            "{line}"
        );
    }
    assert_eq!(background(&app, "id:agent-failed-lines"), Some(0x0A0A0AFF));
    assert!(
        app.screen()
            .matches("id:agent-failed >> text:Failed after 1.3s")
            .unwrap()
    );
    // Show all opens the step's details, as a click on its line does, and
    // the panel gives way to them.
    app.press("id:agent-failed-show-all").unwrap();
    app.wait_for_within("id:agent-step-detail", wait).unwrap();
    app.wait_for_gone("id:agent-failed", wait).unwrap();
    assert!(
        app.screen()
            .matches("id:agent-step-detail >> text:/Execution halted/")
            .unwrap()
    );

    // How full the conversation is, on the tray's line, opens the context
    // panel, whose Compact is in ink (Q1468, Q1469).
    app.wait_for_within("id:agent-context >> text:46% of context", wait)
        .unwrap();
    app.press("id:agent-context").unwrap();
    app.wait_for_within("id:ctx-compact", wait).unwrap();
    let ink = support::surfaces::main_button(0x171717);
    assert_eq!(background(&app, "id:ctx-compact"), ink);
    app.press("id:agent-context").unwrap();
    app.wait_for_gone("id:ctx-compact", wait).unwrap();

    // An approval: a tray around a raised card, the command in its own
    // field, the one main choice in ink (Q1469, Q1470).
    app.type_text("id:agent-composer", "Install apeglm")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:agent-ask-main", wait).unwrap();
    assert!(
        app.screen()
            .matches("id:agent-ask-command >> text:/BiocManager::install/")
            .unwrap()
    );
    assert_eq!(background(&app, "id:agent-ask-main"), ink);
    assert_eq!(background(&app, "id:agent-ask"), tray);

    // Dark: the card #171717, the ink white, the panel still dark, the
    // tray what lies under it lightened, and still no page.
    check(&checks, &mut sent, "theme dark", "theme dark");
    app.wait_until("the ink turns white", wait, |s| {
        s.view_style("id:agent-ask-main")
            .ok()
            .flatten()
            .is_some_and(|style| style.background_color == support::surfaces::main_button(0xFFFFFF))
    })
    .unwrap();
    assert_eq!(background(&app, "id:agents-pane"), None);
    let (tray, card) = tray_and_card(true);
    assert_eq!(background(&app, "id:agent-box"), card);
    assert_eq!(background(&app, "id:agent-ask"), tray);
    assert_eq!(
        background(&app, "id:agent-todos"),
        background(&app, "id:agent-ask")
    );
    // The approval's main choice answers it.
    app.press("id:agent-ask-main").unwrap();
    app.wait_for_within("text:Installed apeglm.", wait).unwrap();
    app.wait_for_gone("id:agent-ask-main", wait).unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
