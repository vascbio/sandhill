//! Connecting to a "server" through a stand-in for ssh that runs commands
//! here, in a fake home directory, as sshd would run them in the user's
//! home. Everything else is real: the probe script, copying the build over
//! ssh's stdin, and `sandhilld attach --start --confirm-exit` starting a daemon there.

#[path = "../../daemon/tests/common/processes.rs"]
#[allow(dead_code)]
mod common;

use std::io::{BufRead as _, Write as _};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use sandhill_link::{Connection, Error, Helper, Missing, Options, Target, Why, connect};
use sandhill_proto::{
    ARK_PATH, DAEMON_PATH, INSTALL_PATH, OLD_DAEMON_LAYOUT, OLD_DAEMON_PATH, RUFF_PATH, STATE_PATH,
    TY_PATH,
};
use sha2::{Digest, Sha256};

fn this_triple() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "x86_64-unknown-linux-musl",
        ("linux", "aarch64") => "aarch64-unknown-linux-musl",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        other => panic!("no triple for {other:?}"),
    }
}

/// Ark's Linux builds link to glibc.
fn ark_triple() -> String {
    this_triple().replace("-musl", "-gnu")
}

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

struct Server {
    /// Short, so the daemon's socket path stays under the platform limit.
    home: common::TempDir,
    ssh: PathBuf,
}

impl Server {
    fn new() -> Server {
        Self::with_shell("/bin/sh")
    }

    fn with_shell(shell: &str) -> Server {
        let home = common::tempdir_in(Path::new("/tmp")).unwrap();
        let ssh = home.path().join("fake-ssh");
        let script = format!(
            "#!/bin/sh\n\
             # Skips ssh's options and the destination, then runs the command\n\
             # the way sshd does: with the user's shell, in their home.\n\
             while [ \"$1\" != \"--\" ]; do shift; done\n\
             shift 2\n\
             cd '{home}' || exit 1\n\
             PATH='{home}/rbin:{home}/tools'\n\
             exec env -u XDG_STATE_HOME -u SANDHILL_STATE_DIR -u SANDHILL_SOCKET HOME='{home}' SHELL='{shell}' SANDHILL_TEST_KERNEL_ROOT='{home}' '{shell}' -c \"$*\"\n",
            home = home.path().display()
        );
        std::fs::write(&ssh, script).unwrap();
        std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
        // The server's PATH has only the tools the scripts use, so whether it
        // has R is up to the test, not this machine.
        let tools = home.path().join("tools");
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
        Server { home, ssh }
    }

    fn installed(&self) -> PathBuf {
        self.home.path().join(DAEMON_PATH)
    }

    fn ark(&self) -> PathBuf {
        self.home.path().join(ARK_PATH)
    }

