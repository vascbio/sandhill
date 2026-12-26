//! End-to-end tests against real Jupyter kernels. Each test skips (and says
//! so) when the kernel it needs isn't installed.

use crate::common;

use common::daemon::have_kernel;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sandhill_daemon::{Daemon, StateDir};
use sandhill_proto::client::Client;
use sandhill_proto::{
    ArchiveFormat, ArchiveProgress, BLOB_KEY, CANCELLED_ERROR, CONFLICT_ERROR, Call, CellRef,
    Deleted, DirEntry, EVENT_RUN_FINISHED, EVENT_RUN_STARTED, EVENT_SESSION_ENDED, EXISTS_ERROR,
    EntryKind, Event, FileBytes, FileWritten, RunFinished, SessionStatus, skips,
};
use tokio::net::UnixListener;
use tokio::task::JoinHandle;

const TIMEOUT: Duration = Duration::from_secs(90);

struct TestDaemon {
    daemon: Arc<Daemon>,
    socket: PathBuf,
    server: JoinHandle<()>,
}

impl TestDaemon {
    async fn start(state: &Path) -> TestDaemon {
        let daemon = Daemon::open(StateDir::new(state)).await.unwrap();
        let socket = state.join("test.sock");
        let _ = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket).unwrap();
        let server = tokio::spawn({
            let daemon = daemon.clone();
            async move {
                let _ = daemon.serve(listener).await;
            }
        });
        TestDaemon {
            daemon,
            socket,
            server,
        }
    }

    async fn client(&self) -> Client {
        Client::connect_unix(&self.socket).await.unwrap()
    }

    /// Simulates the daemon process exiting: stops serving and managing
    /// sessions, but leaves the kernels running.
    fn stop(self) {
        self.server.abort();
        self.daemon.detach_all();
    }
}

/// Runs code and returns the run's events up to and including run_finished.
async fn run(client: &mut Client, session: &str, code: &str) -> (Vec<Event>, RunFinished) {
    run_cell(client, session, code, None).await
}

async fn run_cell(
    client: &mut Client,
    session: &str,
    code: &str,
    cell: Option<CellRef>,
) -> (Vec<Event>, RunFinished) {
    client.subscribe(session, None).await.unwrap();
    let run = client.execute(session, code, cell).await.unwrap().run;
    let mut events = Vec::new();
    loop {
        let event = tokio::time::timeout(TIMEOUT, client.next_event())
            .await
            .expect("timed out waiting for output")
            .expect("connection closed");
        if event.run.as_deref() != Some(run.as_str()) {
            continue;
        }
        if event.msg_type == EVENT_RUN_FINISHED {
            let finished = serde_json::from_value(event.content.clone()).unwrap();
            events.push(event);
            return (events, finished);
        }
        events.push(event);
    }
}

fn stdout_of(events: &[Event]) -> String {
    events
        .iter()
        .filter(|e| e.msg_type == "stream" && e.content["name"] == "stdout")
        .map(|e| e.content["text"].as_str().unwrap())
        .collect()
}

fn result_text(events: &[Event]) -> Option<String> {
    events
        .iter()
        .find(|e| e.msg_type == "execute_result")
        .and_then(|e| e.content["data"]["text/plain"].as_str())
        .map(str::to_string)
}

#[tokio::test]
async fn python_outputs_stream_back_in_order() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let session = client.start_session("python3", None).await.unwrap().id;

    let (events, finished) = run(
        &mut client,
        &session,
        "assert __import__('sys').dont_write_bytecode\nprint('hello')\n1 + 1",
    )
    .await;
    assert_eq!(finished.status, "ok");
    assert_eq!(finished.execution_count, Some(1));
    assert_eq!(events[0].msg_type, EVENT_RUN_STARTED);
    assert_eq!(stdout_of(&events), "hello\n");
    assert_eq!(result_text(&events).as_deref(), Some("2"));

    let (events, finished) = run(&mut client, &session, "1 / 0").await;
    assert_eq!(finished.status, "error");
    let error = events.iter().find(|e| e.msg_type == "error").unwrap();
    assert_eq!(error.content["ename"], "ZeroDivisionError");

    client.shutdown(&session).await.unwrap();
}

#[tokio::test]
async fn outputs_are_kept_while_no_client_is_connected() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let session = {
        let client = daemon.client().await;
        let session = client.start_session("python3", None).await.unwrap().id;
        client
            .execute(
                &session,
                "import time\ntime.sleep(1)\nprint('finished while you were away')",
                None,
            )
            .await
            .unwrap();
        session
        // The client disconnects here, before the code prints anything.
    };
    tokio::time::sleep(Duration::from_secs(3)).await;

    let mut client = daemon.client().await;
    client.subscribe(&session, Some(0)).await.unwrap();
    let mut replayed = Vec::new();
    while !replayed
        .iter()
        .any(|e: &Event| e.msg_type == EVENT_RUN_FINISHED)
    {
        let event = tokio::time::timeout(TIMEOUT, client.next_event())
            .await
            .unwrap()
            .unwrap();
        replayed.push(event);
    }
    assert_eq!(stdout_of(&replayed), "finished while you were away\n");

    // The same events are available as a plain history page.
    let page = client.history(&session, 0, None).await.unwrap();
    assert_eq!(page.events.len(), replayed.len());
    assert_eq!(page.next_seq, replayed.last().unwrap().seq);

    client.shutdown(&session).await.unwrap();
}

#[tokio::test]
async fn kernel_and_running_cell_survive_a_daemon_restart() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let one_launch = checked(ONE_LAUNCH);
    let first = TestDaemon::start(dir.path()).await;
    let session = {
        let mut client = first.client().await;
        let session = client.start_session("python3", None).await.unwrap().id;
        run(&mut client, &session, "x = 41").await;
        client
            .execute(
                &session,
                "import time\nfor i in range(3):\n    time.sleep(0.7)\n    print('tick', i, flush=True)",
                None,
            )
            .await
            .unwrap();
        session
    };
    tokio::time::sleep(Duration::from_millis(500)).await;
    first.stop();

    let second = TestDaemon::start(dir.path()).await;
    // Adopted under its id as the kernel recorded at launch, by the
    // runtime check: once when started, then on adoption.
    assert!(checked(ONE_LAUNCH) >= one_launch + 2);
    let mut client = second.client().await;
    // Variables from before the restart are still there.
    let (events, _) = run(&mut client, &session, "x + 1").await;
    assert_eq!(result_text(&events).as_deref(), Some("42"));

    // Output printed after the restart was journaled, and the run that was
    // in flight during the restart was closed out. Its status is the
    // kernel's reply when that reached the new daemon, or "unknown" when the
    // reply was sent while no daemon was connected.
    let history = client.history(&session, 0, None).await.unwrap().events;
    let ticks: String = stdout_of(&history);
    assert!(ticks.contains("tick 2"), "missing late output: {ticks:?}");
    let statuses: Vec<String> = history
        .iter()
        .filter(|e| e.msg_type == EVENT_RUN_FINISHED)
        .map(|e| e.content["status"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(statuses.len(), 3, "{statuses:?}");
    assert_eq!(statuses[0], "ok");
    assert!(
        ["ok", "unknown"].contains(&statuses[1].as_str()),
        "{statuses:?}"
    );
    assert_eq!(statuses[2], "ok");

    client.shutdown(&session).await.unwrap();
}

#[tokio::test]
async fn interrupt_stops_a_long_running_cell() {
    let unreaped = checked(UNREAPED);
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let installed = common::installed(&["python3", "ir", "ark"]).await;
    for (kernel, code) in [
        ("python3", "import time\ntime.sleep(60)"),
        // IRkernel answers with the status `abort`, which the daemon mends to `error`.
        ("ir", "Sys.sleep(60)"),
        ("ark", "Sys.sleep(60)"),
    ] {
        if !installed.contains(&kernel) {
            continue;
        }
        let session = client.start_session(kernel, None).await.unwrap().id;
        client.subscribe(&session, None).await.unwrap();
        let run_id = client.execute(&session, code, None).await.unwrap().run;
        tokio::time::sleep(Duration::from_secs(1)).await;
        client.interrupt(&session).await.unwrap();

        let finished = loop {
            let event = tokio::time::timeout(Duration::from_secs(20), client.next_event())
                .await
                .unwrap_or_else(|_| panic!("interrupt did not stop {kernel}'s cell"))
                .unwrap();
            if event.run.as_deref() == Some(run_id.as_str()) && event.msg_type == EVENT_RUN_FINISHED
            {
                break event;
            }
        };
        // Ark says an interrupted run went well; the others that it failed.
        if kernel != "ark" {
            assert_eq!(
                finished.content["status"], "error",
                "{kernel}: {finished:?}"
            );
        }
        client.shutdown(&session).await.unwrap();
        // Signalled as the daemon's own child, by the runtime check.
        assert!(checked(UNREAPED) > unreaped);
    }
}

/// A kernel adopted after a daemon restart has no child handle: Interrupt
/// reaches it by its recorded identity, not a bare saved PID that another
/// program may hold once the kernel exits (Juanjose, 2026-11-18).
#[tokio::test]
async fn interrupt_reaches_a_kernel_adopted_after_a_restart() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let first = TestDaemon::start(dir.path()).await;
    let session = first
        .client()
        .await
        .start_session("python3", None)
        .await
        .unwrap()
        .id;
    first.stop();

    let second = TestDaemon::start(dir.path()).await;
    let mut client = second.client().await;
    client.subscribe(&session, None).await.unwrap();
    let run_id = client
        .execute(&session, "import time\ntime.sleep(60)", None)
        .await
        .unwrap()
        .run;
    tokio::time::sleep(Duration::from_secs(1)).await;
    client.interrupt(&session).await.unwrap();
    let finished = loop {
        let event = tokio::time::timeout(Duration::from_secs(20), client.next_event())
            .await
            .expect("interrupt did not stop the adopted kernel's cell")
            .unwrap();
        if event.run.as_deref() == Some(run_id.as_str()) && event.msg_type == EVENT_RUN_FINISHED {
            break event;
        }
    };
    assert_eq!(finished.content["status"], "error", "{finished:?}");
    client.shutdown(&session).await.unwrap();
}

