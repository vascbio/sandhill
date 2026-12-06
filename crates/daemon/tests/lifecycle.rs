//! Resource management uses real task-owned terminals/kernels and isolated
//! state. No uninstall call targets the real HOME or service manager.
mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use sandhill_daemon::terminal::{Launch, Terminals};
use sandhill_daemon::{Daemon, DaemonOptions, StateDir};
use sandhill_proto::client::Client;
use sandhill_proto::{AgentOptions, Call};
use serde_json::{Value, json};
use tokio::net::UnixListener;

struct Fixture {
    _temp: common::TempDir,
    root: PathBuf,
    daemon: Arc<Daemon>,
    client: Client,
    server: tokio::task::JoinHandle<std::io::Result<()>>,
}
impl Fixture {
    async fn new() -> Self {
        let temp = common::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let state = StateDir::new(root.join("state"));
        let daemon = Daemon::open_with(
            state.clone(),
            DaemonOptions {
                executable: env!("CARGO_BIN_EXE_sandhilld").into(),
                socket: state.socket_path(),
                started_by: String::new(),
            },
        )
        .await
        .unwrap();
        let listener = UnixListener::bind(state.socket_path()).unwrap();
        let server = tokio::spawn(daemon.clone().serve(listener));
        let client = Client::connect_unix(&state.socket_path()).await.unwrap();
        Self {
            _temp: temp,
            root,
            daemon,
            client,
            server,
        }
    }
    fn terminals(&self) -> Terminals {
        Terminals::new(
            self.daemon.state().terminals_dir(),
            env!("CARGO_BIN_EXE_sandhilld").into(),
        )
    }
    async fn launch(&self, kind: &str, script: &str) -> sandhill_proto::TerminalInfo {
        self.terminals()
            .start(Launch {
                kind: kind.into(),
                title: format!("isolated {kind}"),
                program: "/bin/sh".into(),
                args: vec!["-c".into(), script.into()],
                env: vec![],
                cwd: self.root.clone(),
                project: Some(self.root.to_string_lossy().into_owned()),
                options: AgentOptions::default(),
                size: Some((80, 24)),
                job: None,
            })
            .await
            .unwrap()
    }
    async fn call(&self, call: Call) -> Value {
        tokio::time::timeout(Duration::from_secs(40), self.client.call::<Value>(call))
            .await
            .unwrap()
            .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.server.abort();
        self.daemon.detach_all();
    }
}