    /// Puts an `R` on the server's PATH.
    fn add_r(&self) {
        let r = self.home.path().join("rbin/R");
        std::fs::create_dir_all(r.parent().unwrap()).unwrap();
        std::fs::write(&r, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&r, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn options(&self, builds: Option<&Path>) -> Options {
        Options {
            builds: builds.map(Path::to_path_buf),
            ssh: Some(self.ssh.clone()),
            ..Options::default()
        }
    }

    async fn connect(
        &self,
        options: &Options,
        progress: &(dyn Fn(&str) + Send + Sync),
        action: &str,
    ) -> Connection {
        connect(&lab(), options, progress)
            .await
            .unwrap_or_else(|error| {
                let path = self.home.path().join(STATE_PATH).join("sandhilld.log");
                let log = match std::fs::read(&path) {
                    Ok(bytes) if bytes.is_empty() => "(empty)".to_owned(),
                    Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                    Err(err) => format!("(could not read the log: {err})"),
                };
                panic!("{action}: {error}\n{}:\n{log}", path.display());
            })
    }
}

/// Strip debug and local symbols from the test copy so the fake server has
/// less data to copy, hash at startup, and compress.
fn daemon_builds() -> Option<tempfile::TempDir> {
    let daemon = std::env::current_exe()
        .ok()?
        .ancestors()
        .skip(1)
        .map(|dir| dir.join("sandhilld"))
        .find(|path| path.is_file())?;
    let builds = tempfile::tempdir().unwrap();
    let stripped = std::process::Command::new("strip")
        .args(["-S", "-x", "-o"])
        .arg(bundled_daemon(&builds))
        .arg(daemon)
        .output()
        .expect("run strip on the test daemon");
    assert!(
        stripped.status.success(),
        "strip failed on the test daemon: {}",
        String::from_utf8_lossy(&stripped.stderr)
    );
    Some(builds)
}

fn bundled_daemon(builds: &tempfile::TempDir) -> PathBuf {
    builds.path().join(format!("sandhilld-{}", this_triple()))
}

fn lab() -> Target {
    Target::parse("me@lab").unwrap()
}

#[tokio::test]
async fn installs_the_daemon_on_a_new_server_then_reuses_it() {
    let Some(builds) = daemon_builds() else {
        eprintln!("skipping: sandhilld is not built (run `cargo test --workspace`)");
        return;
    };
    let server = Server::new();
    let options = server.options(Some(builds.path()));
    let said = Mutex::new(Vec::<String>::new());
    let progress = |note: &str| said.lock().unwrap().push(note.to_string());

    let connection = server.connect(&options, &progress, "connects").await;
    let ping = connection.client.ping().await.unwrap();
    assert_eq!(ping.home, server.home.path().display().to_string());
    assert_eq!(
        std::fs::read(server.installed()).unwrap(),
        std::fs::read(bundled_daemon(&builds)).unwrap()
    );
    assert_eq!(*said.lock().unwrap(), ["Installing sandhilld on me@lab…"]);
    drop(connection);

    // The second time, the server has this build already.
    said.lock().unwrap().clear();
    let connection = server.connect(&options, &progress, "connects again").await;
    connection.client.ping().await.unwrap();
    assert!(said.lock().unwrap().is_empty());
}

#[tokio::test]
async fn installs_ark_on_a_server_with_r() {
    let Some(builds) = daemon_builds() else {
        eprintln!("skipping: sandhilld is not built (run `cargo test --workspace`)");
        return;
    };
    let server = Server::new();
    let ark = "#!/bin/sh\n# a stand-in for Ark\n";
    std::fs::write(builds.path().join(format!("ark-{}", ark_triple())), ark).unwrap();
    let options = server.options(Some(builds.path()));
    let said = Mutex::new(Vec::<String>::new());
    let progress = |note: &str| said.lock().unwrap().push(note.to_string());

    // Without R there is no use for Ark.
    let connection = server.connect(&options, &progress, "connects").await;
    drop(connection);
    assert!(!server.ark().exists());
    assert_eq!(*said.lock().unwrap(), ["Installing sandhilld on me@lab…"]);

    server.add_r();
    said.lock().unwrap().clear();
    let connection = server.connect(&options, &progress, "connects").await;
    drop(connection);
    assert_eq!(std::fs::read_to_string(server.ark()).unwrap(), ark);
    assert_eq!(
        *said.lock().unwrap(),
        ["Installing the R kernel on me@lab…"]
    );

    // The second time, the server has this Ark already.
    said.lock().unwrap().clear();
    let connection = server.connect(&options, &progress, "connects").await;
    connection.client.ping().await.unwrap();
    assert!(said.lock().unwrap().is_empty());
}

#[tokio::test]
async fn installs_python_language_servers_without_r_and_reuses_matching_payloads() {
    let Some(builds) = daemon_builds() else {
        eprintln!("skipping: sandhilld is not built (run `cargo test --workspace`)");
        return;
    };
    let server = Server::new();
    let bytes = b"#!/bin/sh\n# bundled language server\n";
    for name in ["ty", "ruff"] {
        std::fs::write(
            builds.path().join(format!("{name}-{}", this_triple())),
            bytes,
        )
        .unwrap();
    }
    let options = server.options(Some(builds.path()));
    let said = Mutex::new(Vec::<String>::new());
    let progress = |note: &str| said.lock().unwrap().push(note.to_string());
    let connection = server.connect(&options, &progress, "connects").await;
    connection.client.ping().await.unwrap();
    drop(connection);
    for (name, target) in [("ty", TY_PATH), ("ruff", RUFF_PATH)] {
        assert_eq!(
            std::fs::read(server.home.path().join(target)).unwrap(),
            bytes
        );
        let manifest = std::fs::read_to_string(
            server
                .home
                .path()
                .join(INSTALL_PATH)
                .join(format!("{name}.json")),
        )
        .unwrap();
        assert_eq!(
            manifest.trim(),
            format!(
                "{{\"version\":1,\"component\":\"{name}\",\"path\":\"{target}\",\"sha256\":\"{}\"}}",
                sandhill_proto::hex(&Sha256::digest(bytes))
            )
        );
    }
    assert_eq!(
        *said.lock().unwrap(),
        [
            "Installing sandhilld on me@lab…",
            "Installing ty on me@lab…",
            "Installing ruff on me@lab…",
        ]
    );
    said.lock().unwrap().clear();
    let connection = server.connect(&options, &progress, "reconnects").await;
    connection.client.ping().await.unwrap();
    assert!(said.lock().unwrap().is_empty());
}

#[tokio::test]
async fn replaces_another_build() {
    let Some(builds) = daemon_builds() else {
        eprintln!("skipping: sandhilld is not built (run `cargo test --workspace`)");
        return;
    };
    let server = Server::new();
    std::fs::create_dir_all(server.installed().parent().unwrap()).unwrap();
    std::fs::write(
        server.installed(),
        "#!/bin/sh\necho old build >&2\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(server.installed(), std::fs::Permissions::from_mode(0o755)).unwrap();
    // Replacing a prior build is allowed only when its ownership record
    // matches the exact bytes installed on this mock device.
    let checksum = sandhill_proto::hex(&Sha256::digest(std::fs::read(server.installed()).unwrap()));
    let manifest = server.home.path().join(INSTALL_PATH).join("sandhilld.json");
    std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    std::fs::write(
        manifest,
        format!(
            "{{\"version\":1,\"component\":\"sandhilld\",\"path\":\"{DAEMON_PATH}\",\"sha256\":\"{checksum}\"}}"
        ),
    )
    .unwrap();

    let connection = server
        .connect(
            &server.options(Some(builds.path())),
            &|_| {},
            "connects after replacing another build",
        )
        .await;
    connection.client.ping().await.unwrap();
    assert_eq!(
        std::fs::read(server.installed()).unwrap(),
        std::fs::read(bundled_daemon(&builds)).unwrap()
    );
}

#[tokio::test]
async fn removes_only_the_earlier_daemon_with_a_matching_record_after_the_new_one_answers() {
    let Some(builds) = daemon_builds() else {
        eprintln!("skipping: sandhilld is not built (run `cargo test --workspace`)");
        return;
    };
    for mode in ["owned", "modified", "no-record"] {
        let server = Server::new();
        let home = server.home.path();
        let old = home.join(OLD_DAEMON_PATH);
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        let installed = b"#!/bin/sh\n# old daemon\n";
        std::fs::write(&old, installed).unwrap();
        std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o755)).unwrap();
        let old_install = OLD_DAEMON_LAYOUT
            .iter()
            .find(|(_, new)| *new == INSTALL_PATH)
            .unwrap()
            .0;
        let record = home.join(old_install).join("sandhilld.json");
        if mode != "no-record" {
            std::fs::create_dir_all(record.parent().unwrap()).unwrap();
            let checksum = sandhill_proto::hex(&Sha256::digest(installed));
            std::fs::write(&record, format!(
                "{{\"version\":1,\"component\":\"sandhilld\",\"path\":\"{OLD_DAEMON_PATH}\",\"sha256\":\"{checksum}\"}}\n"
            )).unwrap();
        }
        if mode == "modified" {
            std::fs::write(&old, b"user replacement").unwrap();
        }
        let notes = Mutex::new(Vec::new());
        let progress = |note: &str| notes.lock().unwrap().push(note.to_owned());
        let connection = server
            .connect(&server.options(Some(builds.path())), &progress, "connects")
            .await;
        connection.client.ping().await.unwrap();
        assert!(server.installed().exists());
        assert!(home.join(INSTALL_PATH).join("sandhilld.json").exists());
        assert_eq!(old.exists(), mode != "owned");
        assert_eq!(record.exists(), mode == "modified");
        assert_eq!(
            notes
                .lock()
                .unwrap()
                .iter()
                .any(|note| note.contains("left in place")),
            mode != "owned"
        );
    }
}

#[tokio::test]
async fn upgrades_pre_manifest_daemon_and_ark_and_reports_preserved_originals() {
    let Some(builds) = daemon_builds() else {
        eprintln!("skipping: sandhilld is not built (run `cargo test --workspace`)");
        return;
    };
    let server = Server::new();
    server.add_r();
    let legacy_daemon = b"#!/bin/sh\necho legacy daemon >&2\nexit 1\n";
    let legacy_ark = b"#!/bin/sh\n# legacy R kernel\n";
    std::fs::create_dir_all(server.installed().parent().unwrap()).unwrap();
    std::fs::create_dir_all(server.ark().parent().unwrap()).unwrap();
    std::fs::write(server.installed(), legacy_daemon).unwrap();
    std::fs::write(server.ark(), legacy_ark).unwrap();
    std::fs::set_permissions(server.installed(), std::fs::Permissions::from_mode(0o755)).unwrap();
    let ark = b"#!/bin/sh\n# current R kernel\n";
    std::fs::write(builds.path().join(format!("ark-{}", ark_triple())), ark).unwrap();
    let options = server.options(Some(builds.path()));
    let said = Mutex::new(Vec::<String>::new());
    let progress = |note: &str| said.lock().unwrap().push(note.to_string());

    let connection = server
        .connect(
            &options,
            &progress,
            "connects after preserving pre-manifest installs",
        )
        .await;
    connection.client.ping().await.unwrap();
    let daemon_backup = server.home.path().join(format!(
        "{DAEMON_PATH}.legacy-sha256-{}",
        sandhill_proto::hex(&Sha256::digest(legacy_daemon))
    ));
    let ark_backup = server.home.path().join(format!(
        "{ARK_PATH}.legacy-sha256-{}",
        sandhill_proto::hex(&Sha256::digest(legacy_ark))
    ));
    assert_eq!(std::fs::read(&daemon_backup).unwrap(), legacy_daemon);
    assert_eq!(std::fs::read(&ark_backup).unwrap(), legacy_ark);
    let current_daemon = std::fs::read(bundled_daemon(&builds)).unwrap();
    assert_eq!(std::fs::read(server.installed()).unwrap(), current_daemon);
    assert_eq!(std::fs::read(server.ark()).unwrap(), ark);
    assert_eq!(
        *said.lock().unwrap(),
        [
            "Installing sandhilld on me@lab…".to_string(),
            format!(
                "Preserved previous sandhilld on me@lab at {}",
                daemon_backup.display()
            ),
            "Installing the R kernel on me@lab…".to_string(),
            format!(
                "Preserved previous ark on me@lab at {}",
                ark_backup.display()
            ),
        ]
    );
    for (component, target, bytes) in [
        ("sandhilld", DAEMON_PATH, current_daemon.as_slice()),
        ("ark", ARK_PATH, ark.as_slice()),
    ] {
        assert_eq!(
            std::fs::read_to_string(
                server
                    .home
                    .path()
                    .join(INSTALL_PATH)
                    .join(format!("{component}.json"))
            )
            .unwrap()
            .trim(),
            format!(
                "{{\"version\":1,\"component\":\"{component}\",\"path\":\"{target}\",\"sha256\":\"{}\"}}",
                sandhill_proto::hex(&Sha256::digest(bytes))
            )
        );
    }
    drop(connection);

    said.lock().unwrap().clear();
    let connection = server
        .connect(&options, &progress, "reuses the newly owned builds")
        .await;
    connection.client.ping().await.unwrap();
    assert!(said.lock().unwrap().is_empty());
    assert_eq!(std::fs::read(daemon_backup).unwrap(), legacy_daemon);
    assert_eq!(std::fs::read(ark_backup).unwrap(), legacy_ark);
}

#[tokio::test]
async fn uses_what_the_server_has_when_the_app_has_no_build() {
    let Some(builds) = daemon_builds() else {
        eprintln!("skipping: sandhilld is not built (run `cargo test --workspace`)");
        return;
    };
    let server = Server::new();
    let options = server.options(None);
    let Err(Error::NoBuild { host, .. }) = connect(&lab(), &options, &|_| {}).await else {
        panic!("connected to a server without sandhilld");
    };
    assert_eq!(host, "me@lab");

    std::fs::create_dir_all(server.installed().parent().unwrap()).unwrap();
    std::fs::copy(bundled_daemon(&builds), server.installed()).unwrap();
    let connection = server.connect(&options, &|_| {}, "connects").await;
    connection.client.ping().await.unwrap();
}

fn write_daemon_fixture(program: &Path, protocol: u32) {
    std::fs::create_dir_all(program.parent().unwrap()).unwrap();
    std::fs::write(
        program,
        format!(
            "#!/bin/sh\n\
             [ \"$*\" = 'attach --start --confirm-exit' ] || exit 2\n\
             read -r request || exit 2\n\
             [ \"$request\" = '{{\"id\":1,\"method\":\"ping\"}}' ] || exit 2\n\
             printf '%s\\n' '{{\"type\":\"response\",\"id\":1,\"result\":{{\"protocol_version\":{protocol},\"daemon_version\":\"fixture\",\"build\":\"older\",\"home\":\"/TP53\"}}}}'\n\
             cat >/dev/null\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o755)).unwrap();
}

async fn installs_through(shell: &str) {
    if !Path::new(shell).is_file() {
        eprintln!("skipping: {shell} is unavailable");
        return;
    }
    let server = Server::with_shell(shell);
    let builds = tempfile::tempdir().unwrap();
    let bundled = bundled_daemon(&builds);
    write_daemon_fixture(&bundled, sandhill_proto::PROTOCOL_VERSION);

    let home = server.home.path();
    let old = home.join(OLD_DAEMON_PATH);
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    let old_bytes = b"#!/bin/sh\n# Older daemon\n";
    std::fs::write(&old, old_bytes).unwrap();
    let old_install = OLD_DAEMON_LAYOUT
        .iter()
        .find(|(_, new)| *new == INSTALL_PATH)
        .unwrap()
        .0;
    let record = home.join(old_install).join("sandhilld.json");
    std::fs::create_dir_all(record.parent().unwrap()).unwrap();
    let checksum = sandhill_proto::hex(&Sha256::digest(old_bytes));
    std::fs::write(&record, format!(
        "{{\"version\":1,\"component\":\"sandhilld\",\"path\":\"{OLD_DAEMON_PATH}\",\"sha256\":\"{checksum}\"}}\n"
    )).unwrap();

    let _connection = server
        .connect(&server.options(Some(builds.path())), &|_| {}, shell)
        .await;
    assert_eq!(
        std::fs::read(server.installed()).unwrap(),
        std::fs::read(bundled).unwrap()
    );
    assert!(
        !old.exists(),
        "{shell}: the owned older build was left behind"
    );
    assert!(
        !record.exists(),
        "{shell}: the older ownership record was left behind"
    );
}

#[tokio::test]
async fn installs_the_daemon_through_tcsh() {
    installs_through("/bin/tcsh").await;
}

#[tokio::test]
async fn installs_the_daemon_through_csh() {
    installs_through("/bin/csh").await;
}

#[tokio::test]
async fn a_manually_installed_daemon_can_connect_with_a_matching_protocol() {
    let server = Server::new();
    let program = server.installed();
    let options = server.options(None);
    write_daemon_fixture(&program, sandhill_proto::PROTOCOL_VERSION + 1);
    let Err(error) = connect(&lab(), &options, &|_| {}).await else {
        panic!("connected to the TP53 server with a newer protocol");
    };
    assert!(
        error.to_string().contains("Update this Sandhill app"),
        "{error}"
    );

    write_daemon_fixture(&program, sandhill_proto::PROTOCOL_VERSION);
    server
        .connect(&options, &|_| {}, "connects to the TP53 server")
        .await;
}

#[tokio::test]
async fn a_matching_build_must_answer_with_the_expected_protocol_version() {
    let server = Server::new();
    let builds = tempfile::tempdir().unwrap();
    let wrong = sandhill_proto::PROTOCOL_VERSION - 1;
    write_daemon_fixture(&server.installed(), wrong);
    std::fs::copy(server.installed(), bundled_daemon(&builds)).unwrap();
    let result = connect(&lab(), &server.options(Some(builds.path())), &|_| {}).await;
    let Err(error) = result else {
        panic!("connected to a daemon that answered with protocol version {wrong}");
    };
    let error = error.to_string();
    assert!(error.contains(&format!("daemon uses {wrong}")), "{error}");
    assert!(error.contains("Update Sandhill on the device"), "{error}");
}

#[tokio::test]
async fn an_unreadable_server_bridge_reports_permissions() {
    let server = Server::new();
    let program = server.installed();
    write_daemon_fixture(&program, sandhill_proto::PROTOCOL_VERSION);
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o111)).unwrap();
    match std::fs::File::open(&program) {
        Ok(_) => {
            eprintln!("skipping: this user can read an execute-only file");
            return;
        }
        Err(error) => assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied),
    }
    let Err(error) = connect(&lab(), &server.options(None), &|_| {}).await else {
        panic!("connected to the TP53 server with an unreadable bridge");
    };
    assert!(
        error.to_string().contains("Check its file permissions"),
        "{error}"
    );
}

