//! Stage 3 of `docs/design/done/welcome-to-main-window-plan.md` on nsh's headless
//! driver: the This Mac menu lists every device with its count or state and
//! offers Connect to Server… over the main window; the title bar's `+` list
//! leaves out the projects open on the device in front, keeps Recent's
//! order, and opens a row from its keys; its Start an Analysis… opens one
//! Start tab per device, which a project replaces and whose × goes back; a
//! server Sandhill was uninstalled from opens its page in Welcome; a folder
//! dropped on a project's window opens as a project. Everything runs
//! against a test-owned sandhilld and a temporary home; the saved servers
//! are never connected (Connect automatically is off, and the one pressed
//! is one Sandhill was uninstalled from), so no ssh is run.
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

/// Waits for the check aid's log to hold `said`: writing it draws nothing,
/// so the screen's waits wouldn't look again.
fn check_said(log: &Path, said: &str) -> String {
    for _ in 0..600 {
        let text = std::fs::read_to_string(log).unwrap_or_default();
        if let Some(line) = text.lines().rev().find(|l| l.contains(said)) {
            return line.to_string();
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!(
        "the check aid never said {said:?}: {}",
        std::fs::read_to_string(log).unwrap_or_default()
    );
}

/// Sends the check aid a command and returns its answer line, the one
/// starting `answer` (`did: COMMAND` when none is given).
fn check(checks: &Path, sent: &mut String, command: &str) -> String {
    check_answer(checks, sent, command, &format!("did: {command}"))
}

fn check_answer(checks: &Path, sent: &mut String, command: &str, answer: &str) -> String {
    sent.push_str(command);
    sent.push('\n');
    std::fs::write(checks.join("commands"), sent.as_bytes()).unwrap();
    check_said(&checks.join("log"), answer)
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
fn the_plus_list_start_tab_and_device_menu() {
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
    // Two saved servers, never connected: Connect automatically is off for
    // both, and Sandhill was uninstalled from cluster. Their names end in
    // `.invalid`, which no network resolves.
    std::fs::write(
        home.join(".sandhill/app/servers.json"),
        r#"["lab.invalid", "cluster.invalid"]"#,
    )
    .unwrap();
    std::fs::write(
        home.join(".sandhill/app/gpui.json"),
        r#"{"environmentSetupDeferred":true,
            "serverAutoConnect":{"lab.invalid":false,"cluster.invalid":false},
            "uninstalledServers":["cluster.invalid"]}"#,
    )
    .unwrap();
    let folder = |name: &str, file: &str| {
        let path = root.join("projects").join(name);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join(file), "x\n").unwrap();
        path
    };
    let gbm = folder("gbm", "analysis.R");
    let atac = folder("atac", "peaks.bed");
    let third = folder("third", "notes.md");
    let dropped = folder("dropped", "reads.tsv");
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
    app.wait_for_within("id:start-page", long).unwrap();

    // The This Mac menu: Devices, every device (This Mac first, then the
    // servers A to Z) with its state, then Connect to Server….
    app.press("id:device-capsule").unwrap();
    app.wait_for_within("id:device-menu >> text:Devices", long)
        .unwrap();
    app.wait_for_within("id:device-rows >> id:device-local", long)
        .unwrap();
    app.wait_for_within("id:device-lab.invalid >> text:Not connected", long)
        .unwrap();
    app.wait_for_within("id:device-cluster.invalid >> text:Not connected", long)
        .unwrap();
    let said = check(&checks, &mut sent, "start devices-state");
    assert!(
        said.ends_with(
            ": *local 0, cluster.invalid 0 (Not connected), lab.invalid 0 (Not connected)"
        ),
        "{said}"
    );
    // Connect to Server…: its card over the main window, which refuses
    // "local" (this Mac) without connecting anything.
    app.press("id:device-connect-server").unwrap();
    app.wait_for_gone("id:device-menu", long).unwrap();
    app.wait_for_within("id:server-field", long).unwrap();
    app.type_text("id:server-field", "local").unwrap();
    app.press("id:server-connect").unwrap();
    app.wait_for_within("text:\"local\" is this Mac", long)
        .unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("id:server-field", long).unwrap();

    // Two projects: gbm opened and closed (Recent lists it), atac open.
    app.on_pick_paths(vec![gbm.clone()]).unwrap();
    app.press("id:start-open-folder").unwrap();
    restricted_if_asked(&mut app, "gbm", "analysis.R");
    app.press("id:close-project-gbm").unwrap();
    app.wait_for_within("id:start-page", long).unwrap();
    app.on_pick_paths(vec![atac.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    restricted_if_asked(&mut app, "atac", "peaks.bed");
    app.wait_for_gone("id:start-page", long).unwrap();

    // The + list: gbm, not atac (open on the device in front), then Start
    // an Analysis… and Open Folder… ⌘O.
    app.press("id:new-project").unwrap();
    app.wait_for_within("id:plus-list", long).unwrap();
    let gbm_row = format!("id:plus-row-{}", gbm.display());
    app.wait_for_within(&gbm_row, long).unwrap();
    assert!(
        !app.screen()
            .matches(&format!("id:plus-row-{}", atac.display()))
            .unwrap()
    );
    app.wait_for_within("id:plus-start >> text:Start an Analysis…", long)
        .unwrap();
    app.wait_for_within("id:plus-open-folder >> text:⌘O", long)
        .unwrap();
    let said = check(&checks, &mut sent, "start plus-state");
    assert!(
        said.ends_with(&format!(
            ": front local, open true, rows [(\"local\", \"{}\")]",
            gbm.display()
        )),
        "{said}"
    );
    // ↓ then Return opens the first row: gbm, beside atac.
    app.press_key("down").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_gone("id:plus-list", long).unwrap();
    restricted_if_asked(&mut app, "gbm", "analysis.R");
    app.wait_for_within("id:project-capsule-gbm", long).unwrap();
    app.wait_for_within("id:project-capsule-atac", long)
        .unwrap();

    // Start an Analysis…: a Start tab after the projects, on Start an
    // Analysis; asked again, still one.
    for _ in 0..2 {
        app.press("id:new-project").unwrap();
        app.wait_for_within("id:plus-start", long).unwrap();
        app.press("id:plus-start").unwrap();
        app.wait_for_within("id:start-page", long).unwrap();
        app.wait_for_within("id:start-capsule >> text:Start", long)
            .unwrap();
    }
    let said = check_answer(&checks, &mut sent, "projects", "projects:");
    // Each entry is `host:folder`, a Start tab's with no folder.
    let tabs = said
        .split_whitespace()
        .skip(1)
        .filter(|t| t.ends_with(':'))
        .count();
    assert_eq!(tabs, 1, "one Start tab: {said}");
    // Beside the projects its title bar keeps their capsules and +.
    app.wait_for_within("id:start-title-bar >> id:project-capsule-gbm", long)
        .unwrap();
    app.wait_for_within("id:start-title-bar >> id:new-project", long)
        .unwrap();
    // Its × goes back to the project used last.
    app.press("id:close-start").unwrap();
    app.wait_for_gone("id:start-capsule", long).unwrap();
    app.wait_for_gone("id:start-page", long).unwrap();
    app.wait_for_within("text:analysis.R", long).unwrap();
    // A folder opened from a Start tab takes its place.
    app.press("id:new-project").unwrap();
    app.press("id:plus-start").unwrap();
    app.wait_for_within("id:start-capsule", long).unwrap();
    app.on_pick_paths(vec![third.clone()]).unwrap();
    app.press("id:start-open-folder").unwrap();
    restricted_if_asked(&mut app, "third", "notes.md");
    app.wait_for_within("id:project-capsule-third", long)
        .unwrap();
    app.wait_for_gone("id:start-capsule", long).unwrap();

    // A folder dropped on a project's window opens as a project there.
    app.drop_files(
        "id:title-projects",
        vec![format!("file://{}", dropped.display())],
    )
    .unwrap();
    restricted_if_asked(&mut app, "dropped", "reads.tsv");
    app.wait_for_within("id:project-capsule-dropped", long)
        .unwrap();

    // A server Sandhill was uninstalled from opens its page in Welcome,
    // where Connect installs Sandhill there on purpose.
    app.press("id:device-capsule").unwrap();
    app.wait_for_within("id:device-cluster.invalid", long)
        .unwrap();
    app.press("id:device-cluster.invalid").unwrap();
    app.wait_for_within(
        "text:Use Connect to install Sandhill on this server again.",
        long,
    )
    .unwrap();

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