#[tokio::test]
async fn stopping_an_idle_reattached_kernel_does_not_interrupt_it() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let first = TestDaemon::start(dir.path()).await;
    let mut client = first.client().await;
    let session = client
        .start_session("python3", dir.path().to_str())
        .await
        .unwrap()
        .id;
    let (_, finished) = run(
        &mut client,
        &session,
        r#"import asyncio, signal
from pathlib import Path
kernel = get_ipython().kernel
kernel.pre_handler_hook = lambda: None
kernel.post_handler_hook = lambda: None
signal.signal(signal.SIGINT, lambda *_: Path('GAPDH-interrupted').touch())
info = kernel.shell_handlers['kernel_info_request']
async def slow_info(*args):
    await asyncio.sleep(4)
    await info(*args)
kernel.shell_handlers['kernel_info_request'] = slow_info
shutdown = kernel.do_shutdown
async def slow_shutdown(restart):
    await asyncio.sleep(2)
    return shutdown(restart)
kernel.do_shutdown = slow_shutdown"#,
    )
    .await;
    assert_eq!(finished.status, "ok");
    let state = first.daemon.state().clone();
    first.stop();

    // The kernel finished, but a prior daemon could have left the row open.
    let journal = sandhill_daemon::journal::Journal::open(
        &state.db_path(),
        sandhill_daemon::blobs::BlobStore::new(state.blobs_dir()),
    )
    .unwrap();
    journal
        .insert_run(
            "unfinished",
            &session,
            "old-request",
            "print('TP53')",
            Default::default(),
        )
        .unwrap();
    let second = TestDaemon::start(dir.path()).await;
    second.client().await.shutdown(&session).await.unwrap();
    assert!(!dir.path().join("GAPDH-interrupted").exists());
}

#[tokio::test]
async fn ark_keeps_its_language_service_if_its_definition_is_removed() {
    let Ok(ark) = common::find_kernel("ark", None).await else {
        skips::test(skips::kernel("ark"));
        return;
    };
    let dir = common::tempdir().unwrap();
    let project_dir = dir.path().canonicalize().unwrap().join("project");
    let project = project_dir.to_str().unwrap();
    let venv = project_dir.join(".venv");
    let spec_dir = venv.join("share/jupyter/kernels/ark");
    std::fs::create_dir_all(&spec_dir).unwrap();
    std::fs::write(venv.join("pyvenv.cfg"), "").unwrap();
    let spec = spec_dir.join("kernel.json");
    std::fs::write(&spec, serde_json::to_vec(&ark.kernelspec).unwrap()).unwrap();
    let state = dir.path().join("state");
    let home = dir.path().join("home");
    std::fs::create_dir(&home).unwrap();
    let serve = || async {
        let daemon = env!("CARGO_BIN_EXE_sandhilld");
        let child = common::subprocess::isolated_daemon(daemon, &state, &home)
            .envs(common::daemon_env(dir.path(), false))
            .env("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin")
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let client = common::subprocess::connect_when_ready(
            &state.join("sandhilld.sock"),
            Duration::from_millis(20),
        )
        .await
        .unwrap();
        (child, client)
    };
    let (mut first, mut client) = serve().await;
    client.open_project(project).await.unwrap();
    client.trust_folder(project).await.unwrap();
    let kernels: Vec<sandhill_proto::KernelspecInfo> = client
        .call(Call::ListProjectKernelspecs {
            path: project.into(),
        })
        .await
        .unwrap();
    let name = kernels
        .iter()
        .find(|spec| spec.name == "project-venv-ark")
        .unwrap();
    let session: sandhill_proto::SessionInfo = client
        .call(Call::StartSession {
            kernel: name.name.clone(),
            cwd: Some(project.into()),
            project: Some(project.into()),
        })
        .await
        .unwrap();
    let (_, finished) = run(&mut client, &session.id, "TP53 <- 1").await;
    assert_eq!(finished.status, "ok");
    client.call::<()>(Call::StopDaemon).await.unwrap();
    let exit = tokio::time::timeout(Duration::from_secs(10), first.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(exit.success());
    std::fs::rename(&spec, spec_dir.join("retired.json")).unwrap();

    let (_second, mut client) = serve().await;
    let (_, finished) = run(&mut client, &session.id, "stopifnot(TP53 == 1)").await;
    assert_eq!(finished.status, "ok");
    let service = client
        .lsp_start(
            project,
            "r",
            Some("script".into()),
            Some(session.id.clone()),
        )
        .await
        .unwrap();
    assert!(service.capabilities["capabilities"].is_object());
    client.lsp_stop(&service.lsp).await.unwrap();
    client.shutdown(&session.id).await.unwrap();
}

#[tokio::test]
async fn a_legacy_session_without_process_identity_is_not_adopted() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let first = TestDaemon::start(dir.path()).await;
    let session = first
        .client()
        .await
        .start_session("python3", dir.path().to_str())
        .await
        .unwrap();
    let kernels = first.daemon.state().kernels_dir();
    first.stop();
    // Simulate an older journal that supplied a PID and connection file,
    // but had no record of which process was launched with that PID.
    let owner = kernels.join(format!("{}.owner.json", session.id));
    std::fs::rename(&owner, kernels.join("saved-owner.json")).unwrap();
    let second = TestDaemon::start(dir.path()).await;
    let client = second.client().await;
    let result = client.execute(&session.id, "print('TP53')", None).await;
    let inventory: serde_json::Value = client.call(Call::ResourceInventory).await.unwrap();
    assert_eq!(inventory["resources"][0]["state"], "ownership_unverified");
    assert!(result.is_err(), "the PID alone was trusted");
    assert!(sandhill_daemon::kernel::pid_alive(session.pid.unwrap()));
}

/// Ark says "R version 4.6.1 (2026-06-24)"; a session gives only the number,
/// as IRkernel and ipykernel do.
#[tokio::test]
async fn r_sessions_give_their_version_as_a_number() {
    for kernel in common::installed(&["ark", "ir"]).await {
        let dir = common::tempdir().unwrap();
        let daemon = TestDaemon::start(dir.path()).await;
        let client = daemon.client().await;
        let info = client.start_session(kernel, None).await.unwrap();
        let version = info.language_version.clone().expect("no language version");
        assert!(
            version.split('.').count() == 3
                && version.split('.').all(|part| part.parse::<u32>().is_ok()),
            "{kernel}: {version}"
        );
    }
}

#[tokio::test]
async fn sessions_report_their_language_version_and_memory() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let info = client.start_session("python3", None).await.unwrap();
    let version = info.language_version.clone().expect("no language version");
    assert!(version.starts_with('3'), "{version}");
    let listed = client.list_sessions().await.unwrap();
    assert_eq!(listed[0].language_version, Some(version));

    // A kernel holding 200 MB shows it; the disk is the one the folder is on.
    let (_, finished) = run(&mut client, &info.id, "x = b\"x\" * (200 * 2**20)").await;
    assert_eq!(finished.status, "ok");
    let stats = client
        .system_stats(Some(dir.path().to_str().unwrap()))
        .await
        .unwrap();
    let held = stats
        .sessions
        .iter()
        .find(|s| s.session == info.id)
        .unwrap();
    assert!(held.rss > 200 << 20, "kernel holds {} bytes", held.rss);
    assert!(stats.cpu.cores >= 1 && stats.memory.as_ref().unwrap().total > held.rss);
    assert_eq!(stats.disk.unwrap().path, dir.path().to_str().unwrap());

    client.shutdown(&info.id).await.unwrap();
    let stats = client.system_stats(None).await.unwrap();
    assert!(stats.sessions.iter().all(|s| s.session != info.id));
}

/// Hardware capabilities are collected on the daemon host, not the client,
/// and optional readings survive the same wire path as real kernel memory.
#[tokio::test]
async fn hardware_snapshot_reports_available_or_unknown_without_fake_zero() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let client = daemon.client().await;
    let session = client.start_session("python3", None).await.unwrap();
    let stats = client
        .system_stats(Some(dir.path().to_str().unwrap()))
        .await
        .unwrap();
    assert!(
        stats
            .sessions
            .iter()
            .any(|s| s.session == session.id && s.rss > 0)
    );
    assert!(
        stats
            .cpu
            .percent
            .is_some_and(|v| (0.0..=100.0).contains(&v))
    );
    assert!(
        stats
            .cpu
            .temperature_celsius
            .is_none_or(|v| v.is_finite() && (-20.0..=150.0).contains(&v))
    );
    assert!(
        stats
            .memory
            .as_ref()
            .is_some_and(|m| m.total > 0 && m.used <= m.total)
    );
    assert_eq!(
        stats.disk.as_ref().unwrap().path,
        dir.path().to_str().unwrap()
    );
    assert_ne!(stats.gpu_status, sandhill_proto::GpuStatus::Unknown);
    for gpu in &stats.gpus {
        assert!(!gpu.name.is_empty());
        assert!(
            gpu.percent
                .is_none_or(|v| v.is_finite() && (0.0..=100.0).contains(&v))
        );
        assert!(
            gpu.temperature_celsius
                .is_none_or(|v| v.is_finite() && (-20.0..=150.0).contains(&v))
        );
        assert!(gpu.memory_total.is_none_or(|v| v > 0));
    }
    if stats.gpu_status == sandhill_proto::GpuStatus::Absent {
        assert!(stats.gpus.is_empty());
        assert!(stats.gpu_error.is_none());
    }
    if stats.gpu_status == sandhill_proto::GpuStatus::Unavailable {
        assert!(stats.gpu_error.as_ref().is_some_and(|s| !s.is_empty()));
    }
    client.shutdown(&session.id).await.unwrap();
}