/// A stand-in for a release page: serves `files` under `<url>/`, and
/// remembers what was asked for.
struct Release {
    url: String,
    asked: Arc<Mutex<Vec<String>>>,
}

fn release(files: Vec<(String, Vec<u8>)>) -> Release {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/download", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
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
            seen.lock().unwrap().push(path.clone());
            let found = files
                .iter()
                .find(|(name, _)| path == format!("/download/{name}"));
            let _ = match found {
                Some((_, body)) => write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .and_then(|()| stream.write_all(body)),
                None => stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                ),
            };
        }
    });
    Release { url, asked }
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

/// The release's small download leaves sandhilld and ty out and lists
/// them; the first server downloads them, and nothing that doesn't match
/// the list reaches a server or stays on this computer.
#[tokio::test]
async fn downloads_builds_the_app_leaves_out_once_and_checks_them() {
    let Some(source_builds) = daemon_builds() else {
        eprintln!("skipping: sandhilld is not built (run `cargo test --workspace`)");
        return;
    };
    let files = [
        (
            format!("sandhilld-{}", this_triple()),
            std::fs::read(bundled_daemon(&source_builds)).unwrap(),
        ),
        (
            format!("ty-{}", this_triple()),
            b"#!/bin/sh\n# a stand-in for ty\n".to_vec(),
        ),
    ];
    let packed: Vec<_> = files
        .iter()
        .map(|(name, bytes)| (format!("{name}.gz"), gzip(bytes)))
        .collect();
    let packed_sizes: Vec<_> = packed.iter().map(|(_, bytes)| bytes.len()).collect();
    let web = release(packed);
    let builds = tempfile::tempdir().unwrap();
    let list = |damaged: bool| {
        let listed: Vec<_> = files
            .iter()
            .zip(&packed_sizes)
            .map(|((name, bytes), packed_size)| {
                let sha256 = if damaged {
                    "0".repeat(64)
                } else {
                    sandhill_proto::hex(&Sha256::digest(bytes))
                };
                serde_json::json!({
                    "name": name, "sha256": sha256, "bytes": bytes.len(),
                    "packed_bytes": packed_size,
                })
            })
            .collect();
        let list = serde_json::json!({
            "version": 1, "release": "v9", "url": web.url,
            "page": "https://github.com/vascbio/sandhill/releases/tag/v9",
            "files": listed,
        });
        std::fs::write(builds.path().join("downloads.json"), list.to_string()).unwrap();
    };
    list(false);
    let downloads = tempfile::tempdir().unwrap();
    let server = Server::new();
    let options = Options {
        downloads: Some(downloads.path().into()),
        ..server.options(Some(builds.path()))
    };
    let said = Mutex::new(Vec::<String>::new());
    let progress = |note: &str| said.lock().unwrap().push(note.to_string());

    let connection = server.connect(&options, &progress, "connects").await;
    connection.client.ping().await.unwrap();
    drop(connection);
    {
        let said = said.lock().unwrap();
        assert!(
            said[0].starts_with("Downloading Sandhill's files for "),
            "{said:?}"
        );
        assert!(said.contains(&"Installing sandhilld on me@lab…".to_string()));
        assert!(said.contains(&"Installing ty on me@lab…".to_string()));
    }
    assert_eq!(std::fs::read(server.installed()).unwrap(), files[0].1);
    assert_eq!(
        std::fs::read(server.home.path().join(TY_PATH)).unwrap(),
        files[1].1
    );
    assert_eq!(
        *web.asked.lock().unwrap(),
        files
            .iter()
            .map(|(name, _)| format!("/download/{name}.gz"))
            .collect::<Vec<_>>()
    );
    for (name, bytes) in &files {
        assert_eq!(
            &std::fs::read(downloads.path().join("v9").join(name)).unwrap(),
            bytes
        );
    }

    // The server has them now: nothing is downloaded or installed.
    said.lock().unwrap().clear();
    web.asked.lock().unwrap().clear();
    let connection = server.connect(&options, &progress, "connects again").await;
    connection.client.ping().await.unwrap();
    assert!(said.lock().unwrap().is_empty());
    assert!(web.asked.lock().unwrap().is_empty());

    // What arrives doesn't match the list: refused, and nothing is kept.
    list(true);
    let other = Server::new();
    let fresh = tempfile::tempdir().unwrap();
    let options = Options {
        downloads: Some(fresh.path().into()),
        ..other.options(Some(builds.path()))
    };
    let Err(err) = connect(&lab(), &options, &|_| {}).await else {
        panic!("installed a download that doesn't match the list");
    };
    let err = err.to_string();
    assert!(
        err.starts_with("Sandhill couldn't download its files for "),
        "{err}"
    );
    assert!(err.contains("damaged"), "{err}");
    assert!(err.ends_with("releases/tag/v9"), "{err}");
    assert!(!other.installed().exists());
    assert_eq!(
        std::fs::read_dir(fresh.path().join("v9")).unwrap().count(),
        0
    );
}

