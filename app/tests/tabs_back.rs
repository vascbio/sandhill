//! Question 446 of `docs/design/done/welcome-to-main-window-plan.md` on nsh's
//! headless driver: a project comes back with the files it had open and
//! the one shown, as Recent's footnote promises ("Reopening it reattaches
//! to them and restores your tabs"); a file gone since is left out. A
//! guided analysis comes back with its tabs too, its Guide and guided
//! layout as they were. The same restore runs for the projects reopened as
//! Sandhill starts.
//!
//! Against a test-owned sandhilld and a temporary home. Skips (with a
//! message) when sandhilld isn't built. A file of its own, so its `HOME` is
//! its own process's.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use nsh_core::geometry::{px, size};
use nsh_core::platform::Os;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{Call, GuidedKind, GuidedLanguage, client};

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

/// One call to the test's daemon, on a connection of its own.
fn call<T: serde::de::DeserializeOwned>(socket: &Path, request: Call) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(60), async {
                let client = client::Client::connect_unix(socket).await?;
                client.call::<T>(request).await
            })
            .await
            .expect("the test daemon didn't answer within a minute")
        })
        .unwrap()
}

/// Sends the check aid a command and returns its answer: the `n`th line
/// starting `answer` (counting from 1). Its log is read from the file:
/// writing it draws nothing, so the screen's waits wouldn't look again.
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

/// A trust question, when the folder is still to be decided: Restricted.
fn restricted_if_asked(app: &mut Headless, name: &str) {
    let long = Duration::from_secs(60);
    let ask = format!("text:Trust {name}?");
    let shown = format!("id:project-capsule-{name}");
    app.wait_until("the project opens", long, |s| {
        s.matches(&ask).unwrap_or(false) || s.matches("text:Restricted").unwrap_or(false)
    })
    .unwrap();
    if app.screen().matches(&ask).unwrap() {
        app.press("text:Open in Restricted Mode").unwrap();
    }
    app.wait_for_within(&shown, long).unwrap();
}

#[test]
fn a_project_comes_back_with_its_tabs() {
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
    std::fs::create_dir_all(home.join(".sandhill/app")).unwrap();
    std::fs::write(
        home.join(".sandhill/app/gpui.json"),
        r#"{"environmentSetupDeferred":true}"#,
    )
    .unwrap();
    let project = root.join("projects/gbm");
    std::fs::create_dir_all(project.join("notes")).unwrap();
    std::fs::write(project.join("analysis.R"), "x <- 1\n").unwrap();
    std::fs::write(project.join("notes/plan.md"), "# Plan\n").unwrap();
    std::fs::write(project.join("README.md"), "# gbm\n").unwrap();
    std::fs::write(project.join("counts.csv"), "gene,a\nTP53,1\n").unwrap();
    support::settings_already_asked(&home, &project);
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
    // A guided bulk RNA-seq analysis, made by the daemon beside a count
    // table.
    let lab = root.join("lab");
    std::fs::create_dir_all(&lab).unwrap();
    let counts = lab.join("counts.csv");
    std::fs::write(
        &counts,
        "gene,ctrl_1,ctrl_2,trt_1,trt_2\nENSG00000141510,120,98,300,280\n",
    )
    .unwrap();
    let guided: String = call(
        &socket,
        Call::GuidedCreate {
            language: GuidedLanguage::R,
            kind: GuidedKind::BulkRnaseq,
            parent: lab.to_string_lossy().into_owned(),
            name: "counts analysis".into(),
            inputs: vec![counts.to_string_lossy().into_owned()],
            sheet: None,
        },
    );
    support::settings_already_asked(&home, Path::new(&guided));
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
    app.wait_for_within("id:start-page", long).unwrap();

    // gbm with three files open, notes/plan.md shown.
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press("id:start-open-folder").unwrap();
    restricted_if_asked(&mut app, "gbm");
    for rel in ["analysis.R", "README.md", "notes/plan.md"] {
        check(
            &checks,
            &mut sent,
            &format!("open {rel}"),
            &format!("did: open {rel}"),
        );
        app.wait_for_within(&format!("id:file-tab-{rel}"), long)
            .unwrap();
    }
    let said = check(&checks, &mut sent, "file-tabs", "file-tabs:");
    assert!(
        said.contains("file-tabs: analysis.R | README.md | *notes/plan.md "),
        "{said}"
    );

    // Closed, README.md moved away, then gbm from Recent: its tabs come
    // back, the one gone left out, notes/plan.md shown.
    app.press("id:close-project-gbm").unwrap();
    app.wait_for_within("id:start-page", long).unwrap();
    std::fs::rename(project.join("README.md"), root.join("README.md")).unwrap();
    let row = format!("id:project-{}", project.display());
    app.wait_for_within(&row, long).unwrap();
    app.press(&row).unwrap();
    restricted_if_asked(&mut app, "gbm");
    app.wait_for_within("id:file-tab-notes/plan.md", long)
        .unwrap();
    app.wait_for_within("id:file-tab-analysis.R", long).unwrap();
    assert!(!app.screen().matches("id:file-tab-README.md").unwrap());
    let said = check(&checks, &mut sent, "file-tabs", "file-tabs:");
    assert!(
        said.contains("file-tabs: analysis.R | *notes/plan.md "),
        "{said}"
    );
    app.press("id:close-project-gbm").unwrap();
    app.wait_for_within("id:start-page", long).unwrap();

    // The guided analysis, with a file open beside its Guide: closed and
    // reopened from Recent, its tab comes back and the Guide and the
    // guided layout stay.
    app.on_pick_paths(vec![PathBuf::from(&guided)]).unwrap();
    app.press("id:start-open-folder").unwrap();
    app.wait_for_within("id:guide-header", long)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    check(
        &checks,
        &mut sent,
        "open .sandhill/analysis.json",
        "did: open .sandhill/analysis.json",
    );
    app.wait_for_within("id:file-tab-.sandhill/analysis.json", long)
        .unwrap();
    let before = check(&checks, &mut sent, "guide state", "guide:");
    assert!(before.contains("guided layout true"), "{before}");
    app.press("id:close-project-counts analysis").unwrap();
    app.wait_for_within("id:start-page", long).unwrap();
    let row = format!("id:project-{guided}");
    app.wait_for_within(&row, long).unwrap();
    app.press(&row).unwrap();
    app.wait_for_within("id:guide-header", long).unwrap();
    app.wait_for_within("id:file-tab-.sandhill/analysis.json", long)
        .unwrap();
    app.wait_for_within("id:guide-tab", long).unwrap();
    let after = check(&checks, &mut sent, "guide state", "guide:");
    assert!(after.contains("guided layout true"), "{after}");

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
