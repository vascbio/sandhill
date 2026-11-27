//! What the screen tests share beyond `crates/daemon/tests/common`. Each
//! test uses what it needs.
#![allow(dead_code)]

pub mod recovery;

use std::ffi::OsStr;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Output, Stdio};
use std::time::{Duration, Instant};

/// Runs an interpreter probe with the same home as the test daemon.
pub fn interpreter_probe(program: impl AsRef<OsStr>, args: &[&str], home: &Path) -> Option<Output> {
    let mut command = tokio::process::Command::new(program);
    command
        .args(args)
        .env("HOME", home)
        .current_dir(home)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        match tokio::time::timeout(Duration::from_secs(15), command.output()).await {
            Ok(output) => output.ok(),
            Err(_) => panic!("interpreter probe timed out: {command:?}"),
        }
    })
}

/// Gives the daemon a `python3` kernel backed by the exact Python we probe.
/// The daemon gets `home/jupyter` as JUPYTER_PATH, ahead of other registrations.
pub fn python_kernel(home: &Path) -> Option<PathBuf> {
    let output = interpreter_probe(
        "python3",
        &["-c", "import ipykernel, sys; print(sys.executable)"],
        home,
    )?;
    if !output.status.success() {
        return None;
    }
    let python = PathBuf::from(std::str::from_utf8(&output.stdout).unwrap().trim());
    assert!(python.is_absolute());
    let kernel = home.join("jupyter/kernels/python3");
    std::fs::create_dir_all(&kernel).unwrap();
    std::fs::write(
        kernel.join("kernel.json"),
        serde_json::json!({
            "argv": [python, "-m", "ipykernel_launcher", "-f", "{connection_file}"],
            "display_name": "Test Python",
            "language": "python"
        })
        .to_string(),
    )
    .unwrap();
    Some(python)
}

pub fn python_has_pandas(python: &Path, home: &Path) -> bool {
    interpreter_probe(python, &["-c", "import pandas"], home)
        .is_some_and(|output| output.status.success())
}

/// Waits until the test's own daemon (`serve`) accepts connections on
/// `socket`, for up to a minute, and fails if it ends first.
///
/// The app connects through `sandhilld attach --start`, which starts a
/// daemon of its own when the socket doesn't answer. A wait that gave up
/// early (5 s for the socket file to appear, as these tests had) let a
/// slow first start of a freshly built daemon race the app's: two daemons
/// on one state folder, the app's with the test's process HOME, and left
/// running after the test (2026-11-25).
pub fn wait_for_daemon(socket: &Path, serve: &mut Child) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(60) {
        if UnixStream::connect(socket).is_ok() {
            return;
        }
        if let Ok(Some(status)) = serve.try_wait() {
            panic!("the test daemon ended before it listened: {status}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!(
        "the test daemon didn't listen on {} within a minute",
        socket.display()
    );
}

/// Records in the test's `home` that "Which R and Python should … use?"
/// was already offered for `project`, so it doesn't come up mid-test.
///
/// The app offers that card once per project, after the daemon has listed
/// the kernels. How long that takes varies (a daemon on this Mac's real
/// home asks each environment's R or Python its version), so the card
/// came up at different moments: over the Files pane as a test pressed a
/// notebook (editor.rs:108), or over what files.rs and agents.rs pressed
/// next. Tests about the card itself (guided.rs) don't call this.
pub fn settings_already_asked(home: &Path, project: &Path) {
    let app = home
        .canonicalize()
        .unwrap_or_else(|_| home.to_path_buf())
        .join(sandhill_proto::APP_PATH);
    std::fs::create_dir_all(&app).unwrap();
    let file = app.join("gpui.json");
    let mut settings: serde_json::Value = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    // As given and as the daemon reports it (/var is /private/var).
    let mut asked = vec![project.display().to_string()];
    if let Ok(real) = project.canonicalize() {
        asked.push(real.display().to_string());
    }
    settings["settingsAsked"] = serde_json::json!(asked);
    std::fs::write(&file, settings.to_string()).unwrap();
}

pub fn large_code_setting(home: &Path) {
    let app = home.join(sandhill_proto::APP_PATH);
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(
        app.join("gpui.json"),
        // `version: 2`: sizes chosen after the default became 14, kept.
        r#"{"fonts":{"interfaceSize":15,"codeSize":24,"code":"Menlo","version":2}}"#,
    )
    .unwrap();
}

pub fn code_span(screen: &nsh_testing::Screen, selector: &str, size: f32) {
    let style = screen.span_style(selector).unwrap();
    assert_eq!(style.font_size, nsh_core::geometry::px(size), "{selector}");
    assert_eq!(
        style.font_family,
        Some(nsh_core::FontFamily::new("Menlo")),
        "{selector}"
    );
}

/// Ends what the app started on the test's daemon, before the test stops
/// its own: the app's `sandhilld attach --start` helpers (children of this
/// test process; their command line names no test folder, as the socket
/// comes through SANDHILL_SOCKET, so `common::tempdir` misses them) and
/// any daemon on `state`. An attach still starting when the test's daemon
/// stopped used to start a replacement on the test's state folder, left
/// running after the test (three in twelve full runs, all from
/// headless.rs, whose last project closing brings Welcome back).
pub fn stop_app_daemons(state: &Path) {
    let own = std::process::id().to_string();
    let state = state.display().to_string();
    for _ in 0..3 {
        let Ok(listed) = std::process::Command::new("ps")
            .args(["-axo", "pid=,ppid=,command="])
            .output()
        else {
            return;
        };
        let mut found = false;
        for line in String::from_utf8_lossy(&listed.stdout).lines() {
            let mut fields = line.split_whitespace();
            let (Some(pid), Some(ppid)) = (fields.next(), fields.next()) else {
                continue;
            };
            let command = fields.collect::<Vec<_>>().join(" ");
            let attach =
                ppid == own && command.contains("sandhilld") && command.contains(" attach ");
            let on_state = command.contains("sandhilld")
                && command.contains(&state)
                && command.contains("--started-by app");
            if (attach || on_state) && pid != own {
                found = true;
                let _ = std::process::Command::new("kill")
                    .args(["-9", pid])
                    .status();
            }
        }
        if !found {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}
