//! A server whose ty arrives damaged (Juanjose, 2026-12-06, Q707), on nsh's
//! headless driver. The app connects to the saved server "lab" through a
//! stand-in `ssh` that runs each command in a fake home here, as sshd would.
//! sandhilld is installed from the app's builds; ty is listed for download
//! and arrives with a checksum that doesn't match. It is thrown away and
//! never reaches the server, the connection opens, and the server's page in
//! Settings says what it works without and why. A later Connect that
//! downloads ty cleanly installs it, and the line goes.
//!
//! Skips (with a message) when sandhilld isn't built. A file of its own,
//! so its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::io::{BufRead as _, Write as _};
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{DAEMON_PATH, TY_PATH};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

/// The saved server.
const SERVER: &str = "lab";

/// What the server's page says while it works without ty.
const MISSING: &str = "Connected. ty couldn't be downloaded (it arrived damaged), so Python's language server is off here until you reconnect.";

/// This Mac's builds are the "server's", as the stand-in runs here.
const TRIPLE: &str = "aarch64-apple-darwin";

/// What the probe, install and attach scripts run on the server.
const TOOLS: &[&str] = &[
    "sh",
    "env",
    "uname",
    "timeout",
    "sed",
    "head",
    "sha256sum",
    "shasum",
    "mkdir",
    "cat",
    "chmod",
    "mv",
    "ln",
    "rm",
    "rmdir",
    "id",
    "date",
    "sleep",
];

/// A stand-in `ssh` that skips its options and the destination, then runs
/// the command with `/bin/sh` in `home`, with only `TOOLS` on its PATH.
fn fake_ssh(home: &Path) -> PathBuf {
    let ssh = home.join("fake-ssh");
    std::fs::write(
        &ssh,
        format!(
            "#!/bin/sh\n\
             while [ \"$1\" != \"--\" ]; do shift; done\n\
             shift 2\n\
             cd '{home}' || exit 1\n\
             PATH='{home}/tools'\n\
             exec env -u XDG_STATE_HOME -u SANDHILL_STATE_DIR -u SANDHILL_SOCKET HOME='{home}' SHELL=/bin/sh /bin/sh -c \"$*\"\n",
            home = home.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let tools = home.join("tools");
    std::fs::create_dir(&tools).unwrap();
    let path = std::env::var_os("PATH").unwrap_or_default();
    for tool in TOOLS {
        if let Some(found) = std::env::split_paths(&path)
            .map(|dir| dir.join(tool))
            .find(|p| {
                p.metadata()
                    .is_ok_and(|m| m.is_file() && m.mode() & 0o111 != 0)
            })
        {
            std::os::unix::fs::symlink(found, tools.join(tool)).unwrap();
        }
    }
    ssh
}

/// Serves `body` at `/download/<name>` on this computer; anything else is
/// not found.
fn release(name: String, body: Vec<u8>) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/download", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
            let path = line.split_whitespace().nth(1).unwrap_or("").to_string();
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).is_ok_and(|n| n > 2) {
                    continue;
                }
                break;
            }
            let _ = if path == format!("/download/{name}") {
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .and_then(|()| stream.write_all(&body))
            } else {
                stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
            };
        }
    });
    url
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn sha256(path: &Path) -> String {
    let out = Command::new("/usr/bin/shasum")
        .args(["-a", "256"])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .unwrap()
        .to_string()
}