#[tokio::test]
async fn sessions_count_their_unfinished_runs() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let session = client.start_session("python3", None).await.unwrap().id;
    let pending = |sessions: Vec<sandhill_proto::SessionInfo>| {
        sessions
            .into_iter()
            .find(|s| s.id == session)
            .unwrap()
            .pending_runs
    };
    assert_eq!(pending(client.list_sessions().await.unwrap()), 0);

    client.subscribe(&session, None).await.unwrap();
    let slow = client
        .execute(&session, "import time\ntime.sleep(3)", None)
        .await
        .unwrap()
        .run;
    let queued = client.execute(&session, "1 + 1", None).await.unwrap().run;
    assert_eq!(pending(client.list_sessions().await.unwrap()), 2);

    let mut left = vec![slow, queued];
    while !left.is_empty() {
        let event = tokio::time::timeout(TIMEOUT, client.next_event())
            .await
            .expect("timed out waiting for the runs to finish")
            .unwrap();
        if event.msg_type == EVENT_RUN_FINISHED {
            left.retain(|run| Some(run.as_str()) != event.run.as_deref());
        }
    }
    assert_eq!(pending(client.list_sessions().await.unwrap()), 0);

    // A run cut off by the shutdown doesn't count as pending afterwards.
    client
        .execute(&session, "import time\ntime.sleep(60)", None)
        .await
        .unwrap();
    client.shutdown(&session).await.unwrap();
    assert_eq!(pending(client.list_sessions().await.unwrap()), 0);
}

#[tokio::test]
async fn images_are_stored_as_blobs() {
    if !have_kernel("python3").await {
        return;
    }
    let hashed = checked(BLOB_NAMED_BY_HASH);
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let session = client.start_session("python3", None).await.unwrap().id;

    let code = "from IPython.display import display\n\
                display({'image/png': 'iVBORw0KGgo=', 'text/plain': '<plot>'}, raw=True)";
    let (events, _) = run(&mut client, &session, code).await;
    let display = events
        .iter()
        .find(|e| e.msg_type == "display_data")
        .unwrap();
    let png = &display.content["data"]["image/png"];
    let hash = png[BLOB_KEY]
        .as_str()
        .expect("png should be a blob reference");
    assert_eq!(display.content["data"]["text/plain"], "<plot>");
    assert_eq!(client.get_blob(hash).await.unwrap().data, "iVBORw0KGgo=");
    // Its bytes hashed to its name when read, by the runtime check.
    assert!(checked(BLOB_NAMED_BY_HASH) > hashed);

    client.shutdown(&session).await.unwrap();
}

#[tokio::test]
async fn a_rejected_session_row_leaves_no_running_kernel() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let state = daemon.daemon.state();
    let db = rusqlite::Connection::open(state.db_path()).unwrap();
    db.execute_batch(
        "CREATE TRIGGER deny_session BEFORE INSERT ON sessions
         BEGIN SELECT RAISE(ABORT, 'test journal write failed'); END;",
    )
    .unwrap();

    let client = daemon.client().await;
    let result = client.start_session("python3", dir.path().to_str()).await;
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("test journal write failed")
    );
    assert!(client.list_sessions().await.unwrap().is_empty());
    assert_eq!(
        std::fs::read_dir(state.kernels_dir()).unwrap().count(),
        0,
        "kernel launch created files before the journal accepted the session"
    );
}

#[tokio::test]
async fn shutdown_journals_the_python_interrupt() {
    assert_shutdown_output(
        "python3",
        "import time\nwhile True:\n    print('GAPDH', flush=True)\n    time.sleep(0.05)",
        "KeyboardInterrupt",
    )
    .await;
}

#[tokio::test]
async fn shutdown_journals_the_irkernel_interrupt() {
    let specs = common::list_kernels().await;
    let Some(spec) = specs
        .iter()
        .find(|spec| spec.display_name.ends_with(" · IRkernel"))
    else {
        skips::test(skips::kernel("ir"));
        return;
    };
    assert_shutdown_output(
        &spec.name,
        "tryCatch({ file.create('GAPDH'); repeat Sys.sleep(0.05) }, interrupt = function(e) stop('TP53 interrupted'))",
        "TP53 interrupted",
    )
    .await;
}

async fn assert_shutdown_output(kernel: &str, code: &str, error: &str) {
    if !have_kernel(kernel).await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let session = client
        .start_session(kernel, dir.path().to_str())
        .await
        .unwrap()
        .id;
    client.subscribe(&session, None).await.unwrap();
    let run = client.execute(&session, code, None).await.unwrap().run;
    tokio::time::timeout(TIMEOUT, async {
        if kernel == "python3" {
            while let Some(event) = client.next_event().await {
                if event.msg_type == "stream"
                    && event.run.as_deref() == Some(&run)
                    && event.content["text"]
                        .as_str()
                        .is_some_and(|text| text.contains("GAPDH"))
                {
                    return;
                }
            }
            panic!("connection closed before the loop printed GAPDH");
        }
        while !dir.path().join("GAPDH").exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the loop did not print GAPDH");

    client.shutdown(&session).await.unwrap();
    let events = client.history(&session, 0, Some(500)).await.unwrap().events;
    assert_eq!(events.last().unwrap().msg_type, EVENT_SESSION_ENDED);
    let output = events
        .iter()
        .position(|event| {
            event.msg_type == "error"
                && event.run.as_deref() == Some(&run)
                && event.content.to_string().contains(error)
        })
        .unwrap_or_else(|| panic!("missing {kernel}'s interrupt output ({error})"));
    let finished = events
        .iter()
        .position(|event| {
            event.msg_type == EVENT_RUN_FINISHED && event.run.as_deref() == Some(&run)
        })
        .unwrap();
    assert!(output < finished);
}

#[tokio::test]
async fn shutdown_ends_the_session() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let info = client.start_session("python3", None).await.unwrap();
    client.subscribe(&info.id, None).await.unwrap();
    client.shutdown(&info.id).await.unwrap();

    let event = tokio::time::timeout(TIMEOUT, client.next_event())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.msg_type, EVENT_SESSION_ENDED);
    let sessions = client.list_sessions().await.unwrap();
    assert_eq!(sessions[0].status, SessionStatus::Ended);
    assert!(client.execute(&info.id, "1", None).await.is_err());
    assert!(
        !sandhill_daemon::kernel::pid_alive(info.pid.unwrap()),
        "kernel process should be gone"
    );

    // Daemons before 2026-12-25 left a run going whose kernel had ended
    // without them: it ends as the next one starts.
    let state = daemon.daemon.state().clone();
    daemon.stop();
    let journal = sandhill_daemon::journal::Journal::open(
        &state.db_path(),
        sandhill_daemon::blobs::BlobStore::new(state.blobs_dir()),
    )
    .unwrap();
    let left = journal.insert_run("left", &info.id, "gone", "TP53", Default::default());
    left.unwrap();
    let _second = TestDaemon::start(dir.path()).await;
    let runs = journal.console_runs(&info.id, 1).unwrap();
    assert_eq!(runs[0].status.as_deref(), Some("unknown"), "{runs:?}");
}

/// Force stop, the user's choice after a shutdown failed, kills a kernel
/// this daemon started, even mid-run. One adopted after a restart is killed
/// through its ownership record on Linux; macOS can't signal a saved PID
/// without a reuse race, so it refuses there and kills nothing.
#[tokio::test]
async fn force_stop_kills_a_kernel_this_daemon_started_or_adopted() {
    if !have_kernel("python3").await {
        return;
    }
    let (unreaped, killed) = (checked(UNREAPED), checked(KILLED_AS_CHILD));
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let client = daemon.client().await;
    let own = client.start_session("python3", None).await.unwrap();
    client
        .execute(&own.id, "import time\ntime.sleep(60)", None)
        .await
        .unwrap();
    let _: serde_json::Value = client
        .call(Call::ForceStop {
            session: own.id.clone(),
        })
        .await
        .unwrap();
    assert!(!sandhill_daemon::kernel::pid_alive(own.pid.unwrap()));
    assert!(checked(UNREAPED) > unreaped && checked(KILLED_AS_CHILD) > killed);

    let adopted = client.start_session("python3", None).await.unwrap();
    drop(client);
    daemon.stop();
    let daemon = TestDaemon::start(dir.path()).await;
    let client = daemon.client().await;
    let forced = client
        .call::<serde_json::Value>(Call::ForceStop {
            session: adopted.id.clone(),
        })
        .await;
    let pid = adopted.pid.unwrap();
    if cfg!(target_os = "linux") {
        forced.unwrap();
        // This test started the first daemon in-process, so the killed
        // kernel is the test's own child and stays a zombie until reaped:
        // gone, which `pid_alive` (a plain `kill 0`) can't tell.
        let state = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        let zombie_or_gone = state
            .rsplit_once(')')
            .is_none_or(|(_, rest)| rest.trim_start().starts_with('Z'));
        assert!(zombie_or_gone, "kernel {pid} still running: {state}");
    } else {
        let err = forced.unwrap_err().to_string();
        assert!(err.contains("cannot signal a saved PID"), "{err}");
        assert!(sandhill_daemon::kernel::pid_alive(pid));
        client.shutdown(&adopted.id).await.unwrap();
    }
}