/// A program on a server only ever comes from a checked download, and one
/// that couldn't be checked is named (Juanjose, 2026-12-06, Q707; property
/// tests plan, section 3.5). ty arrives damaged: it is thrown away and
/// never reaches the server, sandhilld still installs, the connection
/// opens, and it says ty is missing because it arrived damaged. A later
/// Connect that downloads ty cleanly installs it and names nothing.
#[tokio::test]
async fn a_damaged_helper_download_is_thrown_away_and_named() {
    let Some(source_builds) = daemon_builds() else {
        eprintln!("skipping: sandhilld is not built (run `cargo test --workspace`)");
        return;
    };
    let files = [
        (
            format!("sandhilld-{}", this_triple()),
            std::fs::read(bundled_daemon(&source_builds)).unwrap(),
        ),
        (
            format!("ty-{}", this_triple()),
            b"#!/bin/sh\n# a stand-in for ty\n".to_vec(),
        ),
    ];
    let packed: Vec<_> = files
        .iter()
        .map(|(name, bytes)| (format!("{name}.gz"), gzip(bytes)))
        .collect();
    let packed_sizes: Vec<_> = packed.iter().map(|(_, bytes)| bytes.len()).collect();
    let web = release(packed);
    let builds = tempfile::tempdir().unwrap();
    let list = |ty_damaged: bool| {
        let listed: Vec<_> = files
            .iter()
            .zip(&packed_sizes)
            .map(|((name, bytes), packed_size)| {
                let sha256 = if ty_damaged && name.starts_with("ty-") {
                    "0".repeat(64)
                } else {
                    sandhill_proto::hex(&Sha256::digest(bytes))
                };
                serde_json::json!({
                    "name": name, "sha256": sha256, "bytes": bytes.len(),
                    "packed_bytes": packed_size,
                })
            })
            .collect();
        let list = serde_json::json!({
            "version": 1, "release": "v9", "url": web.url,
            "page": "https://github.com/vascbio/sandhill/releases/tag/v9",
            "files": listed,
        });
        std::fs::write(builds.path().join("downloads.json"), list.to_string()).unwrap();
    };
    list(true);
    let downloads = tempfile::tempdir().unwrap();
    let server = Server::new();
    let options = Options {
        downloads: Some(downloads.path().into()),
        ..server.options(Some(builds.path()))
    };
    let connection = server
        .connect(&options, &|_| {}, "connects without ty")
        .await;
    connection.client.ping().await.unwrap();
    assert_eq!(
        connection.missing,
        [Missing {
            helper: Helper::Ty,
            why: Why::Damaged,
        }]
    );
    assert_eq!(std::fs::read(server.installed()).unwrap(), files[0].1);
    assert!(
        !server.home.path().join(TY_PATH).exists(),
        "a damaged ty reached the server"
    );
    assert!(
        !downloads.path().join("v9").join(&files[1].0).exists(),
        "a damaged ty was kept on this computer"
    );
    drop(connection);

    // ty arrives as listed: installed, and nothing is missing.
    list(false);
    let connection = server
        .connect(&options, &|_| {}, "connects again with ty")
        .await;
    connection.client.ping().await.unwrap();
    assert!(connection.missing.is_empty(), "{:?}", connection.missing);
    assert_eq!(
        std::fs::read(server.home.path().join(TY_PATH)).unwrap(),
        files[1].1
    );
}

