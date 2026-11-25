//! What the screen tests share beyond `crates/daemon/tests/common`. Each
//! test uses what it needs.
#![allow(dead_code)]

use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::Child;
use std::time::{Duration, Instant};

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