#[tokio::test]
async fn r_kernel_runs_code() {
    let Some(kernel) = common::any_kernel(&["ark", "ir"]).await else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let mut client = daemon.client().await;
    let info = client.start_session(kernel, None).await.unwrap();
    assert_eq!(info.language, "R");

    let (events, finished) = run(&mut client, &info.id, "cat('hello from R\\n')\n1 + 1").await;
    assert_eq!(finished.status, "ok");
    assert_eq!(stdout_of(&events), "hello from R\n");
    let printed = result_text(&events)
        .or_else(|| {
            events
                .iter()
                .find(|e| e.msg_type == "display_data")
                .and_then(|e| e.content["data"]["text/plain"].as_str().map(str::to_string))
        })
        .unwrap_or_else(|| stdout_of(&events));
    assert!(
        printed.contains("[1] 2"),
        "unexpected R output: {printed:?}"
    );

    client.shutdown(&info.id).await.unwrap();
}

fn cell(file: &Path, cell_id: &str) -> Option<CellRef> {
    Some(CellRef {
        file: file.to_string_lossy().into_owned(),
        cell_id: cell_id.into(),
    })
}

/// The sidecar is written just after the run finishes; wait for it briefly.
async fn read_sidecar(doc: &Path) -> serde_json::Value {
    let index = sandhill_daemon::sidecar::dir_for(doc)
        .unwrap()
        .join("index.json");
    for _ in 0..50 {
        if let Ok(text) = std::fs::read_to_string(&index) {
            return serde_json::from_str(&text).unwrap();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("no sidecar at {}", index.display());
}

#[tokio::test]
async fn files_can_be_listed_read_and_saved() {
    let dir = common::tempdir().unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir_all(work.join("data")).unwrap();
    let daemon = TestDaemon::start(&dir.path().join("state")).await;
    let client = daemon.client().await;

    let path = work.join("analysis.qmd").to_string_lossy().into_owned();
    let written = client.write_file(&path, "# Title\n", None).await.unwrap();
    let read = client.read_file(&path).await.unwrap();
    assert_eq!(read.text, "# Title\n");
    assert_eq!(read.mtime_ms, written.mtime_ms);

    let entries = client.list_dir(&work.to_string_lossy()).await.unwrap();
    let listed: Vec<_> = entries.iter().map(|e| (e.name.as_str(), e.kind)).collect();
    assert_eq!(
        listed,
        [("data", EntryKind::Dir), ("analysis.qmd", EntryKind::File)]
    );

    // Someone else saves the file after we read it.
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&path, "# Changed elsewhere\n").unwrap();
    let err = client
        .write_file(&path, "# Mine\n", Some(read.mtime_ms))
        .await
        .unwrap_err();
    assert!(err.to_string().contains(CONFLICT_ERROR), "{err}");
    // The change made outside Sandhill is kept (property tests plan, 3.2).
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "# Changed elsewhere\n"
    );

    let ping = client.ping().await.unwrap();
    assert!(!ping.home.is_empty());
}

#[tokio::test]
async fn the_file_tree_makes_renames_copies_and_deletes() {
    let dir = common::tempdir().unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    let daemon = TestDaemon::start(&dir.path().join("state")).await;
    let client = daemon.client().await;
    let at = |rel: &str| work.join(rel).to_string_lossy().into_owned();

    // A new file with a path makes its folders; making it again fails.
    let new_file = |path: String| Call::WriteFile {
        path,
        text: "# raw\n".into(),
        expected_mtime_ms: None,
        base64: false,
        create: true,
    };
    let _: FileWritten = client.call(new_file(at("raw/samples.csv"))).await.unwrap();
    let err = client
        .call::<FileWritten>(new_file(at("raw/samples.csv")))
        .await
        .unwrap_err();
    assert!(err.to_string().contains(EXISTS_ERROR), "{err}");
    let _: FileWritten = client
        .call(Call::MakeDir {
            path: at("results/figures"),
        })
        .await
        .unwrap();

    let _: FileWritten = client
        .call(Call::MovePath {
            from: at("raw"),
            to: at("data"),
        })
        .await
        .unwrap();
    let _: FileWritten = client
        .call(Call::CopyPath {
            from: at("data"),
            to: at("data copy"),
        })
        .await
        .unwrap();
    // The @ menu lists the files under the folder, nearest first.
    let files: Vec<String> = client
        .call(Call::ListFiles {
            path: at(""),
            limit: None,
        })
        .await
        .unwrap();
    assert_eq!(files, ["data/samples.csv", "data copy/samples.csv"]);
    assert_eq!(
        std::fs::read_to_string(work.join("data copy/samples.csv")).unwrap(),
        "# raw\n"
    );
    let deleted: Deleted = client
        .call(Call::DeletePath {
            path: at("data copy"),
            trash: false,
        })
        .await
        .unwrap();
    assert_eq!(deleted.trashed_to, None);

    // The folder may disappear after the user chooses to move it to Trash.
    let deleted: Deleted = client
        .call(Call::DeletePath {
            path: at("data copy"),
            trash: true,
        })
        .await
        .unwrap();
    assert_eq!(deleted.path, at("data copy"));
    assert_eq!(deleted.trashed_to, None);

    // Folder sizes, for sorting by size.
    let sized: Vec<DirEntry> = client
        .call(Call::ListDir {
            path: at(""),
            sizes: true,
            marks: false,
        })
        .await
        .unwrap();
    let listed: Vec<_> = sized.iter().map(|e| (e.name.as_str(), e.size)).collect();
    assert_eq!(listed, [("data", 6), ("results", 0)]);

    // The folder chooser marks Git repositories and Sandhill projects.
    std::fs::create_dir(work.join("data/.git")).unwrap();
    std::fs::create_dir(work.join("results/.sandhill")).unwrap();
    std::fs::write(work.join(".git"), "gitdir: elsewhere\n").unwrap();
    let marked: Vec<DirEntry> = client
        .call(Call::ListDir {
            path: at(""),
            sizes: false,
            marks: true,
        })
        .await
        .unwrap();
    let listed: Vec<_> = marked
        .iter()
        .map(|e| (e.name.as_str(), e.git, e.sandhill))
        .collect();
    assert_eq!(
        listed,
        [
            ("data", true, false),
            ("results", false, true),
            (".git", false, false)
        ]
    );
    std::fs::remove_file(work.join(".git")).unwrap();

    // Downloading reads a file in parts.
    let part: FileBytes = client
        .call(Call::ReadBytes {
            path: at("data/samples.csv"),
            offset: 2,
            limit: Some(3),
        })
        .await
        .unwrap();
    assert_eq!((part.data.as_str(), part.size), ("cmF3", 6));
}