#[tokio::test]
async fn rejects_an_installed_legacy_bridge_without_exit_confirmation() {
    let server = Server::new();
    let program = server.installed();
    std::fs::create_dir_all(program.parent().unwrap()).unwrap();
    std::fs::write(
        &program,
        "#!/bin/sh\n\
         case \"$*\" in\n\
           *--confirm-exit*) echo 'legacy bridge does not support --confirm-exit' >&2; exit 2;;\n\
         esac\n\
         echo unverified > legacy-started\n\
         exit 0\n",
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let marker = server.home.path().join("legacy-started");
    // Positive control: without the contract flag this legacy executable
    // starts a bridge and reports success without any process-exit guarantee.
    let baseline = std::process::Command::new(&program)
        .args(["attach", "--start"])
        .current_dir(server.home.path())
        .status()
        .unwrap();
    assert!(baseline.success());
    assert!(marker.exists());
    std::fs::remove_file(&marker).unwrap();

    let result = connect(&lab(), &server.options(None), &|_| {}).await;
    let error = match result {
        Err(error) => error.to_string(),
        Ok(_) => panic!("accepted a legacy bridge without exit confirmation"),
    };
    assert!(error.contains("does not support --confirm-exit"), "{error}");
    assert!(
        !marker.exists(),
        "legacy bridge started without the required contract"
    );
}

#[tokio::test]
async fn arm_linux_is_refused_after_the_probe_even_with_an_installed_daemon() {
    let server = Server::new();
    std::fs::create_dir_all(server.installed().parent().unwrap()).unwrap();
    std::fs::write(server.installed(), "#!/bin/sh\nexit 99\n").unwrap();
    let uname = server.home.path().join("uname");
    std::fs::write(
        &server.ssh,
        "#!/bin/sh\n\
         case \"$*\" in *' sh -s') ;; *) exit 99;; esac\n\
         export HOME=\"${0%/*}\" SHELL=/bin/sh\n\
         export PATH=\"$HOME:$PATH\"\n\
         printf '\\033]0;TP53\\007'\n\
         sh -s || exit $?\n\
         printf 'os=Darwin\\narch=x86_64\\n'\n",
    )
    .unwrap();
    let options = server.options(None);
    for (arch, mode) in [("aarch64", 0o755), ("arm64", 0o111)] {
        std::fs::set_permissions(server.installed(), std::fs::Permissions::from_mode(mode))
            .unwrap();
        std::fs::write(
            &uname,
            format!("#!/bin/sh\ncase \"$1\" in -s) echo Linux;; -m) echo {arch};; esac\n"),
        )
        .unwrap();
        std::fs::set_permissions(&uname, std::fs::Permissions::from_mode(0o755)).unwrap();
        let Err(error) = connect(&lab(), &options, &|message| panic!("{message}")).await else {
            panic!("connected to {arch} Linux");
        };
        assert_eq!(
            error.to_string(),
            "ARM Linux servers aren't supported in this build of Sandhill."
        );
    }
}

#[tokio::test]
async fn reports_what_ssh_said() {
    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path().join("ssh");
    std::fs::write(
        &ssh,
        "#!/bin/sh\necho 'Warning: Permanently added lab' >&2\necho 'me@lab: Permission denied (publickey).' >&2\nexit 255\n",
    )
    .unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let options = Options {
        ssh: Some(ssh),
        ..Options::default()
    };
    let Err(err) = connect(&lab(), &options, &|_| {}).await else {
        panic!("connected through a failing ssh");
    };
    assert_eq!(err.to_string(), "me@lab: Permission denied (publickey).");
}

/// A connection check against an already running daemon on a real server
/// (`SANDHILL_TEST_SSH=lab`). The fake server exercises install and startup.
#[tokio::test]
async fn real_server() {
    let Some(host) = std::env::var("SANDHILL_TEST_SSH").ok() else {
        eprintln!("skipping: set SANDHILL_TEST_SSH to an ssh host to test against");
        return;
    };
    let destination = sandhill_link::Destination::parse(&host).unwrap();
    let mut command = tokio::process::Command::new("ssh");
    command.args(["-o", "BatchMode=yes", "--", destination.as_str()]);
    command.arg(format!(
        r#"exec "$HOME/{DAEMON_PATH}" attach --confirm-exit"#
    ));
    let (client, mut bridge) = sandhill_proto::client::Client::connect_command(command)
        .await
        .expect("connects");
    let ping = client.ping().await.unwrap();
    eprintln!("{host}: {ping:?}");
    bridge.kill().await.unwrap();
}