#[tokio::test]
async fn kernel_resources_use_the_same_labels_as_the_kernel_picker() {
    let fixture = Fixture::new().await;
    let specs = fixture.client.list_kernelspecs().await.unwrap();
    for (language, engine) in [
        ("Python", None),
        ("R", Some("Ark")),
        ("R", Some("IRkernel")),
    ] {
        let Some(spec) = specs.iter().find(|spec| {
            spec.language.eq_ignore_ascii_case(language) && spec.engine.as_deref() == engine
        }) else {
            eprintln!("skipping: {language} {engine:?} kernel is not installed");
            continue;
        };
        let session = fixture
            .client
            .start_session(&spec.name, fixture.root.to_str())
            .await
            .unwrap();
        let inventory = fixture.call(Call::ResourceInventory).await;
        let id = format!("kernel:{}", session.id);
        let shown = inventory["resources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|resource| resource["id"] == id)
            .unwrap();
        let expected = sandhill_proto::kernel_label(
            &spec.language,
            session.language_version.as_deref(),
            spec.env.as_deref(),
            engine,
        );
        assert_eq!(shown["label"], expected);
        fixture.client.shutdown(&session.id).await.unwrap();
    }
}

#[tokio::test]
async fn all_terminal_kinds_are_inventoried_and_graceful_stop_checks_hosts() {
    let fixture = Fixture::new().await;
    for kind in ["shell", "job", "preview", "claude", "codex", "login"] {
        fixture.launch(kind, "exec sleep 120").await;
    }
    let inventory = fixture.call(Call::ResourceInventory).await;
    let resources = inventory["resources"].as_array().unwrap();
    let count = resources.len();
    let kinds: Vec<_> = resources
        .iter()
        .map(|r| r["kind"].as_str().unwrap().to_string())
        .collect();
    let stopped = fixture.call(Call::StopResources { force: false }).await;
    // Always clean task-owned processes before asserting the graceful result.
    let forced = fixture.call(Call::StopResources { force: true }).await;
    assert_eq!(count, 6, "{inventory}");
    assert!(kinds.contains(&"job".into()) && kinds.contains(&"codex".into()));
    assert_eq!(stopped["stopped"], true, "{stopped}");
    assert_eq!(forced["stopped"], true, "{forced}");
    assert!(fixture.terminals().list().iter().all(|t| !t.running));
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn ended_terminal_with_pid_reused_by_system_process_does_not_block_stop_all() {
    let uid = unsafe { libc::getuid() };
    if uid == 0 {
        eprintln!("skipping: run as a regular user to exercise a restricted process lookup");
        return;
    }
    if common::python_with_ipykernel().is_none() {
        return;
    }
    let fixture = Fixture::new().await;
    let terminal = fixture.launch("shell", "exit 0").await;
    tokio::time::timeout(Duration::from_secs(5), async {
        while fixture
            .terminals()
            .info(&terminal.id)
            .unwrap()
            .exit
            .is_none()
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let dir = fixture.daemon.state().terminals_dir().join(&terminal.id);
    // PID 1 is owned by root. Simulate a terminal whose old PID now names
    // that process. Only its saved record is changed, in the test's state.
    let mut host: Value =
        serde_json::from_slice(&std::fs::read(dir.join("host.json")).unwrap()).unwrap();
    let old_host = json!({"pid": 1, "uid": uid, "birth": "old terminal"});
    host["host"] = json!(1);
    host["host_identity"] = old_host.clone();
    std::fs::write(dir.join("host.json"), host.to_string()).unwrap();
    std::fs::write(
        dir.join("lifecycle.json"),
        json!({"roots":[old_host],"members":[],"unverified":[]}).to_string(),
    )
    .unwrap();

    let project = fixture.root.to_string_lossy().into_owned();
    fixture
        .call(Call::TrustFolder {
            path: project.clone(),
        })
        .await;
    fixture
        .call(Call::StartSession {
            kernel: "python3".into(),
            cwd: Some(project.clone()),
            project: Some(project),
        })
        .await;
    let inventory = fixture.call(Call::ResourceInventory).await;
    let stopped = fixture.call(Call::StopResources { force: false }).await;
    assert_eq!(inventory["errors"], json!([]), "{inventory}");
    assert_eq!(
        inventory["resources"].as_array().unwrap().len(),
        1,
        "{inventory}"
    );
    assert_eq!(inventory["resources"][0]["kind"], "kernel", "{inventory}");
    assert_eq!(stopped["stopped"], true, "{stopped}");
}

#[tokio::test]
async fn restarted_terminal_is_reinventoried_and_stopped_after_prior_inventory() {
    let fixture = Fixture::new().await;
    let first = fixture.launch("shell", "exec sleep 120").await;
    let before = fixture.call(Call::ResourceInventory).await;
    let terminals = fixture.terminals();
    terminals
        .restart(
            &first.id,
            Launch {
                kind: "shell".into(),
                title: "restarted isolated shell".into(),
                program: "/bin/sh".into(),
                args: vec!["-c".into(), "exec sleep 120".into()],
                env: vec![],
                cwd: fixture.root.clone(),
                project: Some(fixture.root.to_string_lossy().into_owned()),
                options: AgentOptions::default(),
                size: Some((80, 24)),
                job: None,
            },
            &[],
        )
        .await
        .unwrap();
    let after = fixture.call(Call::ResourceInventory).await;
    let stopped = fixture.call(Call::StopResources { force: false }).await;
    let forced = fixture.call(Call::StopResources { force: true }).await;
    assert_eq!(before["resources"].as_array().unwrap().len(), 1, "{before}");
    assert!(
        after["resources"]
            .as_array()
            .unwrap()
            .iter()
            .any(|resource| resource["id"] == format!("terminal:{}", first.id)),
        "{after}"
    );
    assert_eq!(stopped["stopped"], true, "{stopped}");
    assert_eq!(forced["stopped"], true, "{forced}");
    assert!(!terminals.info(&first.id).unwrap().running);
}

#[tokio::test]
async fn hardlinked_journal_is_reported_protected_and_history_is_not_purged() {
    let fixture = Fixture::new().await;
    let state = fixture.daemon.state();
    std::fs::hard_link(state.db_path(), fixture.root.join("linked-backup.sqlite")).unwrap();
    let inventory = fixture.call(Call::StorageInventory).await;
    let journal = inventory["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == "journal")
        .unwrap();
    assert_eq!(journal["removable"], false, "{journal}");
    let cleaned = fixture
        .call(Call::CleanStorage {
            categories: vec!["history".into()],
        })
        .await;
    assert_eq!(cleaned["success"], false, "{cleaned}");
    assert!(state.db_path().exists());
    assert!(fixture.root.join("linked-backup.sqlite").exists());
}

#[tokio::test]
async fn graceful_stop_never_kills_a_hup_and_term_resistant_job() {
    let fixture = Fixture::new().await;
    let ready = fixture.root.join("ready");
    fixture
        .launch(
            "job",
            "trap '' HUP TERM; echo ready > ready; while :; do sleep 1; done",
        )
        .await;
    tokio::time::timeout(Duration::from_secs(5), async {
        while !ready.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let graceful = fixture.call(Call::StopResources { force: false }).await;
    let force = fixture.call(Call::StopResources { force: true }).await;
    assert_eq!(graceful["stopped"], false, "{graceful}");
    assert!(!graceful["remaining"].as_array().unwrap().is_empty());
    assert_eq!(force["stopped"], true, "{force}");
    assert_eq!(fixture.client.ping().await.unwrap().lifecycle, "stopped");
}

/// An incomplete Stop All must not lock the device: an explicit reopen
/// replaces the daemon and leaves what is still running alone.
#[tokio::test]
async fn reopen_after_incomplete_stop_replaces_daemon_and_keeps_remaining_work() {
    let fixture = Fixture::new().await;
    let ready = fixture.root.join("ready");
    let job = fixture
        .launch(
            "job",
            "trap '' HUP TERM; echo ready > ready; while :; do sleep 1; done",
        )
        .await;
    tokio::time::timeout(Duration::from_secs(5), async {
        while !ready.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let dir = fixture.daemon.state().terminals_dir().join(&job.id);
    let host: Value =
        serde_json::from_slice(&std::fs::read(dir.join("host.json")).unwrap()).unwrap();
    let program = host["pid"].as_i64().unwrap() as i32;

    let graceful = fixture.call(Call::StopResources { force: false }).await;
    let reopen = fixture
        .client
        .call::<Value>(Call::PrepareAttach {
            build: sandhill_daemon::build_id().to_string(),
        })
        .await;
    let lifecycle = fixture.client.ping().await.unwrap().lifecycle;
    let survived = unsafe { libc::kill(program, 0) } == 0;
    // The daemon is now replacing itself; clean the task-owned job directly.
    unsafe { libc::kill(-program, libc::SIGKILL) };

    assert_eq!(graceful["stopped"], false, "{graceful}");
    assert_eq!(reopen.unwrap()["restart"], true);
    assert_eq!(lifecycle, "stopping");
    assert!(survived, "reopening must not stop remaining work");
}

/// Hosts started by builds before managed stops recorded only their pids
/// (`{"host":…,"pid":…}`). Stop All must refuse them; explicit force must
/// close them through the Hangup request those hosts understand.
#[tokio::test]
async fn legacy_terminal_host_is_closed_only_by_explicit_force() {
    let fixture = Fixture::new().await;
    let shell = fixture.launch("shell", "exec sleep 120").await;
    let dir = fixture.daemon.state().terminals_dir().join(&shell.id);
    let host: Value =
        serde_json::from_slice(&std::fs::read(dir.join("host.json")).unwrap()).unwrap();
    let legacy = json!({"host": host["host"], "pid": host["pid"]});
    std::fs::write(dir.join("host.json"), legacy.to_string()).unwrap();
    let _ = std::fs::remove_file(dir.join("lifecycle.json"));
    let program = host["pid"].as_i64().unwrap() as i32;

    let graceful = fixture.call(Call::StopResources { force: false }).await;
    let program_survived = unsafe { libc::kill(program, 0) } == 0;
    let force = fixture.call(Call::StopResources { force: true }).await;

    assert_eq!(graceful["stopped"], false, "{graceful}");
    assert!(
        graceful["errors"][0]
            .as_str()
            .is_some_and(|e| e.contains("older Sandhill")),
        "{graceful}"
    );
    assert!(
        program_survived,
        "Stop All must not end a legacy host's program"
    );
    assert_eq!(force["stopped"], true, "{force}");
    assert!(!fixture.terminals().info(&shell.id).unwrap().running);
}

#[tokio::test]
async fn cache_cleanup_preserves_history_and_project_data_then_history_uses_live_db() {
    let fixture = Fixture::new().await;
    let state = fixture.daemon.state();
    std::fs::create_dir_all(state.root().join("pages/a")).unwrap();
    std::fs::write(state.root().join("pages/a/index.html"), b"cached").unwrap();
    std::fs::write(state.blobs_dir().join("retained"), b"saved output").unwrap();
    let project = fixture.root.join("project");
    std::fs::create_dir_all(project.join(".sandhill/outputs")).unwrap();
    std::fs::write(project.join(".sandhill/outputs/user"), b"never delete").unwrap();
    fixture
        .call(Call::OpenProject {
            path: project.to_string_lossy().into_owned(),
        })
        .await;
    let before = fixture.call(Call::StorageInventory).await;
    assert!(
        before["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["category"] == "projects" && e["removable"] == false)
    );
    let cache = fixture
        .call(Call::CleanStorage {
            categories: vec!["cache".into()],
        })
        .await;
    assert_eq!(cache["success"], true, "{cache}");
    assert!(!state.root().join("pages/a/index.html").exists());
    assert!(state.blobs_dir().join("retained").exists());
    // Incidental cache cleanup must not put the daemon into Stop All mode.
    fixture
        .call(Call::OpenProject {
            path: project.to_string_lossy().into_owned(),
        })
        .await;
    let history = fixture
        .call(Call::CleanStorage {
            categories: vec!["history".into()],
        })
        .await;
    assert_eq!(history["success"], true, "{history}");
    assert!(
        state.db_path().exists(),
        "the live journal is never unlinked"
    );
    assert!(project.join(".sandhill/outputs/user").exists());
    assert!(!state.blobs_dir().join("retained").exists());
    let sessions = fixture.call(Call::ListSessions).await;
    assert_eq!(sessions, json!([]));
}

#[tokio::test]
async fn real_kernel_explicit_stop_confirms_os_exit() {
    if common::find_kernel("python3", None).await.is_err() {
        eprintln!("skipping: python3 kernel is not installed");
        return;
    }
    let fixture = Fixture::new().await;
    let session = fixture
        .client
        .start_session("python3", Some(fixture.root.to_str().unwrap()))
        .await
        .unwrap();
    let inventory = fixture.call(Call::ResourceInventory).await;
    let inventoried = inventory["resources"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["id"] == format!("kernel:{}", session.id));
    let stopped = fixture.call(Call::StopResources { force: false }).await;
    let force = fixture.call(Call::StopResources { force: true }).await;
    assert!(inventoried, "{inventory}");
    assert_eq!(stopped["stopped"], true, "{stopped}");
    assert_eq!(force["stopped"], true, "{force}");
    assert!(!sandhill_daemon::kernel::pid_alive(session.pid.unwrap()));
}

/// Clear History keeps journal positions rising: the next session's events
/// come after every position given out before, so an app still holding an
/// old position misses none of them. Driven through the runtime checks of
/// `sandhill_proto::checks` (property tests plan, phase 4).
#[tokio::test]
async fn journal_positions_keep_rising_after_clear_history() {
    const RISE: &str =
        "journal positions rise in the order rows are written, even after Clear History";
    const NEVER_TWICE: &str = "a journal position is never used twice, even after Clear History";
    if common::find_kernel("python3", None).await.is_err() {
        eprintln!("skipping: python3 kernel is not installed");
        return;
    }
    let (rise, never_twice) = (
        sandhill_proto::checks::checked(RISE),
        sandhill_proto::checks::checked(NEVER_TWICE),
    );
    let fixture = Fixture::new().await;
    let socket = fixture.daemon.state().socket_path();
    let mut client = Client::connect_unix(&socket).await.unwrap();
    let cwd = fixture.root.to_str().unwrap();
    let first = client.start_session("python3", Some(cwd)).await.unwrap().id;
    common::daemon::run(&mut client, &first, "print('TP53')", None, None).await;
    let given = client.history(&first, 0, None).await.unwrap().events;
    let last = given.last().expect("the first session's events").seq;
    client.shutdown(&first).await.unwrap();

    let cleaned = fixture
        .call(Call::CleanStorage {
            categories: vec!["history".into()],
        })
        .await;
    assert_eq!(cleaned["success"], true, "{cleaned}");
    assert!(sandhill_proto::checks::checked(NEVER_TWICE) > never_twice);

    let second = client.start_session("python3", Some(cwd)).await.unwrap().id;
    common::daemon::run(&mut client, &second, "print('GAPDH')", None, None).await;
    let events = client.history(&second, 0, None).await.unwrap().events;
    assert!(
        events.first().is_some_and(|event| event.seq > last),
        "positions started again at {:?} after {last}",
        events.first().map(|event| event.seq)
    );
    client.shutdown(&second).await.unwrap();
    assert!(sandhill_proto::checks::checked(RISE) > rise);
}