#[tokio::test]
async fn the_file_tree_compresses_and_extracts_beside_the_original() {
    use std::io::Read;
    let dir = common::tempdir().unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir_all(work.join("results/sub")).unwrap();
    std::fs::write(work.join("results/counts.csv"), "gene,n\nA,3\n").unwrap();
    std::fs::write(work.join("results/sub/notes.txt"), "deep\n").unwrap();
    std::os::unix::fs::symlink("counts.csv", work.join("results/latest.csv")).unwrap();
    let reads = "@r1\nACGT\n+\nIIII\n".repeat(1000);
    std::fs::write(work.join("reads.fastq"), &reads).unwrap();
    let daemon = TestDaemon::start(&dir.path().join("state")).await;
    let client = daemon.client().await;
    let at = |rel: &str| work.join(rel).to_string_lossy().into_owned();
    let compress = |path: String, format| {
        let client = &client;
        async move {
            let written: FileWritten = client
                .call(Call::CompressPath {
                    path,
                    format,
                    task: None,
                })
                .await
                .unwrap();
            let path = PathBuf::from(written.path);
            path.file_name().unwrap().to_string_lossy().into_owned()
        }
    };

    // A folder as zip: the folder is the top entry, links stay links, and
    // a second one is numbered rather than replacing the first.
    assert_eq!(
        compress(at("results"), ArchiveFormat::Zip).await,
        "results.zip"
    );
    assert_eq!(
        compress(at("results"), ArchiveFormat::Zip).await,
        "results 2.zip"
    );
    let mut zip =
        zip::ZipArchive::new(std::fs::File::open(work.join("results.zip")).unwrap()).unwrap();
    let mut names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "results/",
            "results/counts.csv",
            "results/latest.csv",
            "results/sub/",
            "results/sub/notes.txt"
        ]
    );
    let mut counts = String::new();
    zip.by_name("results/counts.csv")
        .unwrap()
        .read_to_string(&mut counts)
        .unwrap();
    assert_eq!(counts, "gene,n\nA,3\n");
    assert!(zip.by_name("results/latest.csv").unwrap().is_symlink());

    // A folder with gzip is a .tar.gz, its link kept as a link.
    assert_eq!(
        compress(at("results"), ArchiveFormat::Gzip).await,
        "results.tar.gz"
    );
    let tarball =
        flate2::read::GzDecoder::new(std::fs::File::open(work.join("results.tar.gz")).unwrap());
    let mut tar = tar::Archive::new(tarball);
    let mut entries: Vec<(String, bool)> = tar
        .entries()
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            let name = e
                .path()
                .unwrap()
                .to_string_lossy()
                .trim_end_matches('/')
                .to_string();
            (name, e.header().entry_type().is_symlink())
        })
        .collect();
    entries.sort();
    assert_eq!(
        entries,
        [
            ("results".to_string(), false),
            ("results/counts.csv".to_string(), false),
            ("results/latest.csv".to_string(), true),
            ("results/sub".to_string(), false),
            ("results/sub/notes.txt".to_string(), false),
        ]
    );

    // A file with gzip is name.gz, smaller and the same once unpacked; the
    // original stays.
    assert_eq!(
        compress(at("reads.fastq"), ArchiveFormat::Gzip).await,
        "reads.fastq.gz"
    );
    let packed = std::fs::read(work.join("reads.fastq.gz")).unwrap();
    assert!(packed.len() < reads.len() / 10);
    let mut unpacked = String::new();
    flate2::read::GzDecoder::new(&packed[..])
        .read_to_string(&mut unpacked)
        .unwrap();
    assert_eq!(unpacked, reads);
    assert!(work.join("reads.fastq").exists() && work.join("results/counts.csv").exists());

    // bgzip writes BGZF: gzip members carrying the "BC" block size, and
    // the empty end-of-file block that tabix and samtools look for.
    assert_eq!(
        compress(at("reads.fastq"), ArchiveFormat::Bgzip).await,
        "reads.fastq 2.gz"
    );
    let blocked = std::fs::read(work.join("reads.fastq 2.gz")).unwrap();
    assert_eq!((blocked[3] & 4, &blocked[12..14]), (4, &b"BC"[..]));
    const BGZF_EOF: [u8; 28] = [
        0x1f, 0x8b, 8, 4, 0, 0, 0, 0, 0, 0xff, 6, 0, b'B', b'C', 2, 0, 0x1b, 0, 3, 0, 0, 0, 0, 0,
        0, 0, 0, 0,
    ];
    assert!(blocked.ends_with(&BGZF_EOF));
    let err = client
        .call::<FileWritten>(Call::CompressPath {
            path: at("results"),
            format: ArchiveFormat::Bgzip,
            task: None,
        })
        .await
        .unwrap_err();
    assert!(err.to_string().contains(".tar.gz"), "{err}");

    let extract = |path: String| {
        let client = &client;
        async move {
            let written: FileWritten = client
                .call(Call::ExtractPath { path, task: None })
                .await
                .unwrap();
            let path = PathBuf::from(written.path);
            path.file_name().unwrap().to_string_lossy().into_owned()
        }
    };
    // One folder inside comes out as itself, numbered beside the original,
    // links kept; a bgzip file decompresses like any gzip.
    assert_eq!(extract(at("results.zip")).await, "results 2");
    assert_eq!(
        std::fs::read_to_string(work.join("results 2/counts.csv")).unwrap(),
        "gene,n\nA,3\n"
    );
    assert!(
        std::fs::symlink_metadata(work.join("results 2/latest.csv"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(extract(at("results.tar.gz")).await, "results 3");
    assert_eq!(
        std::fs::read_to_string(work.join("results 3/sub/notes.txt")).unwrap(),
        "deep\n"
    );
    assert_eq!(extract(at("reads.fastq 2.gz")).await, "reads.fastq 2");
    assert_eq!(
        std::fs::read_to_string(work.join("reads.fastq 2")).unwrap(),
        reads
    );
    // A taken name is numbered before the file's extension.
    assert_eq!(extract(at("reads.fastq.gz")).await, "reads 2.fastq");

    // Several items go into a folder named after the archive, without the
    // Mac's __MACOSX extras.
    let mut pair = zip::ZipWriter::new(std::fs::File::create(work.join("pair.zip")).unwrap());
    for (name, text) in [("a.txt", "a"), ("b.txt", "b"), ("__MACOSX/._a.txt", "x")] {
        pair.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut pair, text.as_bytes()).unwrap();
    }
    pair.finish().unwrap();
    assert_eq!(extract(at("pair.zip")).await, "pair");
    let mut inside: Vec<String> = std::fs::read_dir(work.join("pair"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    inside.sort();
    assert_eq!(inside, ["a.txt", "b.txt"]);

    // An entry reaching outside the folder fails the whole extraction and
    // leaves nothing behind.
    let mut evil = zip::ZipWriter::new(std::fs::File::create(work.join("evil.zip")).unwrap());
    evil.start_file("../evil.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    std::io::Write::write_all(&mut evil, b"x").unwrap();
    evil.finish().unwrap();
    let before: Vec<_> = std::fs::read_dir(&work).unwrap().collect();
    client
        .call::<FileWritten>(Call::ExtractPath {
            path: at("evil.zip"),
            task: None,
        })
        .await
        .unwrap_err();
    assert!(!dir.path().join("evil.txt").exists());
    assert_eq!(std::fs::read_dir(&work).unwrap().count(), before.len());
}

#[tokio::test]
async fn compressing_reports_progress_and_stops_when_cancelled() {
    let dir = common::tempdir().unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    // Bytes that don't compress, so the work takes long enough to watch.
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let noise: Vec<u8> = (0..64 << 20)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as u8
        })
        .collect();
    std::fs::write(work.join("noise.bin"), &noise).unwrap();
    let daemon = TestDaemon::start(&dir.path().join("state")).await;
    let client = Arc::new(daemon.client().await);
    let path = work.join("noise.bin").to_string_lossy().into_owned();

    let packing = {
        let client = client.clone();
        tokio::spawn(async move {
            client
                .call::<FileWritten>(Call::CompressPath {
                    path,
                    format: ArchiveFormat::Gzip,
                    task: Some("t1".into()),
                })
                .await
        })
    };
    // Progress counts the input read, out of its whole size.
    let seen = tokio::time::timeout(TIMEOUT, async {
        loop {
            let progress: Option<ArchiveProgress> = client
                .call(Call::ArchiveProgress { task: "t1".into() })
                .await
                .unwrap();
            if let Some(p) = progress
                && p.done > 0
            {
                return p;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(seen.total, noise.len() as u64);
    assert!(seen.done <= seen.total);

    let stopped: bool = client
        .call(Call::CancelArchive { task: "t1".into() })
        .await
        .unwrap();
    assert!(stopped);
    let err = packing.await.unwrap().unwrap_err();
    assert!(err.to_string().contains(CANCELLED_ERROR), "{err}");
    // Nothing half made is left, and the finished task is forgotten.
    let left: Vec<_> = std::fs::read_dir(&work)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, ["noise.bin"]);
    let progress: Option<ArchiveProgress> = client
        .call(Call::ArchiveProgress { task: "t1".into() })
        .await
        .unwrap();
    assert_eq!(progress, None);
}

#[tokio::test]
async fn json_output_shaped_like_a_blob_reference_survives_notebook_save() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let doc = dir.path().join("genes.ipynb");
    let daemon = TestDaemon::start(&dir.path().join("state")).await;
    let mut client = daemon.client().await;
    let session = client
        .start_session("python3", dir.path().to_str())
        .await
        .unwrap()
        .id;
    let output = serde_json::json!({BLOB_KEY: "0".repeat(64), "size": 3});
    let code = format!(
        "from IPython.display import display\ndisplay({{'application/json': {output}}}, raw=True)"
    );
    let (_, finished) = run_cell(&mut client, &session, &code, cell(&doc, "genes")).await;
    assert_eq!(finished.status, "ok");
    let path = doc.to_str().unwrap();
    let saved = client.file_outputs(path).await.unwrap();
    let notebook = serde_json::json!({
        "cells": [{"cell_type": "code", "id": "genes", "metadata": {}, "source": [code],
                   "execution_count": 1, "outputs": saved.cells[0].outputs}],
        "metadata": {}, "nbformat": 4, "nbformat_minor": 5
    });
    client
        .write_notebook(path, &notebook.to_string(), None)
        .await
        .unwrap();
    let written: serde_json::Value = serde_json::from_slice(&std::fs::read(&doc).unwrap()).unwrap();
    assert_eq!(
        written["cells"][0]["outputs"][0]["data"]["application/json"],
        output
    );

    let reopened = client.read_notebook(path).await.unwrap();
    let inline: serde_json::Value = serde_json::from_str(&reopened.text).unwrap();
    assert!(
        inline["cells"][0]["outputs"][0]["data"]["application/json"]
            .get(BLOB_KEY)
            .is_none()
    );
    client
        .write_notebook(path, &reopened.text, Some(reopened.mtime_ms))
        .await
        .unwrap();
    let written: serde_json::Value = serde_json::from_slice(&std::fs::read(&doc).unwrap()).unwrap();
    assert_eq!(
        written["cells"][0]["outputs"][0]["data"]["application/json"],
        output
    );
    client.shutdown(&session).await.unwrap();
}

#[tokio::test]
async fn notebook_plots_stay_in_the_daemon_between_open_and_save() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let doc = dir.path().join("analysis.ipynb");
    let notebook = serde_json::json!({
        "cells": [{"cell_type": "code", "execution_count": null, "id": "c1",
                   "metadata": {}, "outputs": [], "source": ["plot()"]}],
        "metadata": {}, "nbformat": 4, "nbformat_minor": 5
    });
    std::fs::write(&doc, notebook.to_string()).unwrap();
    let path = doc.to_string_lossy().into_owned();
    let daemon = TestDaemon::start(&dir.path().join("state")).await;
    let mut client = daemon.client().await;
    let session = client.start_session("python3", None).await.unwrap().id;

    let code = "from IPython.display import display\n\
                display({'image/png': 'iVBORw0KGgo=', 'text/plain': '<plot>'}, raw=True)";
    let (_, finished) = run_cell(&mut client, &session, code, cell(&doc, "c1")).await;
    assert_eq!(finished.status, "ok");

    // The app opens the notebook and takes the run's outputs from the
    // journal, the plot still a reference, then saves.
    let read = client.read_notebook(&path).await.unwrap();
    let mut opened: serde_json::Value = serde_json::from_str(&read.text).unwrap();
    let file_outputs = client.file_outputs(&path).await.unwrap();
    let outputs = file_outputs.cells[0].outputs.clone();
    let hash = outputs[0]["data"]["image/png"][BLOB_KEY]
        .as_str()
        .expect("the plot should be a blob reference")
        .to_string();
    opened["cells"][0]["outputs"] = serde_json::Value::Array(outputs);
    let text = serde_json::to_string_pretty(&opened).unwrap();
    let written = client
        .write_notebook(&path, &text, Some(read.mtime_ms))
        .await
        .unwrap();

    // The file has the plot itself, as Jupyter expects.
    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&doc).unwrap()).unwrap();
    let output = &saved["cells"][0]["outputs"][0];
    assert_eq!(output["data"]["image/png"], "iVBORw0KGgo=");
    assert_eq!(output["output_type"], "display_data");

    // Opening it again gives the same reference back.
    let reread = client.read_notebook(&path).await.unwrap();
    assert_eq!(reread.mtime_ms, written.mtime_ms);
    let reopened: serde_json::Value = serde_json::from_str(&reread.text).unwrap();
    assert_eq!(
        reopened["cells"][0]["outputs"][0]["data"]["image/png"][BLOB_KEY],
        hash.as_str()
    );

    // A save over changes made elsewhere is refused, as for any file.
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&doc, notebook.to_string()).unwrap();
    let err = client
        .write_notebook(&path, &text, Some(written.mtime_ms))
        .await
        .unwrap_err();
    assert!(err.to_string().contains(CONFLICT_ERROR), "{err}");

    client.shutdown(&session).await.unwrap();
}

