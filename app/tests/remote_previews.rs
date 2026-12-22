//! The app must use a different port for files served over SSH. The
//! stand-in runs the real daemon here, where its port would also be reachable
//! directly, so check the port as well as the returned files.

#![cfg(target_os = "macos")]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::time::Duration;

use sandhill::daemon::{Daemon, init_runtime, runtime};
use sandhill_link::Target;
use sandhill_proto::{Call, DAEMON_PATH, PageUrl};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[test]
fn remote_file_previews_follow_the_ssh_connection() {
    let exe = std::env::var_os("SANDHILL_DAEMON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/debug/sandhilld")
        });
    if !exe.is_file() {
        eprintln!("skipping: build sandhilld first (cargo build -p sandhill-daemon)");
        return;
    }
    let root = tempfile::tempdir_in("/tmp").unwrap();
    let home = root.path().join("home");
    let state = root.path().join("state");
    let installed = home.join(DAEMON_PATH);
    fs::create_dir_all(installed.parent().unwrap()).unwrap();
    if fs::hard_link(&exe, &installed).is_err() {
        fs::copy(&exe, &installed).unwrap();
    }
    let ssh = root.path().join("ssh");
    fs::write(
        &ssh,
        format!(
            "#!/bin/sh\n\
             while [ \"$#\" -gt 0 ] && [ \"$1\" != -- ]; do shift; done\n\
             shift 2 || exit 1\n\
             exec /usr/bin/env -i HOME='{home}' SANDHILL_STATE_DIR='{state}' \
             PATH=/usr/bin:/bin SHELL=/bin/sh SANDHILL_TEST_KERNEL_ROOT='{root}' \
             SANDHILL_TEST_DEFAULT_KERNEL=0 /bin/sh -c \"$*\"\n",
            home = home.display(),
            state = state.display(),
            root = root.path().display(),
        ),
    )
    .unwrap();
    fs::set_permissions(&ssh, fs::Permissions::from_mode(0o700)).unwrap();
    // SAFETY: this test is the only reader of the app's settings and
    // connection overrides in its process, and its runtime is not up yet.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("SANDHILL_SSH", &ssh);
        std::env::set_var("SANDHILL_DAEMON_BUILDS", root.path().join("unused-builds"));
    }
    let dir = root.path().join("report with spaces");
    fs::create_dir_all(dir.join("assets")).unwrap();
    let html = br#"<img src="assets/picture.png"><script src="assets/report.js"></script>"#;
    let picture = sandhill::media::rasterize_svg_bytes(
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="3" height="2">
              <rect width="3" height="2" fill="teal"/>
            </svg>"#,
    )
    .unwrap();
    let script = b"document.title = 'Remote report';";
    fs::write(dir.join("report.html"), html).unwrap();
    fs::write(dir.join("assets/picture.png"), &picture).unwrap();
    fs::write(dir.join("assets/report.js"), script).unwrap();
    let report = dir.join("report.html").to_string_lossy().into_owned();
    let png = dir
        .join("assets/picture.png")
        .to_string_lossy()
        .into_owned();

    init_runtime().unwrap();
    runtime().block_on(async {
        let mut serve = tokio::process::Command::new(&installed)
            .arg("serve")
            .env_clear()
            .env("HOME", &home)
            .env("SANDHILL_STATE_DIR", &state)
            .env("PATH", "/usr/bin:/bin")
            .env("SANDHILL_TEST_KERNEL_ROOT", root.path())
            .env("SANDHILL_TEST_DEFAULT_KERNEL", "0")
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(10), async {
            while tokio::net::UnixStream::connect(state.join("sandhilld.sock"))
                .await
                .is_err()
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("test daemon did not start");

        let (daemon, _streams) = Daemon::connect(Target::parse("preview-test").unwrap())
            .await
            .unwrap();
        let raw: PageUrl = daemon
            .call(Call::ServePage {
                path: report.clone(),
            })
            .await
            .unwrap();
        let (page, preview) =
            tokio::try_join!(daemon.serve_file(report), daemon.serve_file(png.clone())).unwrap();
        assert_ne!(page.port, raw.port);
        assert_eq!(page.port, preview.port);
        assert_eq!(page.path, raw.path);
        let folder = page.path.rsplit_once('/').unwrap().0;
        for (path, expected) in [
            (page.path.clone(), html.as_slice()),
            (format!("{folder}/assets/picture.png"), picture.as_slice()),
            (format!("{folder}/assets/report.js"), script.as_slice()),
        ] {
            let mut stream = TcpStream::connect(("127.0.0.1", page.port)).await.unwrap();
            stream
                .write_all(
                    format!(
                        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
                        page.port
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
            let mut response = Vec::new();
            tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut response))
                .await
                .unwrap()
                .unwrap();
            assert!(response.starts_with(b"HTTP/1.1 200 OK"), "{path}");
            assert!(response.ends_with(expected), "{path}");
        }
        let cached = sandhill::media::load(&daemon, png).await.unwrap();
        assert_eq!(fs::read(cached.path()).unwrap(), picture);
        daemon.stop_confirmed().await.unwrap();
        assert!(serve.wait().await.unwrap().success());
        tokio::time::timeout(Duration::from_secs(2), async {
            while TcpStream::connect(("127.0.0.1", page.port)).await.is_ok() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the Mac listener outlived the SSH connection");
    });
}
