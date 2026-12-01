//! Stage 4 of `docs/design/done/welcome-to-main-window-plan.md` on nsh's
//! headless driver: Sandhill starts on the main window, reopening the
//! projects open at the last quit, each on its device, the one in front
//! then in front again; a server Sandhill was uninstalled from is left out
//! but stays in the saved list and first in Recent, its row opening the
//! server's page without connecting (question 445); one whose Connect
//! automatically is off comes back waiting, not connected (question 435).
//! Closing the window asks the quit question at
//! once and closes nothing one by one, so the saved list is kept; Cancel
//! leaves everything as it was; the Dock brings the main window and no
//! Welcome. Quitting from the window keeps the list for the next start.
//!
//! Everything runs against a test-owned sandhilld and a temporary home.
//! The two servers are never connected: their names end in `.invalid`,
//! which no network resolves, and Connect automatically is off for both.
//!
//! Skips (with a message) when sandhilld isn't built. A file of its own,
//! so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{px, size};
use nsh_core::platform::Os;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::{Value, json};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

fn sandhilld() -> Option<PathBuf> {
    let path = std::env::var_os("SANDHILL_DAEMON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/debug/sandhilld")
        });
    path.exists().then_some(path)
}

/// Sends the check aid `command` and returns its answer, the line holding
/// `answer` for this sending. The log is read from its file: writing it
/// draws nothing, so the screen's waits wouldn't look again.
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

/// The main window's projects, as the check aid lists them (each
/// `host:folder`, the one in front starred, those waiting marked).
fn projects(checks: &Path, sent: &mut String) -> String {
    check(checks, sent, "projects", "projects:")
}

