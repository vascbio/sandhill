//! Work a press starts runs to its end, though the press's own change draws
//! again the part of the page that drew the button (`crate::tasks`): nsh
//! ends a task with the owner it was started under, and a press runs under
//! that part. Each case here hung, did nothing or showed old data before:
//! - Open Folder… on This Mac's page in Settings opens the folder chosen
//!   (before stage 5 of `docs/design/done/welcome-to-main-window-plan.md`,
//!   from Welcome's empty Recent, which the press drew away);
//! - This Mac's page, chosen from another page, reads its projects again
//!   (Recent's, before Recent moved to the main window);
//! - a device tab on Agents connects the server, which ends in Connected or
//!   in why not, never in Connecting… for good;
//! - Connect to Server says why a server couldn't be reached;
//! - a folder clicked in Sandhill's own folder chooser lists its files.
//!
//! On nsh's headless driver against a test-owned sandhilld and a temporary
//! home; `ssh` is a stand-in that fails at once. Skips (with a message) when
//! sandhilld isn't built. A file of its own, so its `HOME` is its own
//! process's.

#![cfg(target_os = "macos")]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use nsh_core::element::desktop;
use nsh_core::platform::Os;
use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{Call, ProjectInfo, client};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// A saved server that isn't connected: its automatic connection is off.
const SERVER: &str = "lab-gpu";

fn sandhilld() -> Option<PathBuf> {
    let path = std::env::var_os("SANDHILL_DAEMON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/debug/sandhilld")
        });
    path.exists().then_some(path)
}

/// Opens `path` as a project on the test daemon, as another window would,
/// after Welcome has read its projects.
fn open_project(socket: &Path, path: &Path) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(10), async {
            let client = client::Client::connect_unix(socket).await.unwrap();
            client
                .call::<ProjectInfo>(Call::OpenProject {
                    path: path.to_string_lossy().into_owned(),
                })
                .await
                .unwrap();
        })
        .await
        .unwrap();
    });
}

/// Welcome, and a window whose button opens Sandhill's folder chooser on
/// This Mac (servers' Open Folder…; the chooser reads through the daemon).
#[component]
fn TestApp() -> impl IntoElement {
    desktop::open_window(sandhill::welcome::window_spec());
    desktop::open_window(
        desktop::window()
            .id("links")
            .title("Links")
            .default_size(size(px(320.0), px(120.0)))
            .content(|| {
                view()
                    .test_id("open-chooser")
                    .cursor_pointer()
                    .on_press(|| {
                        if let Some(w) = sandhill::welcome::Welcome::current() {
                            w.open_server_chooser("local".into());
                        }
                    })
                    .child(text("Choose a folder on This Mac"))
            }),
    );
    view()
}

#[test]
fn pressed_work_runs_to_its_end() {
    let Some(exe) = sandhilld() else {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let app_dir = home.join(".sandhill/app");
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::write(
        app_dir.join("gpui.json"),
        serde_json::json!({
            "environmentSetupDeferred": true,
            "serverAutoConnect": {SERVER: false},
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        app_dir.join("servers.json"),
        serde_json::json!([SERVER]).to_string(),
    )
    .unwrap();
    // A folder with a file, for the chooser; a folder opened from Recent;
    // a project opened later.
    std::fs::create_dir_all(home.join("data")).unwrap();
    std::fs::write(home.join("data/counts.tsv"), "gene\tA\n").unwrap();
    let first = root.join("projects/atac");
    std::fs::create_dir_all(&first).unwrap();
    let project = root.join("projects/gbm");
    std::fs::create_dir_all(&project).unwrap();
    let ssh = root.join("ssh");
    std::fs::write(
        &ssh,
        "#!/bin/sh\necho 'ssh: Could not resolve hostname (test stand-in)' >&2\nexit 255\n",
    )
    .unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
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
        support::set_daemon(&dir, &exe, false);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::set_var("SANDHILL_SSH", &ssh);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::remove_var("SANDHILL_APPEARANCE");
        std::env::set_var("SANDHILL_GLASS", "1");
    }
    sandhill::init().unwrap();

    let mut config = EngineConfig::new(nsh_core::element::Root::of::<TestApp>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1036.0), px(800.0));
    let mut app = Headless::start(config).unwrap();
    let long = Duration::from_secs(60);
    // Settings opens on General.
    app.wait_for_within("id:page-general", long).unwrap();
    app.wait_for_within("text:Code font", long).unwrap();

    // ---- Open Folder… on This Mac's page opens the folder chosen ----
    app.press("id:device-local").unwrap();
    app.wait_for_within(
        "text:No projects yet. Open a folder with your analysis to start one.",
        long,
    )
    .unwrap();
    app.on_pick_paths(vec![first.clone()]).unwrap();
    app.press("id:open-folder").unwrap();
    app.wait_for_within("text:Trust atac?", long)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press("text:Open in Restricted Mode").unwrap();
    app.wait_for_gone("text:Trust atac?", long).unwrap();
    // The main window's ☰ menu's Settings… brings Settings back.
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:mm-welcome", long).unwrap();
    app.press("id:mm-welcome").unwrap();

    // ---- This Mac's page reads its projects again when it is chosen ----
    app.wait_for_within("text:Code font", long).unwrap();
    open_project(&socket, &project);
    app.press("id:device-local").unwrap();
    let row = format!("id:project-{}", project.display());
    app.wait_for_within(&row, long)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));

    // ---- A device tab's connection ends, here in why not ----
    app.press("id:page-accounts").unwrap();
    app.wait_for_within("id:device-tab-lab-gpu", long).unwrap();
    app.press("id:device-tab-lab-gpu").unwrap();
    app.wait_until("lab-gpu's connection ended", long, |s| {
        !s.matches("text:Connecting…").unwrap_or(true)
            && !s
                .matches("text:Connect to lab-gpu to use this page.")
                .unwrap_or(true)
    })
    .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));

    // ---- Connect to Server says why it couldn't connect ----
    app.press("id:connect-server").unwrap();
    app.wait_for_within("id:server-field", long).unwrap();
    app.type_text("id:server-field", "lab-two").unwrap();
    app.press("id:server-connect").unwrap();
    app.wait_for_within("id:server-problem", long)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.wait_for_within("id:server-connect >> text:Connect", long)
        .unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("id:server-field", long).unwrap();

    // ---- A folder clicked in Sandhill's chooser lists its files ----
    app.press("id:open-chooser").unwrap();
    app.wait_for_within("id:chooser-data", long)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));
    app.press("id:chooser-data").unwrap();
    app.wait_for_within("text:counts.tsv", long)
        .unwrap_or_else(|err| panic!("{err}\n{:?}", app.screen().texts()));

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
