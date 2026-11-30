//! Juanjose's three changes of 2026-11-29, in a project window on nsh's
//! headless driver with a test-owned sandhilld:
//!
//! - General's "Italic in syntax highlighting" and "Ligatures" start off
//!   ("set both to false for default") and reach an open script at once:
//!   off, its italic words stand upright, and its code carries the bit
//!   Sandhill's copy of nsh's Mac text engine reads as ligatures off ("add
//!   a switch in setting to enable/disable italic font in syntax
//!   highligting, as well as a ligature switch.");
//! - the editor's bar names no file ("do not show the file names in the
//!   left corner of the editor.");
//! - the Console opens minimized, whatever the project's saved panes say:
//!   its tab bar with its buttons and one input line, no output, no box
//!   around the input; code run from that line opens it ("when minized it,
//!   only the tab bar and the single line input area are shown. Default to
//!   minimize the console pane when starting sandhill.").
//!
//! Skips (with a message) when sandhilld isn't built.

#![cfg(target_os = "macos")]

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{px, size};
use nsh_core::platform::Os;
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, Screen};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// The workspace's own build of sandhilld (`cargo build -p sandhill-daemon`).
fn sandhilld() -> Option<PathBuf> {
    let path = std::env::var_os("SANDHILL_DAEMON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/debug/sandhilld")
        });
    path.exists().then_some(path)
}

fn height(s: &Screen, id: &str) -> Option<f32> {
    s.layout(&format!("id:{id}"))
        .ok()
        .flatten()
        .map(|n| n.bounds.size.height.0)
}

/// The Console minimized: the line over it, its tab bar and its input line,
/// nothing else.
fn minimized(s: &Screen) -> bool {
    match (
        height(s, "console-panel"),
        height(s, "console-head"),
        height(s, "console-input-box"),
    ) {
        (Some(panel), Some(head), Some(input)) => (panel - (1.0 + head + input)).abs() < 0.5,
        _ => false,
    }
}