/// The list of projects saved for the next start.
fn saved(home: &Path) -> Value {
    std::fs::read_to_string(home.join(".sandhill/app/gpui-windows.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

/// A trust question, when the folder is still to be decided: Restricted.
fn restricted_if_asked(app: &mut Headless, name: &str, shown: &str) {
    let long = Duration::from_secs(60);
    let ask = format!("text:Trust {name}?");
    let shown = format!("text:{shown}");
    app.wait_until("the project opens", long, |s| {
        s.matches(&shown).unwrap_or(false) || s.matches(&ask).unwrap_or(false)
    })
    .unwrap();
    if app.screen().matches(&ask).unwrap() {
        app.press("text:Open in Restricted Mode").unwrap();
    }
    app.wait_for_within(&shown, long).unwrap();
}

#[test]
fn the_last_quits_projects_reopen_and_closing_the_window_asks_to_quit() {
    let Some(exe) = sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let checks = root.join("checks");
    std::fs::create_dir_all(&checks).unwrap();
    let app_dir = home.join(".sandhill/app");
    std::fs::create_dir_all(&app_dir).unwrap();
    let folder = |name: &str, file: &str| {
        let path = root.join("projects").join(name);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join(file), "x\n").unwrap();
        path.display().to_string()
    };
    let gbm = folder("gbm", "analysis.R");
    let atac = folder("atac", "peaks.bed");
    // Two saved servers, Connect automatically off for both; Sandhill was
    // uninstalled from cluster.
    std::fs::write(
        app_dir.join("servers.json"),
        r#"["hpc.invalid", "cluster.invalid"]"#,
    )
    .unwrap();
    std::fs::write(
        app_dir.join("gpui.json"),
        r#"{"environmentSetupDeferred":true,
            "serverAutoConnect":{"hpc.invalid":false,"cluster.invalid":false},
            "uninstalledServers":["cluster.invalid"]}"#,
    )
    .unwrap();
    // Open at the last quit: gbm, a project on cluster, one on hpc, then
    // atac, in front.
    let place = |host: &str, path: &str| json!({"host": host, "path": path});
    std::fs::write(
        app_dir.join("gpui-windows.json"),
        json!({"windows": [{
            "tabs": [
                place("local", &gbm),
                place("cluster.invalid", "/srv/cluster/rnaseq"),
                place("hpc.invalid", "/srv/hpc/atlas"),
                place("local", &atac),
            ],
            "current": place("local", &atac),
        }]})
        .to_string(),
    )
    .unwrap();
    let mut serve = std::process::Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", &home)
        .envs(common::daemon_env(dir.path(), false))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("SANDHILL_CHECKS", &checks);
        support::set_daemon(&dir, &exe, false);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    sandhill::init().unwrap();

    let mut config = EngineConfig::new(nsh_core::element::Root::of::<sandhill::App>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1650.0), px(962.0));
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);
    let mut sent = String::new();

    // The main window, on atac (in front at the last quit), not the Start
    // page; Welcome doesn't open.
    restricted_if_asked(&mut app, "atac", "peaks.bed");
    app.wait_for_within("id:project-capsule-atac", long)
        .unwrap();
    app.wait_for_within("id:project-capsule-gbm", long).unwrap();
    assert!(!app.screen().matches("id:start-page").unwrap());
    let windows = app.window_ids().unwrap();
    assert!(!windows.iter().any(|w| w == "welcome"), "{windows:?}");
    // In their order; cluster's left out (connecting would install
    // Sandhill there again); hpc's back, waiting, never connected.
    let reopened =
        format!("projects: local:{gbm} hpc.invalid:/srv/hpc/atlas (waiting) *local:{atac}");
    let said = projects(&checks, &mut sent);
    assert!(said.ends_with(&reopened), "{said}");
    // The list saved for the next start follows what is open.
    // The list saved for the next start follows what is open, and keeps
    // cluster's project, left out but still listed (question 445).
    let kept = json!({"windows": [{
        "tabs": [
            place("local", &gbm),
            place("hpc.invalid", "/srv/hpc/atlas"),
            place("local", &atac),
            place("cluster.invalid", "/srv/cluster/rnaseq"),
        ],
        "current": place("local", &atac),
    }]});
    assert_eq!(saved(&home), kept);

    // Closing the window: the quit question at once. No project closes
    // (no "Close atac?"), the list stays, and Cancel leaves everything.
    app.press_window_close("main").unwrap();
    app.wait_for_within("id:quit-card", long).unwrap();
    app.wait_for_within("id:quit-card >> text:Quit Sandhill?", long)
        .unwrap();
    assert!(!app.screen().matches("text:Close atac?").unwrap());
    assert!(!app.screen().matches("text:Close gbm?").unwrap());
    assert!(projects(&checks, &mut sent).ends_with(&reopened));
    assert_eq!(saved(&home), kept);
    app.press("id:quit-cancel").unwrap();
    app.wait_for_gone("id:quit-card", long).unwrap();
    assert!(!app.quit());
    assert!(projects(&checks, &mut sent).ends_with(&reopened));
    app.wait_for_within("id:project-capsule-atac", long)
        .unwrap();

    // The Dock: the main window comes forward; nothing else opens.
    app.reopen().unwrap();
    assert_eq!(app.window_ids().unwrap(), windows);

    // cluster's project is listed, first, though cluster isn't connected;
    // pressing it opens cluster's page, where Connect installs Sandhill
    // there again, and connects nothing (question 445).
    app.press("id:new-project").unwrap();
    let row = "id:plus-row-/srv/cluster/rnaseq";
    app.wait_for_within(&format!("{row} >> text:Not connected"), long)
        .unwrap();
    let said = check(&checks, &mut sent, "start plus-state", "plus-state");
    assert!(
        said.contains("rows [(\"cluster.invalid\", \"/srv/cluster/rnaseq\")"),
        "{said}"
    );
    app.press(row).unwrap();
    app.wait_for_within(
        "text:Use Connect to install Sandhill on this server again.",
        long,
    )
    .unwrap();
    let said = check(&checks, &mut sent, "start devices-state", "devices-state");
    assert!(said.contains("cluster.invalid 0 (Not connected)"), "{said}");
    assert!(projects(&checks, &mut sent).ends_with(&reopened));

    // Closing it again and quitting, keeping background work: the list is
    // kept for the next start.
    app.press_window_close("main").unwrap();
    app.wait_for_within("id:quit-keep-running-and-quit", long)
        .unwrap();
    app.press("id:quit-keep-running-and-quit").unwrap();
    let start = std::time::Instant::now();
    while !app.quit() {
        assert!(start.elapsed() < long, "Sandhill didn't quit");
        app.wait(Duration::from_millis(50)).unwrap();
    }
    assert_eq!(saved(&home), kept);

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