#[tokio::test]
async fn qmd_outputs_are_saved_next_to_the_file() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let doc = dir.path().join("analysis.qmd");
    let daemon = TestDaemon::start(&dir.path().join("state")).await;
    let mut client = daemon.client().await;
    let session = client.start_session("python3", None).await.unwrap().id;

    let code = "from IPython.display import display\n\
                print('hi')\n\
                display({'image/png': 'iVBORw0KGgo=', 'text/plain': '<plot>'}, \
                         metadata={'image/png': {'width': 400, 'height': 300}}, raw=True)\n\
                6 * 7";
    let path = doc.to_string_lossy();
    let text = format!("```{{python}}\n#| label: setup\n{code}\n```\n");
    client.write_file(&path, &text, None).await.unwrap();
    let (_, finished) = run_cell(&mut client, &session, code, cell(&doc, "setup")).await;
    assert_eq!(finished.status, "ok");

    let sidecar = read_sidecar(&doc).await;
    let saved = &sidecar["cells"]["setup"];
    assert_eq!(saved["code"], code);
    assert_eq!(saved["status"], "ok");
    let outputs = saved["outputs"].as_array().unwrap();
    let types: Vec<_> = outputs
        .iter()
        .map(|o| o["output_type"].as_str().unwrap())
        .collect();
    assert_eq!(types, ["stream", "display_data", "execute_result"]);
    assert_eq!(outputs[0]["text"], "hi\n");
    assert_eq!(
        outputs[1]["metadata"]["image/png"],
        serde_json::json!({"width": 400, "height": 300})
    );
    assert_eq!(outputs[2]["data"]["text/plain"], "42");

    // The plot was copied next to the document, so it can be served even
    // after the daemon's own store is gone.
    let hash = outputs[1]["data"]["image/png"][BLOB_KEY].as_str().unwrap();
    std::fs::remove_dir_all(daemon.daemon.state().blobs_dir()).unwrap();
    let blob = client
        .call::<sandhill_proto::Blob>(sandhill_proto::Call::GetBlob {
            hash: hash.into(),
            near: Some(doc.to_string_lossy().into_owned()),
        })
        .await
        .unwrap();
    assert_eq!(blob.data, "iVBORw0KGgo=");

    // The same outputs come back from the journal.
    let file_outputs = client.file_outputs(&doc.to_string_lossy()).await.unwrap();
    assert_eq!(file_outputs.cells.len(), 1);
    assert_eq!(file_outputs.cells[0].cell_id, "setup");
    assert_eq!(file_outputs.cells[0].code.as_deref(), Some(code));
    assert_eq!(file_outputs.cells[0].outputs, *outputs);

    client.shutdown(&session).await.unwrap();

    // A project can outlive the daemon journal. Reopen the edited file on
    // a fresh daemon and make sure the original code comes with its output.
    drop(client);
    daemon.stop();
    let daemon = TestDaemon::start(&dir.path().join("new-state")).await;
    let client = daemon.client().await;
    let edited = "```{python}\n#| label: setup\nprint('edited')\n```\n";
    client.write_file(&path, edited, None).await.unwrap();
    assert_eq!(client.read_file(&path).await.unwrap().text, edited);
    let recovered = client.file_outputs(&path).await.unwrap();
    assert_eq!(recovered.cells.len(), 1);
    assert_eq!(recovered.cells[0].cell_id, "setup");
    assert_eq!(recovered.cells[0].code.as_deref(), Some(code));
    assert_eq!(recovered.cells[0].outputs, *outputs);

    client.clear_cell_outputs(&path, &["setup"]).await.unwrap();
    assert!(client.file_outputs(&path).await.unwrap().cells.is_empty());
}