#[test]
fn a_damaged_ty_is_named_on_the_servers_page_until_a_clean_connect() {
    let Some(exe) = support::sandhilld() else {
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
        serde_json::json!({"environmentSetupDeferred": true}).to_string(),
    )
    .unwrap();
    std::fs::write(
        app_dir.join("servers.json"),
        serde_json::json!([SERVER]).to_string(),
    )
    .unwrap();

    // The server: a short home here, so its daemon's socket path stays
    // under the platform limit.
    let server = common::tempdir_in(Path::new("/tmp")).unwrap();
    let ssh = fake_ssh(server.path());

    // The app's builds: sandhilld inside, ty listed for download.
    let builds = root.join("builds");
    std::fs::create_dir_all(&builds).unwrap();
    let stripped = Command::new("strip")
        .args(["-S", "-x", "-o"])
        .arg(builds.join(format!("sandhilld-{TRIPLE}")))
        .arg(&exe)
        .output()
        .unwrap();
    assert!(stripped.status.success(), "strip failed");
    let ty_name = format!("ty-{TRIPLE}");
    let ty = b"#!/bin/sh\n# a stand-in for ty\n".to_vec();
    let packed = gzip(&ty);
    let url = release(format!("{ty_name}.gz"), packed.clone());
    let ty_file = root.join("ty");
    std::fs::write(&ty_file, &ty).unwrap();
    let list = |sha256: &str| {
        std::fs::write(
            builds.join("downloads.json"),
            serde_json::json!({
                "version": 1, "release": "v9", "url": url,
                "page": "https://github.com/vascbio/sandhill/releases/tag/v9",
                "files": [{
                    "name": ty_name, "sha256": sha256, "bytes": ty.len(),
                    "packed_bytes": packed.len(),
                }],
            })
            .to_string(),
        )
        .unwrap();
    };
    list(&"0".repeat(64));

    let mut serve = support::start_daemon(
        support::daemon_command(&exe, &state)
            .env("HOME", &home)
            .envs(common::daemon_env(dir.path(), false))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &socket,
    );
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&dir, &exe, &state, false);
        std::env::set_var("SANDHILL_SSH", &ssh);
        std::env::set_var("SANDHILL_DAEMON_BUILDS", &builds);
        std::env::remove_var("SANDHILL_APPEARANCE");
        std::env::set_var("SANDHILL_GLASS", "1");
    }
    sandhill::init().unwrap();

    let mut app = Headless::start(support::app_config(1400.0, 900.0)).unwrap();
    let long = Duration::from_secs(60);
    // Installing sandhilld over the stand-in takes a while.
    let install = Duration::from_secs(240);

    // Settings → lab: connected, and what it works without.
    app.wait_for_within("id:start-page", long).unwrap();
    app.press("id:main-menu").unwrap();
    app.wait_for_within("id:mm-welcome >> text:Settings…", long)
        .unwrap();
    app.press("id:mm-welcome").unwrap();
    app.wait_for_within(&format!("id:device-{SERVER}"), long)
        .unwrap();
    app.press(&format!("id:device-{SERVER}")).unwrap();
    app.wait_for_within(&format!("text:{MISSING}"), install)
        .unwrap();
    assert!(app.screen().matches("id:device-missing").unwrap());
    app.wait_for_within("text:/^Connected · /", long).unwrap();
    // The damaged ty was thrown away: sandhilld is on the server, ty isn't,
    // and nothing of it was kept here.
    assert!(server.path().join(DAEMON_PATH).is_file());
    assert!(
        !server.path().join(TY_PATH).exists(),
        "a damaged ty reached the server"
    );
    let kept = home.join(".sandhill/cache/servers/v9").join(&ty_name);
    assert!(!kept.exists(), "a damaged ty was kept on this computer");

    // ty listed as it arrives: Disconnect, Connect, and the line goes.
    list(&sha256(&ty_file));
    app.press("id:host-connection").unwrap();
    app.wait_for_within("id:host-connection >> text:Connect", long)
        .unwrap();
    app.press("id:host-connection").unwrap();
    app.wait_for_within("text:/^Connected · /", install)
        .unwrap();
    app.wait_for_gone("id:device-missing", long).unwrap();
    assert_eq!(std::fs::read(server.path().join(TY_PATH)).unwrap(), ty);

    drop(app);
    let _ = serve.kill();
    let _ = serve.wait();
}