#[test]
fn fonts_switches_the_bar_without_a_name_and_the_console_minimized() {
    let Some(exe) = sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    let socket = state.join("sandhilld.sock");
    let project = dir.path().join("pbmc");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(project.join("scripts")).unwrap();
    std::fs::write(
        project.join("scripts/02_markers.R"),
        "library(Seurat)\nm <- mean(x, na.rm = TRUE)\nok <- m != 0 |> isTRUE()\n",
    )
    .unwrap();
    // The project's panes as saved last time: the Console open on the
    // Terminal. The window opens with it minimized all the same.
    let app_dir = home.join(sandhill_proto::APP_PATH);
    std::fs::create_dir_all(&app_dir).unwrap();
    let saved = serde_json::json!({
        "version": 3, "guided": false, "files": true, "agents": true,
        "console": true, "middle": "split", "consoleTab": "terminal",
        "leftTab": "files", "rightTab": "ai",
        "leftShare": 0.2, "rightShare": 0.3, "consoleShare": 0.35
    });
    let real = project.canonicalize().unwrap();
    std::fs::write(
        app_dir.join("gpui.json"),
        serde_json::json!({
            "projectPanes": {"local": {
                project.display().to_string(): saved.clone(),
                real.display().to_string(): saved,
            }}
        })
        .to_string(),
    )
    .unwrap();
    let mut serve = std::process::Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", &home)
        .env("CODEX_HOME", home.join("codex"))
        .env("CLAUDE_CONFIG_DIR", home.join("claude"))
        .env_remove("OPENAI_API_KEY")
        .env_remove("ANTHROPIC_API_KEY")
        .envs(common::daemon_env(dir.path(), false))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, false);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let mut config = EngineConfig::new(nsh_core::element::Root::of::<sandhill::App>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1470.0), px(956.0));
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);

    app.wait_for_within("text:File → Open Folder… (⌘O) to open a project.", long)
        .unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", long).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_gone("id:trust-folder", long).unwrap();
    app.wait_for_within("text:scripts", long).unwrap();

    // The Console opened minimized, on the Console tab, against the saved
    // split on the Terminal: at the default sizes 65 points (the line over
    // it, the 30-point tab bar, one 20-point line with 7 above and below).
    app.wait_until("the Console minimized", long, minimized)
        .unwrap();
    let s = app.screen();
    assert_eq!(height(s, "console-panel"), Some(65.0));
    assert_eq!(height(s, "console-input"), Some(20.0));
    // Its tab bar keeps its buttons; the input shows, the output doesn't.
    assert!(s.matches("id:console-head >> id:console-kernel").unwrap());
    assert!(s.matches("id:console-input").unwrap());
    assert!(!s.matches("id:console-empty").unwrap());
    assert!(!s.matches("id:console-transcript").unwrap());
    // No grip to drag the one line taller.
    assert!(!s.matches("id:console-input-grip").unwrap());

    // The editor's bar names no file: Run, the kernel and Save only.
    app.press("text:scripts").unwrap();
    app.wait_for_within("text:02_markers.R", long).unwrap();
    app.press("text:02_markers.R").unwrap();
    app.wait_for_within("id:jump-bar >> id:run-line", long)
        .unwrap();
    app.wait_for_within("id:document >> text:library(Seurat)", long)
        .unwrap();
    let s = app.screen();
    assert!(!s.matches("id:jump-file").unwrap());
    assert!(!s.matches("id:jump-bar >> text:02_markers.R").unwrap());
    assert!(
        s.matches("id:file-tab-scripts/02_markers.R >> text:02_markers.R")
            .unwrap()
    );
    // Opening a file left the Console minimized.
    assert!(minimized(s));

    // Both switches start off (Juanjose, 2026-11-29: "set both to false
    // for default"): R's library() and argument names upright, ligatures
    // off.
    let italic = |s: &Screen, word: &str| {
        s.span_style(&format!("id:document >> text:{word}"))
            .unwrap()
            .italic
    };
    let ligatures_off = |s: &Screen| {
        s.span_style("id:document >> text:library")
            .unwrap()
            .font_variant
            .0
            & nsh_platform_macos::CODE_LIGATURES_OFF
            != 0
    };
    let s = app.screen();
    assert!(!italic(s, "library") && !italic(s, "na.rm"));
    assert!(!italic(s, "mean"));
    assert!(ligatures_off(s));

    // General's two switches, in Welcome's Settings.
    // Welcome, from the title bar's ☰ menu.
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:mm-welcome", long).unwrap();
    app.press("id:mm-welcome").unwrap();
    app.wait_for_within("id:page-general", long).unwrap();
    app.press("id:page-general").unwrap();
    let italic_switch = "role:switch[Italic in syntax highlighting]";
    let ligatures_switch = "role:switch[Ligatures]";
    app.wait_for_within(italic_switch, long).unwrap();
    app.wait_for_within(ligatures_switch, long).unwrap();
    app.press(italic_switch).unwrap();
    app.press(ligatures_switch).unwrap();
    app.wait_until("both switches saved on", long, |_| {
        std::fs::read_to_string(home.join(".sandhill/app/gpui.json"))
            .is_ok_and(|t| t.contains("\"italic\":true") && t.contains("\"ligatures\":true"))
    })
    .unwrap();
    // The open script follows at once, without being edited: syntax
    // colouring's italic and the font's ligatures.
    app.press("id:project-capsule-pbmc").unwrap();
    app.wait_for_within("id:document >> text:library(Seurat)", long)
        .unwrap();
    app.wait_until("library() in italic", long, |s| {
        italic(s, "library") && italic(s, "na.rm")
    })
    .unwrap();
    assert!(!italic(app.screen(), "mean"));
    assert!(!ligatures_off(app.screen()));
    // And off again.
    // Welcome, from the title bar's ☰ menu.
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:mm-welcome", long).unwrap();
    app.press("id:mm-welcome").unwrap();
    app.wait_for_within(italic_switch, long).unwrap();
    app.press(italic_switch).unwrap();
    app.press(ligatures_switch).unwrap();
    app.press("id:project-capsule-pbmc").unwrap();
    app.wait_for_within("id:document >> text:library(Seurat)", long)
        .unwrap();
    app.wait_until("library() upright again", long, |s| {
        !italic(s, "library") && ligatures_off(s)
    })
    .unwrap();

    // Code run from the minimized input line opens the Console, so what it
    // says shows (here: no kernel yet).
    app.type_text("id:console-input", "1 + 1").unwrap();
    app.press_key("enter").unwrap();
    app.wait_until("the Console open", long, |s| {
        !minimized(s) && height(s, "console-panel").is_some_and(|h| h > 200.0)
    })
    .unwrap();
    app.wait_for_within("text:Choose a kernel to run code in the Console.", long)
        .unwrap();
    // The fold button minimizes it again; the Jobs tab opens it (Jobs, not
    // the Terminal, which would start a shell).
    app.press("id:console-fold").unwrap();
    app.wait_until("the Console minimized", long, minimized)
        .unwrap();
    app.press("id:tab-jobs").unwrap();
    app.wait_until("the Console open on Jobs", long, |s| {
        !minimized(s) && height(s, "console-panel").is_some_and(|h| h > 200.0)
    })
    .unwrap();
    // Minimized from Jobs, it shows the Console's input line.
    app.press("id:console-fold").unwrap();
    app.wait_until("the Console minimized", long, minimized)
        .unwrap();
    assert!(app.screen().matches("id:console-input").unwrap());
    // Hidden by the title bar's button and shown again, it is still
    // minimized: hidden and minimized are two states.
    app.press("id:toggle-console").unwrap();
    app.wait_for_gone("id:console-head", long).unwrap();
    app.press("id:toggle-console").unwrap();
    app.wait_until("the Console minimized", long, minimized)
        .unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