#[tokio::test]
async fn reopening_mid_run_shows_output_so_far_then_the_rest() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let doc = dir.path().join("long.ipynb");
    // Each step after the first waits for the test to make its file, so the
    // run is where the test needs it however slow the machine. Fixed pauses
    // failed on loaded machines (GitHub's, 2026-12-19): the kernel started
    // late and slept long, printed nothing between the snapshot and the
    // subscription, and so nothing came from the journal.
    let go = |step: u32| std::fs::write(dir.path().join(format!("go{step}")), "").unwrap();
    let daemon = TestDaemon::start(&dir.path().join("state")).await;
    let session = {
        let client = daemon.client().await;
        let session = client.start_session("python3", None).await.unwrap().id;
        let folder = serde_json::to_string(&dir.path().to_string_lossy()).unwrap();
        let code = format!(
            "import os, time\nfor i in range(4):\n    while i and not os.path.exists(os.path.join({folder}, f'go{{i}}')):\n        time.sleep(0.01)\n    print('step', i, flush=True)"
        );
        client
            .execute(&session, &code, cell(&doc, "c1"))
            .await
            .unwrap();
        session
        // The app closes here.
    };

    // Reopened once the first step is out, whole (a print can go out in
    // pieces): the rest waits for the test.
    let mut client = daemon.client().await;
    let snapshot = tokio::time::timeout(TIMEOUT, async {
        loop {
            let snapshot = client.file_outputs(&doc.to_string_lossy()).await.unwrap();
            if snapshot
                .cells
                .first()
                .and_then(|c| c.outputs.first())
                .is_some_and(|output| output["text"] == "step 0\n")
            {
                return snapshot;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the first step was never printed");
    let cell = &snapshot.cells[0];
    assert_eq!(cell.finished_ms, None, "the run should still be going");
    let mut text = cell.outputs[0]["text"].as_str().unwrap().to_string();

    // A step printed between the snapshot and the subscription comes from
    // the journal, the rest live: each once, by the runtime check.
    let (after_snapshot, given) = (checked(AFTER_THE_SNAPSHOT), checked(GIVEN_OUT));
    go(1);
    tokio::time::timeout(TIMEOUT, async {
        loop {
            let after = client.history(&session, snapshot.seq, None).await.unwrap();
            let printed: String = after
                .events
                .iter()
                .filter(|e| e.run.as_deref() == Some(cell.run.as_str()) && e.msg_type == "stream")
                .map(|e| e.content["text"].as_str().unwrap())
                .collect();
            if printed == "step 1\n" {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("step 1 never reached the journal");
    client
        .subscribe(&session, Some(snapshot.seq))
        .await
        .unwrap();
    let mut live = false;
    loop {
        let event = tokio::time::timeout(TIMEOUT, client.next_event())
            .await
            .unwrap()
            .unwrap();
        if event.run.as_deref() != Some(cell.run.as_str()) {
            continue;
        }
        match event.msg_type.as_str() {
            "stream" => {
                text.push_str(event.content["text"].as_str().unwrap());
                if !live {
                    // Step 1, from the journal; the rest is printed only
                    // now, so it comes live.
                    assert!("step 0\nstep 1\n".starts_with(&text), "{text:?}");
                    if text == "step 0\nstep 1\n" {
                        go(2);
                        go(3);
                        live = true;
                    }
                }
            }
            EVENT_RUN_FINISHED => break,
            _ => {}
        }
    }
    assert!(live);
    assert_eq!(text, "step 0\nstep 1\nstep 2\nstep 3\n");
    assert!(checked(AFTER_THE_SNAPSHOT) > after_snapshot);
    // Its position was one this journal gave out, by the runtime check.
    assert!(checked(GIVEN_OUT) > given);

    client.shutdown(&session).await.unwrap();
}

#[tokio::test]
async fn projects_keep_their_state_and_their_sessions() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let project = dir.path().join("my-analysis");
    std::fs::create_dir_all(&project).unwrap();
    let project_path = project.to_string_lossy().into_owned();
    let state_dir = dir.path().join("state");

    let first = TestDaemon::start(&state_dir).await;
    let session = {
        let client = first.client().await;
        // A trailing slash names the same project.
        let opened = client
            .open_project(&format!("{project_path}/"))
            .await
            .unwrap();
        assert_eq!(opened.path, project_path);
        assert_eq!(opened.name, "my-analysis");
        assert!(opened.state.is_null());
        // A project opened for the first time starts nothing until trusted.
        assert!(!opened.trusted);
        client.trust_folder(&project_path).await.unwrap();
        client
            .save_project_state(&project_path, serde_json::json!({"tabs": ["a.qmd"]}))
            .await
            .unwrap();
        let info: sandhill_proto::SessionInfo = client
            .call(sandhill_proto::Call::StartSession {
                kernel: "python3".into(),
                cwd: Some(project_path.clone()),
                project: Some(project_path.clone()),
            })
            .await
            .unwrap();
        assert_eq!(info.project.as_deref(), Some(project_path.as_str()));
        info.id
    };
    first.stop();

    // After a daemon restart the project, its state and its session's tag
    // are all still there.
    let second = TestDaemon::start(&state_dir).await;
    let mut client = second.client().await;
    let recent = client.list_recent_projects().await.unwrap();
    assert_eq!(recent.len(), 1);
    assert!(recent[0].exists);
    let reopened = client.open_project(&project_path).await.unwrap();
    assert_eq!(reopened.state, serde_json::json!({"tabs": ["a.qmd"]}));
    let sessions = client.list_sessions().await.unwrap();
    let tagged = sessions.iter().find(|s| s.id == session).unwrap();
    assert_eq!(tagged.project.as_deref(), Some(project_path.as_str()));
    let (events, _) = run(&mut client, &session, "import os; print(os.getcwd())").await;
    assert!(stdout_of(&events).contains("my-analysis"));

    client.forget_project(&project_path).await.unwrap();
    assert!(client.list_recent_projects().await.unwrap().is_empty());
    assert!(
        project.is_dir(),
        "forgetting a project must not touch its files"
    );
    client.shutdown(&session).await.unwrap();
}

/// Runs queued behind one that fails still finish, so the session doesn't
/// look busy forever (kernels abort them, or run them).
#[tokio::test]
async fn runs_queued_behind_an_error_finish() {
    let installed = common::installed(&["python3", "ir"]).await;
    for (kernel, fails) in [("python3", "raise ValueError('x')"), ("ir", "stop('x')")] {
        if !installed.contains(&kernel) {
            continue;
        }
        let dir = common::tempdir().unwrap();
        let daemon = TestDaemon::start(dir.path()).await;
        let mut client = daemon.client().await;
        let session = client.start_session(kernel, None).await.unwrap().id;
        client.subscribe(&session, None).await.unwrap();
        let mut left = Vec::new();
        for code in ["1", fails, "2", "3"] {
            left.push(client.execute(&session, code, None).await.unwrap().run);
        }
        while !left.is_empty() {
            let event = tokio::time::timeout(Duration::from_secs(20), client.next_event())
                .await
                .unwrap_or_else(|_| panic!("{kernel}: {} runs never finished", left.len()))
                .unwrap();
            if event.msg_type == EVENT_RUN_FINISHED {
                left.retain(|run| Some(run.as_str()) != event.run.as_deref());
            }
        }
        let sessions = client.list_sessions().await.unwrap();
        assert_eq!(
            sessions
                .iter()
                .find(|s| s.id == session)
                .unwrap()
                .pending_runs,
            0
        );
        client.shutdown(&session).await.unwrap();
    }
}

/// Clearing a cell's outputs leaves the cell out of `file_outputs` (so
/// reopening the notebook shows it empty) until it runs again.
#[tokio::test]
async fn cleared_cells_have_no_outputs_until_run_again() {
    if !have_kernel("python3").await {
        return;
    }
    let dir = common::tempdir().unwrap();
    let doc = dir.path().join("cleared.ipynb");
    std::fs::write(&doc, "{}").unwrap();
    let path = doc.to_string_lossy().into_owned();
    let daemon = TestDaemon::start(&dir.path().join("state")).await;
    let mut client = daemon.client().await;
    let session = client.start_session("python3", None).await.unwrap().id;
    run_cell(&mut client, &session, "print('one')", cell(&doc, "c1")).await;
    run_cell(&mut client, &session, "print('two')", cell(&doc, "c2")).await;
    let cells = |outputs: sandhill_proto::FileOutputs| {
        outputs
            .cells
            .into_iter()
            .map(|c| c.cell_id)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        cells(client.file_outputs(&path).await.unwrap()),
        ["c1", "c2"]
    );

    let cleared = client.clear_cell_outputs(&path, &["c1"]).await.unwrap();
    assert_eq!(cleared, 1);
    assert_eq!(cells(client.file_outputs(&path).await.unwrap()), ["c2"]);

    run_cell(&mut client, &session, "print('again')", cell(&doc, "c1")).await;
    let outputs = client.file_outputs(&path).await.unwrap();
    assert_eq!(outputs.cells[1].cell_id, "c1");
    assert_eq!(outputs.cells[1].outputs[0]["text"], "again\n");
    // The output checks are complete. Stop this test's kernel without
    // depending on how long Python takes to exit gracefully.
    let _: serde_json::Value = client.call(Call::ForceStop { session }).await.unwrap();
}

/// A Guide step's "Missing R packages" are asked again of the R that runs
/// the step: its session while it runs (its own libraries say where they
/// would go), else the project's R. Nothing is installed.
#[tokio::test]
async fn checks_a_guide_steps_missing_r_packages_where_the_step_runs() {
    use sandhill_proto::{InstallTarget, KernelspecInfo, MissingPackage, MissingPackages};

    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(&dir.path().join("state")).await;
    let mut client = daemon.client().await;
    let kernels: Vec<KernelspecInfo> = client.call(Call::ListKernelspecs).await.unwrap();
    let Some(kernel) = kernels
        .iter()
        .find(|kernel| kernel.language.eq_ignore_ascii_case("r"))
    else {
        skips::test(skips::kernel("R"));
        return;
    };
    let project = dir.path().join("analysis");
    let library = dir.path().join("guide-library");
    std::fs::create_dir(&project).unwrap();
    std::fs::create_dir(&library).unwrap();
    let project = project.to_string_lossy().into_owned();
    let check = |session: Option<String>, packages: &[&str]| Call::MissingGuidePackages {
        project: project.clone(),
        session,
        packages: packages.iter().map(|name| (*name).to_string()).collect(),
    };
    let expected = vec![MissingPackage {
        import: "sandhillnotapkg".into(),
        package: "sandhillnotapkg".into(),
    }];
    // What isn't an R package's name never reaches R.
    for bad in [&["fgsea\"); quit(\""][..], &[]] {
        let refused = client.call::<MissingPackages>(check(None, bad)).await;
        assert!(refused.is_err(), "{bad:?}");
    }
    let from_files: MissingPackages = client
        .call(check(None, &["utils", "sandhillnotapkg"]))
        .await
        .unwrap();
    assert_eq!(from_files.language, "r");
    assert_eq!(from_files.missing, expected);
    let session: sandhill_proto::SessionInfo = client
        .call(Call::StartSession {
            kernel: kernel.name.clone(),
            cwd: Some(project.clone()),
            project: Some(project.clone()),
        })
        .await
        .unwrap();
    let library = library.canonicalize().unwrap();
    let path = serde_json::to_string(&library).unwrap();
    let (_, finished) = run(
        &mut client,
        &session.id,
        &format!(".libPaths(c({path}, .libPaths()))"),
    )
    .await;
    assert_eq!(finished.status, "ok");
    let from_session: MissingPackages = client
        .call(check(
            Some(session.id.clone()),
            &["utils", "sandhillnotapkg"],
        ))
        .await
        .unwrap();
    assert_eq!(from_session.missing, expected);
    let InstallTarget::R {
        library: chosen, ..
    } = &from_session.target
    else {
        panic!("not R: {:?}", from_session.target);
    };
    assert_eq!(
        std::fs::canonicalize(chosen).unwrap(),
        library,
        "the session's first library it can write to"
    );
    let all_there: MissingPackages = client
        .call(check(Some(session.id.clone()), &["utils", "stats"]))
        .await
        .unwrap();
    assert!(all_there.missing.is_empty());
    client.shutdown(&session.id).await.unwrap();
}

#[tokio::test]
async fn finds_missing_packages_in_files_and_real_sessions() {
    use sandhill_proto::{KernelspecInfo, MissingPackage, MissingPackages};

    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(&dir.path().join("state")).await;
    let mut client = daemon.client().await;
    let kernels: Vec<KernelspecInfo> = client.call(Call::ListKernelspecs).await.unwrap();
    let expected = vec![MissingPackage {
        import: "sandhillnotapkg".into(),
        package: "sandhillnotapkg".into(),
    }];
    for (language, file, source, fails) in [
        (
            "r",
            "analysis.R",
            "library(utils)\nlibrary(sandhillnotapkg)",
            "library(sandhillnotapkg)",
        ),
        (
            "python",
            "analysis.ipynb",
            "import ipykernel\nimport json\nimport beside_notebook\nimport sandhillnotapkg",
            "import sandhillnotapkg",
        ),
    ] {
        let Some(kernel) = kernels
            .iter()
            .find(|kernel| kernel.language.eq_ignore_ascii_case(language))
        else {
            skips::part(
                format!("with {}", skips::kernel_name(language)),
                skips::kernel(language),
            );
            continue;
        };
        let path = dir.path().join(file);
        let text = if language == "python" {
            std::fs::write(dir.path().join("beside_notebook.py"), "value = 1\n").unwrap();
            serde_json::json!({
                "metadata": { "kernelspec": { "name": kernel.name, "language": language } },
                "cells": [{ "cell_type": "code", "source": source }],
            })
            .to_string()
        } else {
            source.into()
        };
        std::fs::write(&path, text).unwrap();
        let path = path.to_string_lossy().into_owned();
        let check = |session| Call::MissingPackages {
            path: path.clone(),
            kernel: Some(kernel.name.clone()),
            session,
            project: None,
        };
        let from_files: MissingPackages = client.call(check(None)).await.unwrap();
        assert_eq!(from_files.language, language);
        assert_eq!(from_files.missing, expected);
        let session = client
            .start_session(&kernel.name, dir.path().to_str())
            .await
            .unwrap()
            .id;
        let from_session: MissingPackages =
            client.call(check(Some(session.clone()))).await.unwrap();
        assert_eq!(from_session.missing, expected);
        let (events, finished) = run(&mut client, &session, fails).await;
        assert_eq!(finished.status, "error");
        let error = events
            .iter()
            .find(|event| event.msg_type == "error")
            .unwrap();
        let error = format!(
            "{}: {}",
            error.content["ename"].as_str().unwrap(),
            error.content["evalue"].as_str().unwrap()
        );
        let from_error: MissingPackages = client
            .call(Call::MissingInError {
                session: session.clone(),
                error,
            })
            .await
            .unwrap();
        assert_eq!(from_error.missing, expected);
        assert_eq!(from_error.target, from_session.target);
        if language == "python" {
            let (events, finished) =
                run(&mut client, &session, "import ipykernel.sandhillnotapkg").await;
            assert_eq!(finished.status, "error");
            let error = events
                .iter()
                .find(|event| event.msg_type == "error")
                .unwrap();
            let error = format!(
                "{}: {}",
                error.content["ename"].as_str().unwrap(),
                error.content["evalue"].as_str().unwrap()
            );
            let from_error: MissingPackages = client
                .call(Call::MissingInError {
                    session: session.clone(),
                    error,
                })
                .await
                .unwrap();
            assert!(
                from_error.missing.is_empty(),
                "ipykernel itself is installed"
            );
        }
        client.shutdown(&session).await.unwrap();
        if language == "r" {
            let project = dir.path().join("restricted");
            std::fs::create_dir(&project).unwrap();
            let marker = project.join("profile-ran");
            let r_path = serde_json::to_string(&marker).unwrap();
            std::fs::write(
                project.join(".Rprofile"),
                format!("writeLines('ran', {r_path})"),
            )
            .unwrap();
            let path = project.join(file);
            std::fs::write(&path, source).unwrap();
            let from_files: MissingPackages = client
                .call(Call::MissingPackages {
                    path: path.to_string_lossy().into_owned(),
                    kernel: Some(kernel.name.clone()),
                    session: None,
                    project: Some(project.to_string_lossy().into_owned()),
                })
                .await
                .unwrap();
            assert_eq!(from_files.missing, expected);
            assert!(
                !marker.exists(),
                "a file scan can't run an untrusted R profile"
            );
        }
    }
}

/// How many times this test program has checked the runtime rule `name`
/// (`sandhill_proto::checks`): a broken rule stops the program, so a count
/// that rose says the check ran and held.
fn checked(name: &str) -> u64 {
    sandhill_proto::checks::checked(name)
}

const ANSWERED_IN_ORDER: &str =
    "a kernel answers requests in order, so a reply to a later request means earlier runs ended";
const COUNTS_RISE: &str = "run counts never go down within a session";
const EVENTS_IN_ORDER: &str = "a session's events go out in position order";
const RUN_IDS: &str =
    "every event of a run carries that run's id, and the run belongs to the session that sent it";
const FIRST_CODE: &str = "the code each new kernel runs first succeeds (its reply is never read)";
const UNREAPED: &str =
    "a child the daemon hasn't reaped keeps its process number, so signalling it is safe";
const KILLED_AS_CHILD: &str =
    "on macOS a kernel is killed only as the daemon's own unreaped child, never by a saved number";
const ONE_LAUNCH: &str = "a session id names one kernel launch for its whole life";
const BLOB_NAMED_BY_HASH: &str = "a saved output's bytes always hash to its name";
const GIVEN_OUT: &str = "a subscription starts from a position this journal gave out";
const AFTER_THE_SNAPSHOT: &str = "a snapshot taken at position N, plus the events after N, gives every output exactly once, in order";

/// The runtime checks on a session's replies and events, driven by each
/// kernel: runs queued behind a slow one, a quiet one and a failing one are
/// answered in order, their counts never go down, every event goes out in
/// position order and names a run of its own session, and the code the
/// kernel ran at start succeeded. Python also prints after its run ended.
#[tokio::test]
async fn queued_runs_keep_the_session_rules() {
    let before = [
        ANSWERED_IN_ORDER,
        COUNTS_RISE,
        EVENTS_IN_ORDER,
        RUN_IDS,
        FIRST_CODE,
    ]
    .map(checked);
    let installed = common::installed(&["python3", "ir", "ark"]).await;
    for (kernel, slow, fails) in [
        (
            "python3",
            "import time\ntime.sleep(1)\nprint('TP53')",
            "raise ValueError('ACTB')",
        ),
        ("ir", "Sys.sleep(1); print('TP53')", "stop('ACTB')"),
        ("ark", "Sys.sleep(1); print('TP53')", "stop('ACTB')"),
    ] {
        if !installed.contains(&kernel) {
            continue;
        }
        let dir = common::tempdir().unwrap();
        let daemon = TestDaemon::start(dir.path()).await;
        let mut client = daemon.client().await;
        let session = client
            .start_session(kernel, dir.path().to_str())
            .await
            .unwrap()
            .id;
        client.subscribe(&session, Some(0)).await.unwrap();
        let mut runs = vec![client.execute(&session, slow, None).await.unwrap().run];
        runs.push(client.execute_quietly(&session, "1").await.unwrap().run);
        for code in ["'GAPDH'", fails, "'MYC'"] {
            runs.push(client.execute(&session, code, None).await.unwrap().run);
        }
        let mut left = runs.clone();
        let mut events = Vec::new();
        while !left.is_empty() {
            let event = tokio::time::timeout(TIMEOUT, client.next_event())
                .await
                .unwrap_or_else(|_| panic!("{kernel}: {} runs never finished", left.len()))
                .unwrap();
            if event.msg_type == EVENT_RUN_FINISHED {
                left.retain(|run| Some(run.as_str()) != event.run.as_deref());
            }
            events.push(event);
        }
        if kernel == "python3" {
            // Printed by a timer after its run ended: the event still
            // carries that run's id.
            let late = client
                .execute(
                    &session,
                    "import threading\nthreading.Timer(0.5, lambda: print('GAPDH late', flush=True)).start()",
                    None,
                )
                .await
                .unwrap()
                .run;
            runs.push(late.clone());
            let printed = loop {
                let event = tokio::time::timeout(TIMEOUT, client.next_event())
                    .await
                    .expect("python3: the late output never came")
                    .unwrap();
                let late_text = event.msg_type == "stream"
                    && event.content["text"]
                        .as_str()
                        .is_some_and(|t| t.contains("GAPDH late"));
                events.push(event.clone());
                if late_text {
                    break event;
                }
            };
            assert_eq!(printed.run.as_deref(), Some(late.as_str()), "{printed:?}");
        }
        assert!(
            events.windows(2).all(|pair| pair[0].seq < pair[1].seq),
            "{kernel}: events out of order"
        );
        for event in &events {
            assert_eq!(event.session, session, "{event:?}");
            if let Some(run) = &event.run {
                assert!(runs.contains(run), "{kernel}: a foreign run: {event:?}");
            }
        }
        client.shutdown(&session).await.unwrap();
    }
    if installed.is_empty() {
        return;
    }
    let after = [
        ANSWERED_IN_ORDER,
        COUNTS_RISE,
        EVENTS_IN_ORDER,
        RUN_IDS,
        FIRST_CODE,
    ]
    .map(checked);
    for (name, (before, after)) in [
        ANSWERED_IN_ORDER,
        COUNTS_RISE,
        EVENTS_IN_ORDER,
        RUN_IDS,
        FIRST_CODE,
    ]
    .iter()
    .zip(before.iter().zip(after))
    {
        assert!(after > *before, "the rule was never checked: {name}");
    }
}
