//! Stage 2 of `docs/design/done/welcome-back-plan.md` on nsh's headless driver:
//! a start after a quit with projects open is Welcome alone, on Recent,
//! those projects first, one click away; none reopens by itself (they did
//! from 2026-12-01 to 2026-12-06, questions 435 and 446). A project on a
//! server Sandhill was uninstalled from stays listed, its row opening the
//! server's page without connecting (question 445). One opened from Recent
//! opens alone in the main window, and the list saved for the next start
//! keeps the uninstalled server's project. The Dock brings the main window
//! once it is open, else Welcome.
//!
//! Everything runs against a test-owned sandhilld and a temporary home.
//! The two servers are never connected: their names end in `.invalid`,
//! which no network resolves, and Connect automatically is off for both.
//!
//! Skips (with a message) when sandhilld isn't built. A file of its own,
//! so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{Call, ProjectInfo, client};
use serde_json::{Value, json};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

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
/// `host:folder`, the one in front starred).
fn projects(checks: &Path, sent: &mut String) -> String {
    check(checks, sent, "projects", "projects:")
}

/// Opens `path` as a project on the test daemon, as an earlier session
/// did, so it is among the daemon's recent projects.
fn opened_before(socket: &Path, path: &str) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(10), async {
            let client = client::Client::connect_unix(socket).await.unwrap();
            client
                .call::<ProjectInfo>(Call::OpenProject {
                    path: path.to_string(),
                })
                .await
                .unwrap();
        })
        .await
        .unwrap();
    });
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
fn the_last_quits_projects_are_first_in_welcomes_recent_none_reopened() {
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
    let notes = folder("notes", "notes.md");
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
    let last = json!({"windows": [{
        "tabs": [
            place("local", &gbm),
            place("cluster.invalid", "/srv/cluster/rnaseq"),
            place("hpc.invalid", "/srv/hpc/atlas"),
            place("local", &atac),
        ],
        "current": place("local", &atac),
    }]});
    std::fs::write(app_dir.join("gpui-windows.json"), last.to_string()).unwrap();
    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &socket,
    );
    // This Mac's daemon knows the three; notes was opened last, so by
    // recency alone it would come first.
    for path in [&gbm, &atac, &notes] {
        opened_before(&socket, path);
        std::thread::sleep(Duration::from_millis(20));
    }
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

    // Welcome alone, on Recent: nothing reopened, no main window, no trust
    // question.
    let row = |path: &str| format!("id:welcome-page >> id:project-{path}");
    app.wait_for_within(&row(&notes), long).unwrap();
    app.wait_for_within(&row(&gbm), long).unwrap();
    app.wait_for_within(&row(&atac), long).unwrap();
    assert_eq!(app.window_ids().unwrap(), ["welcome"]);
    assert!(!app.screen().matches("text:Trust gbm?").unwrap());
    assert!(!app.screen().matches("text:Trust atac?").unwrap());
    let raised = app
        .screen()
        .view_style("id:welcome-sidebar >> id:page-projects")
        .unwrap()
        .unwrap();
    assert_eq!(raised.background_color, Some(0xFFFFFFFF), "{raised:?}");
    // Last time's projects come first, notes after them though it was
    // opened last.
    let top = |app: &Headless, path: &str| {
        app.screen()
            .layout(&row(path))
            .unwrap()
            .unwrap()
            .bounds
            .origin
            .y
            .0
    };
    assert!(top(&app, &gbm) < top(&app, &notes), "gbm before notes");
    assert!(top(&app, &atac) < top(&app, &notes), "atac before notes");

    // cluster's project is listed though cluster isn't connected, saying
    // so; pressing it opens cluster's page, where Connect installs
    // Sandhill there again, and connects nothing (question 445).
    let cluster = row("/srv/cluster/rnaseq");
    app.wait_for_within(&format!("{cluster} >> text:Not connected"), long)
        .unwrap();
    app.press(&cluster).unwrap();
    app.wait_for_within(
        "text:Use Connect to install Sandhill on this server again.",
        long,
    )
    .unwrap();
    assert_eq!(app.window_ids().unwrap(), ["welcome"]);
    // Nothing reopened, nothing saved over the list.
    assert_eq!(saved(&home), last);

    // gbm from Recent: it opens alone in the main window, Welcome
    // stepping aside. The list saved for the next start follows what is
    // open, keeping cluster's project (question 445).
    app.press("id:welcome-sidebar >> id:page-projects").unwrap();
    app.wait_for_within(&row(&gbm), long).unwrap();
    app.press(&row(&gbm)).unwrap();
    restricted_if_asked(&mut app, "gbm", "analysis.R");
    let said = projects(&checks, &mut sent);
    assert!(said.ends_with(&format!("projects: *local:{gbm}")), "{said}");
    let kept = json!({"windows": [{
        "tabs": [
            place("local", &gbm),
            place("cluster.invalid", "/srv/cluster/rnaseq"),
        ],
        "current": place("local", &gbm),
    }]});
    for _ in 0..100 {
        if saved(&home) == kept {
            break;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    assert_eq!(saved(&home), kept);

    // The Dock: the main window comes forward; nothing else opens.
    let windows = app.window_ids().unwrap();
    app.reopen().unwrap();
    assert_eq!(app.window_ids().unwrap(), windows);

    // Quitting, keeping background work: the list is kept for the next
    // start.
    app.quit_request().unwrap();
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
