//! Presses on the message box's row of pills (the model pill, Stop and
//! Send) land while a conversation's reports stream in a few milliseconds
//! apart: the row keeps its parts and only what they show follows the
//! reports. Before, every report and every key typed made the row again,
//! and a press that reached a pill just replaced was lost (the full test
//! run lost a press on Send that way). Against a fresh home, an isolated
//! daemon and a Codex stand-in; it never contacts a provider.

#![cfg(target_os = "macos")]

use std::{
    os::unix::fs::PermissionsExt as _,
    path::PathBuf,
    process::{Command, Stdio},
    time::Duration,
};

use nsh_core::{
    element::Root,
    geometry::{px, size},
    platform::Os,
};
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

fn python() -> Option<PathBuf> {
    let result = Command::new("python3")
        .args(["-c", "import sys; print(sys.executable)"])
        .output()
        .ok()?;
    result
        .status
        .success()
        .then(|| PathBuf::from(String::from_utf8_lossy(&result.stdout).trim()))
}

fn config<C: nsh_core::element::Component>() -> EngineConfig
where
    C::Props: Default,
{
    let mut config = EngineConfig::new(Root::of::<C>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1650.0), px(962.0));
    config
}

#[test]
fn presses_land_while_reports_stream_in() {
    let (Some(exe), Some(python)) = (sandhilld(), python()) else {
        eprintln!("skipping: build sandhilld and install Python first");
        return;
    };
    let temp = common::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    let project = root.join("project");
    let state = root.join("state");
    let socket = state.join("sandhilld.sock");
    let bin = root.join("bin");
    for folder in [&home, &project, &bin, &project.join(".sandhill")] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let codex = bin.join("codex");
    std::fs::write(
        &codex,
        format!(
            "#!{}\n{}",
            python.display(),
            include_str!("fixtures/fake-codex.py")
        ),
    )
    .unwrap();
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o700)).unwrap();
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
    let mut serve = Command::new(&exe)
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", &home)
        .env("PATH", search)
        .env("CODEX_HOME", home.join("codex"))
        .env("CLAUDE_CONFIG_DIR", home.join("claude"))
        .env_remove("OPENAI_API_KEY")
        .env_remove("ANTHROPIC_API_KEY")
        .stdin(Stdio::null())
        .stderr(log)
        .spawn()
        .unwrap();
    support::wait_for_daemon(&socket, &mut serve);
    // This is the only test in its process.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("SANDHILL_DAEMON", &exe);
        std::env::set_var("SANDHILL_SOCKET", &socket);
        std::env::set_var("SANDHILL_STATE_DIR", &state);
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
    }
    support::settings_already_asked(&home, &project);
    sandhill::init().unwrap();

    let mut app = Headless::start(config::<sandhill::App>()).unwrap();
    let wait = Duration::from_secs(45);
    // A press that lands shows within this; a lost one never does.
    let soon = Duration::from_secs(4);
    app.wait_for_within("text:File → Open Folder… (⌘O) to open a project.", wait)
        .unwrap();
    app.on_pick_paths(vec![project.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_within("id:agent-composer", wait).unwrap();

    // A turn that runs while Codex's reports stream in.
    app.type_text("id:agent-composer", "Stream reports")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("label:Stop", wait).unwrap();
    app.wait_for_within("id:agent-context", wait).unwrap();

    // The row keeps its parts while the reports move the ring: each pill
    // is the same view, showing what changed.
    let pills = [
        "id:agent-add",
        "id:agent-mode",
        "id:agent-code-target",
        "id:agent-context",
        "id:agent-model",
        "id:agent-send",
    ];
    let views = |app: &Headless| pills.map(|pill| app.screen().id(pill).unwrap());
    let before = views(&app);
    for tens in ["2", "3"] {
        app.wait_for_within(&format!("id:agent-context >> text:/^{tens}[0-9]%$/"), wait)
            .unwrap();
        assert_eq!(
            views(&app),
            before,
            "the row of pills was made again while the ring reached {tens}0%"
        );
    }

    // Each press on the model pill opens or closes its popup.
    for round in 0..5 {
        app.press("id:agent-model").unwrap();
        app.wait_for_within("id:model-picker", soon)
            .unwrap_or_else(|err| panic!("round {round}: the press to open was lost: {err}"));
        app.press("id:agent-model").unwrap();
        app.wait_for_gone("id:model-picker", soon)
            .unwrap_or_else(|err| panic!("round {round}: the press to close was lost: {err}"));
    }

    // Stop stops the turn, and turns back into Send in place; the reports
    // go on.
    let stop = app.screen().id("id:agent-send").unwrap();
    app.press("id:agent-send").unwrap();
    app.wait_for_within("label:Send", soon)
        .unwrap_or_else(|err| panic!("the press on Stop was lost: {err}"));
    assert_eq!(
        app.screen().id("id:agent-send").unwrap(),
        stop,
        "Stop was made again as Send"
    );

    // Send sends what was just typed, each time; typing doesn't make the
    // row again either.
    for (n, words) in ["Say hello", "Say hello again", "One more"]
        .iter()
        .enumerate()
    {
        let send = app.screen().id("id:agent-send").unwrap();
        app.type_text("id:agent-composer", words).unwrap();
        assert_eq!(
            app.screen().id("id:agent-send").unwrap(),
            send,
            "typing {words:?} made Send again"
        );
        app.press("id:agent-send").unwrap();
        app.wait_until(&format!("reply {}", n + 1), wait, |s| {
            s.count("text:Local agent reply.") == Ok(n + 1)
        })
        .unwrap_or_else(|err| panic!("the press on Send for {words:?} was lost: {err}"));
    }

    // The reports stop.
    app.type_text("id:agent-composer", "Stop streaming")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("text:Quiet now.", wait).unwrap();

    drop(app);
    support::stop_app_daemons(&state);
    let _ = serve.kill();
    let _ = serve.wait();
}
