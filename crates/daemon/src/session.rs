//! One kernel session: an actor that owns the kernel connection, journals
//! every output, and tracks when each run finishes.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use jupyter_protocol::{
    CommClose, CommId, CommOpen, CompleteRequest, ExecuteRequest, ExecutionState, Header,
    InputReply, InspectRequest, InterruptRequest, IsCompleteReplyStatus, IsCompleteRequest,
    JupyterMessage, JupyterMessageContent, KernelInfoRequest, ReplyStatus, ShutdownRequest,
    UnknownMessage,
};
use sandhill_proto::{
    CELLMAP_BUSY, CellRef, CompletionReply, EVENT_INPUT_REPLY, EVENT_INPUT_REQUEST,
    EVENT_RUN_FINISHED, EVENT_RUN_STARTED, EVENT_SESSION_ENDED, EVENT_VIEW, Event, InspectReply,
    IsCompleteReply, RunFinished, RunStarted, SessionStatus, rule,
};
use serde_json::json;
use tokio::process::Child;
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::journal::{Journal, NewRun, SessionRecord, now_ms};
use crate::kernel::{self, KernelConnection, KernelMsg};
use crate::shown_app::App;
use crate::sidecar::QuartoRun;
use crate::{redraw, startup, view, viewer};

/// IOPub message types that are outputs and get journaled.
const JOURNALED: &[&str] = &[
    "stream",
    "display_data",
    "update_display_data",
    "execute_input",
    "execute_result",
    "error",
    "clear_output",
];

/// A runtime check (`sandhill_proto::checks`) on outputs and run ids.
const RUN_ID_RULE: &str =
    "every event of a run carries that run's id, and the run belongs to the session that sent it";

const STARTUP_TIMEOUT: Duration = Duration::from_secs(60);
const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);
/// ipykernel can wait ten seconds for an output flush after acknowledging shutdown.
const SHUTDOWN_EXIT_GRACE: Duration = Duration::from_secs(15);
/// How long a kernel has to stop of itself before a run in it is interrupted.
const SHUTDOWN_INTERRUPT: Duration = Duration::from_secs(1);
const LIVENESS_INTERVAL: Duration = Duration::from_secs(2);
/// How long after the kernel took a run up its Stop interrupts it: Python and
/// Ark drop an interrupt that comes between the two.
const STOP_AFTER: Duration = Duration::from_millis(500);
/// How long a stopped run has to end before it is interrupted again: R
/// drops an interrupt while a program it started runs.
const STOP_AGAIN: Duration = Duration::from_secs(2);
const COMPLETION_TIMEOUT: Duration = Duration::from_secs(2);
const IS_COMPLETE_TIMEOUT: Duration = Duration::from_secs(1);
/// A checked question's bound: the kernel's second, then the checker's own
/// start (Python imports IPython) and answer.
const CHECKED_TIMEOUT: Duration = Duration::from_secs(20);
const ARK_LSP_TIMEOUT: Duration = Duration::from_secs(5);
const LANGUAGE_SEND_TIMEOUT: Duration = Duration::from_millis(100);
/// Why a session ended whose kernel was found gone.
const EXITED: &str = "kernel process exited";
/// How a run ended whose reply never came.
const UNKNOWN: &str = "unknown";
/// How long a kernel that can't be reached is given to be gone: its
/// connection closes a moment before its process has ended.
const ENDING: Duration = Duration::from_secs(1);
/// How long after a kernel dropped a quiet run it is asked again, and after
/// each further time as much longer: the kernel may still be dropping.
const ASK_AGAIN: Duration = Duration::from_millis(20);
/// How often it is asked again before it ends as dropped.
const ASKED_AGAIN: u32 = 10;

/// When code sent to a session may run.
enum When {
    /// After what is queued.
    Queued,
    /// Only while no code runs or waits, else not at all.
    Idle,
    /// The same, and only if no code was taken since the session had taken
    /// this many runs ([`SessionHandle::taken`]).
    IdleSince(u64),
}

enum Command {
    /// Answered only while the kernel lives.
    Look {
        reply: oneshot::Sender<()>,
    },
    Execute {
        code: String,
        cell: Option<CellRef>,
        document: Option<QuartoRun>,
        quiet: bool,
        when: When,
        by: Option<String>,
        reply: oneshot::Sender<Result<RunStarted>>,
    },
    Complete {
        code: String,
        cursor_pos: usize,
        deadline: tokio::time::Instant,
        reply: oneshot::Sender<Result<CompletionReply>>,
    },
    Inspect {
        code: String,
        cursor_pos: usize,
        deadline: tokio::time::Instant,
        reply: oneshot::Sender<Result<InspectReply>>,
    },
    IsComplete {
        code: String,
        deadline: tokio::time::Instant,
        /// The checker answers if the kernel can't (see
        /// [`SessionHandle::is_complete`]).
        checked: bool,
        reply: oneshot::Sender<IsCompleteReply>,
    },
    StartArkLsp {
        deadline: tokio::time::Instant,
        reply: oneshot::Sender<Result<u16>>,
    },
    /// Answers with the app that the interrupted run serves, if it does.
    Interrupt {
        /// Only for this app, while its run goes on.
        again: Option<Arc<App>>,
        reply: oneshot::Sender<Result<Option<Arc<App>>>>,
    },
    Stop {
        run: String,
        reply: oneshot::Sender<()>,
    },
    Input {
        value: String,
        reply: oneshot::Sender<Result<()>>,
    },
    Shutdown {
        reply: oneshot::Sender<Result<()>>,
    },
    Force {
        reply: oneshot::Sender<Result<()>>,
    },
}

/// What a new session belongs to and starts with, besides its kernel and
/// folder.
#[derive(Debug, Default, Clone)]
pub struct Start {
    /// The project's folder. R starts there so its `.Rprofile` and
    /// `.Renviron` apply, and kernels of the environments inside it count.
    pub project: Option<String>,
    /// Variables from the project's env files.
    pub env: Vec<(String, String)>,
    /// Started for a Guide or an explored table ([`sandhill_proto::Call::GuideSession`]).
    pub guide: bool,
}

/// Handle held by the daemon. Dropping it does not stop the kernel.
pub struct SessionHandle {
    pub id: String,
    language: String,
    commands: mpsc::Sender<Command>,
    events: broadcast::Sender<Event>,
    task: JoinHandle<()>,
    /// How many runs the session has taken that may have changed it.
    taken: Arc<AtomicU64>,
}

impl SessionHandle {
    /// Starts a new kernel and waits until it is ready for code.
    ///
    /// A kernel is given free ports to bind, and they are only its own once
    /// it has: something else (another kernel starting, any connection going
    /// out) can take one in between. That says nothing against the kernel,
    /// so it is started again with other ports.
    pub async fn start(
        journal: Arc<Journal>,
        kernels_dir: &Path,
        kernel: &str,
        cwd: &Path,
        start: Start,
    ) -> Result<SessionHandle> {
        let mut tries = 0;
        loop {
            let attempt =
                Self::start_once(journal.clone(), kernels_dir, kernel, cwd, start.clone()).await;
            match attempt {
                Err(err) if tries < 2 && err.to_string().contains("Address already in use") => {
                    tracing::info!("a kernel's port was taken before it bound it; starting again");
                    tries += 1;
                }
                done => return done,
            }
        }
    }

    async fn start_once(
        journal: Arc<Journal>,
        kernels_dir: &Path,
        kernel: &str,
        cwd: &Path,
        start: Start,
    ) -> Result<SessionHandle> {
        let root = start
            .project
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| p.is_dir());
        let found =
            kernel::find_named(kernel, root.as_deref(), kernel::own_folder(kernels_dir)).await?;
        let found_spec = found.dir.kernelspec.clone();
        let spec = &found.dir.kernelspec;
        let language = spec.language.clone();
        let ark = crate::kernel_versions::engine(spec) == Some("Ark");
        // R reads `.Rprofile` and `.Renviron` in the folder it starts in,
        // which is how renv loads a project's library: start it in the
        // project's folder, then move to `cwd`.
        let start_in = match &root {
            Some(root) if crate::cells::normalize_language(&language) == "r" => root,
            _ => cwd,
        };
        let interrupt_mode = spec
            .interrupt_mode
            .clone()
            .unwrap_or_else(|| "signal".to_string());
        let id = uuid::Uuid::new_v4().simple().to_string();
        let client_session = uuid::Uuid::new_v4().to_string();
        let mut record = SessionRecord {
            id: id.clone(),
            kernel: kernel.to_string(),
            language,
            cwd: cwd.to_string_lossy().into_owned(),
            connection_file: kernel::connection_path(kernels_dir, &id),
            client_session: client_session.clone(),
            pid: None,
            interrupt_mode,
            status: SessionStatus::Starting,
            created_ms: now_ms(),
            ended_ms: None,
            project: start.project,
            language_version: None,
        };
        // Before it is listed, so that nobody sees it without its mark.
        if start.guide {
            journal.mark_guide_session(&id)?;
        }
        // Reserve the journal row before spawning so even a failed write
        // leaves no kernel outside the resource inventory.
        journal.insert_session(&record)?;
        let launched = match kernel::launch(found, start_in, &start.env, kernels_dir, &id).await {
            Ok(launched) => launched,
            Err(err) => {
                end_session(&journal, &id, "kernel failed to launch");
                let _ = std::fs::remove_file(&record.connection_file);
                return Err(err);
            }
        };

        record.pid = Some(launched.pid);
        let mut child = launched.child;
        let (tx, mut rx) = mpsc::channel(1024);
        let started = async {
            journal.set_session_pid(&id, launched.pid)?;
            // The kernel binds its ports a moment after it starts, and
            // connecting earlier fails, so retry until it is listening.
            // A kernel that exits stops the wait at once: connecting to
            // ports nobody listens on can take a long time to fail.
            let mut conn = loop {
                let attempt =
                    kernel::connect(&launched.connection_info, &client_session, None, tx.clone());
                let connected = tokio::select! {
                    connected = attempt => connected,
                    status = child.wait() => bail!("kernel exited during startup ({})", status?),
                };
                match connected {
                    Ok(conn) => break conn,
                    Err(err) => {
                        tracing::debug!("kernel not listening yet: {err}");
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                }
            };
            let version = wait_until_ready(&mut conn, &mut rx).await?;
            let mut prelude = None;
            let chdir = (start_in != cwd).then_some(cwd);
            if let Some(code) = startup::code(&record.language, chdir) {
                let msg = quietly(&code);
                prelude = Some(msg.header.msg_id.clone());
                conn.shell.send(msg).await?;
            }
            let version = version.filter(|v| !v.is_empty());
            journal.mark_session_ready(&id, version.as_deref())?;
            anyhow::Ok((conn, version, prelude))
        };
        let (conn, version, prelude) = match tokio::time::timeout(STARTUP_TIMEOUT, started).await {
            Ok(Ok(started)) => started,
            failure => {
                if let Some(pid) = child.id() {
                    // Only an unreaped child still pins the group; under
                    // bubblewrap the kernel also has its own group.
                    if let Some(kernel) = kernel::kernel_pid(pid, record.pid) {
                        kernel::kill_process_group(kernel);
                    }
                    kernel::kill_process_group(pid);
                }
                if matches!(
                    tokio::time::timeout(SHUTDOWN_GRACE, child.wait()).await,
                    Ok(Ok(_))
                ) {
                    end_session(&journal, &id, "kernel could not get ready");
                    let _ = std::fs::remove_file(&record.connection_file);
                }
                let log = kernels_dir.join(format!("{id}.log"));
                let reason = match failure {
                    Ok(Err(err)) => err.to_string(),
                    _ => "kernel did not respond in time".to_string(),
                };
                // What the kernel printed says why, more often than not.
                match kernel::log_tail(&log, 12) {
                    Some(said) => bail!(
                        "{reason}. The kernel said:\n{said}\n(kernel log: {})",
                        log.display()
                    ),
                    None => bail!("{reason} (kernel log: {})", log.display()),
                }
            }
        };
        record.status = SessionStatus::Running;
        record.language_version = version;
        let begin = Begin {
            child: Some(child),
            kernel: crate::lifecycle::recorded_kernel(&record.connection_file),
            prelude,
            ark,
            checker: Some(crate::checker::Source::Started(crate::checker::Kernel {
                spec: found_spec,
                env: start.env,
                project: root,
            })),
            ..Begin::default()
        };
        Ok(Self::spawn(record, journal, conn, rx, begin))
    }

    /// Reconnects to a kernel that kept running while the daemon was down.
    /// Fails (and marks the session ended, and what ran in it) if the kernel
    /// is gone, or goes meanwhile.
    pub async fn reattach(
        journal: Arc<Journal>,
        mut record: SessionRecord,
    ) -> Result<SessionHandle> {
        let identity = crate::lifecycle::recorded_kernel(&record.connection_file);
        if identity.is_none() && record.pid.is_some_and(kernel::pid_alive) {
            // Leave a legacy row visible in resource inventory as
            // unverified. A live PID alone cannot supply its birth identity.
            bail!("kernel ownership is unverified");
        }
        // The ports of a kernel that is ending close before its process is
        // gone, and a closed port is asked again for ever.
        let process = identity.clone();
        let ends = async {
            match &process {
                Some(kernel) => gone(kernel).await,
                None => std::future::pending().await,
            }
        };
        let attempt = async {
            // The process recorded at start, by birth as well as PID: a
            // kernel that exited may have its PID reused by any program.
            let identity = identity.context("no kernel ownership record")?;
            anyhow::ensure!(identity.alive(), "kernel process {} is gone", identity.pid);
            let saved = kernel::read_saved_connection(&record.connection_file)?;
            let info = saved.info;
            // IRkernel answers nothing, its heartbeat neither, while it runs
            // code: the process above is it, and its run ends in its time.
            let runs_code = !journal.unfinished_runs(&record.id)?.is_empty();
            if !runs_code && !kernel::heartbeat(&info, Duration::from_secs(5)).await {
                bail!("kernel does not answer its heartbeat");
            }
            let ark = match saved.sandhill_kernel {
                Some(details) => details.engine.as_deref() == Some("Ark"),
                // Older connection files can still have a verified process.
                None => {
                    crate::cells::normalize_language(&record.language) == "r"
                        && identity
                            .program()
                            .is_some_and(|path| path.file_stem().is_some_and(|name| name == "ark"))
                }
            };
            let (tx, rx) = mpsc::channel(1024);
            let mut before = None;
            if ark {
                let now = uuid::Uuid::new_v4().to_string();
                journal.set_client_session(&record.id, &now)?;
                before = Some(std::mem::replace(&mut record.client_session, now));
            }
            let conn =
                kernel::connect(&info, &record.client_session, before.as_deref(), tx).await?;
            // Give the IOPub subscription a moment to take effect so output
            // from a cell that is still running is not missed.
            tokio::time::sleep(Duration::from_millis(300)).await;
            anyhow::Ok((conn, rx, identity, ark))
        };
        let taken = tokio::select! {
            taken = attempt => taken,
            () = ends => Err(anyhow!("its kernel process ended")),
        };
        match taken {
            Ok((mut conn, rx, identity, ark)) => {
                rule!(
                    "a session id names one kernel launch for its whole life",
                    record.pid.is_none_or(|pid| pid == identity.pid),
                    "session {} recorded kernel {:?}, adopting {}",
                    record.id,
                    record.pid,
                    identity.pid
                );
                // The ownership file might have been written just before
                // the previous daemon could save the PID and Ready status.
                if record.pid != Some(identity.pid) {
                    journal.set_session_pid(&record.id, identity.pid)?;
                    record.pid = Some(identity.pid);
                }
                if record.status == SessionStatus::Starting {
                    journal.mark_session_ready(&record.id, record.language_version.as_deref())?;
                    record.status = SessionStatus::Running;
                }
                let mut runs = HashMap::new();
                let unfinished = journal.unfinished_runs(&record.id)?;
                for (at, run) in unfinished.iter().enumerate() {
                    // The kernel is in the oldest, which it took up before
                    // this daemon listened: Stop reaches that one's code. A
                    // later one says so itself.
                    let stop = Stopping {
                        busy: (at == 0).then(tokio::time::Instant::now),
                        ..Stopping::default()
                    };
                    runs.insert(
                        run.msg_id.clone(),
                        RunState {
                            recovered: true,
                            stop,
                            ..RunState::new(run.id.clone(), 0)
                        },
                    );
                }
                let asking = open_question(&journal, &unfinished);
                // Shell requests are handled in order, so when this reply
                // arrives every earlier run has finished.
                let probe = JupyterMessage::new(KernelInfoRequest {}, None);
                let probe_id = probe.header.msg_id.clone();
                // Not sent when the kernel is ending. The session goes on
                // until its process is gone, and asks again until then.
                let probe_dropped = conn.shell.send(probe).await.is_err();
                let checker = crate::checker::Source::Adopted {
                    kernel: record.kernel.clone(),
                    project: record
                        .project
                        .as_deref()
                        .map(PathBuf::from)
                        .filter(|p| p.is_dir()),
                };
                let begin = Begin {
                    runs,
                    probe_id: Some(probe_id),
                    probe_dropped,
                    ark,
                    asking,
                    kernel: Some(identity),
                    checker: Some(checker),
                    ..Begin::default()
                };
                Ok(Self::spawn(record, journal, conn, rx, begin))
            }
            Err(err) => {
                if let Err(err) = end_runs(&journal, &record.id) {
                    tracing::error!("cannot end the runs of {}: {err:#}", record.id);
                }
                end_session(
                    &journal,
                    &record.id,
                    &format!("lost while sandhilld was down: {err}"),
                );
                Err(err)
            }
        }
    }

    fn spawn(
        record: SessionRecord,
        journal: Arc<Journal>,
        conn: KernelConnection,
        kernel_rx: mpsc::Receiver<KernelMsg>,
        begin: Begin,
    ) -> SessionHandle {
        let (commands, command_rx) = mpsc::channel(64);
        let (events, _) = broadcast::channel(1024);
        let id = record.id.clone();
        let language = record.language.clone();
        let started_with = begin.prelude.clone();
        let taken = Arc::new(AtomicU64::new(0));
        let checker = begin.checker.map(|source| {
            let kernels = record
                .connection_file
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default();
            crate::checker::Checker::new(source, kernels, &id)
        });
        let actor = Actor {
            sidecars: SidecarUpdates::start(journal.clone()),
            record,
            journal,
            conn,
            kernel_rx,
            command_rx,
            events: events.clone(),
            child: begin.child,
            kernel: begin.kernel,
            runs: begin.runs,
            probe_id: begin.probe_id,
            probe_dropped: begin.probe_dropped,
            prelude: begin.prelude,
            busy: None,
            ark: begin.ark,
            completions: HashMap::new(),
            inspections: HashMap::new(),
            completeness_checks: HashMap::new(),
            checker,
            lsp_starts: HashMap::new(),
            asking: begin.asking,
            started_with,
            taken: taken.clone(),
            next_order: 1,
            last_count: 0,
            published: Cell::new(0),
            over: false,
        };
        let task = tokio::spawn(actor.run());
        SessionHandle {
            id,
            language,
            commands,
            events,
            task,
            taken,
        }
    }

    /// Queues code. A `quiet` run stays out of the kernel's history and
    /// execution count: it is a tool looking around, not the user's code. An
    /// error in it doesn't cancel the runs queued after it, and when one in
    /// the user's code cancels it, it is asked again. `by` names the agent
    /// that ran the code, if one did. `document` is the Quarto document
    /// `cell` is a chunk of, as its editor holds it.
    pub async fn execute(
        &self,
        code: String,
        cell: Option<CellRef>,
        quiet: bool,
        by: Option<String>,
        document: Option<QuartoRun>,
    ) -> Result<RunStarted> {
        let (reply, rx) = oneshot::channel();
        let over = || refused(&self.language, quiet);
        self.send(Command::Execute {
            code,
            cell,
            document,
            quiet,
            when: When::Queued,
            by,
            reply,
        })
        .await
        .map_err(|_| over())?;
        rx.await.map_err(|_| over())?
    }

    /// How many runs the session has taken so far, all but the map's own
    /// quiet reads, which change nothing.
    pub(crate) fn taken(&self) -> u64 {
        self.taken.load(Ordering::Acquire)
    }

    /// Runs the user's code only if the session is still as it was when it
    /// had taken `taken` runs: idle, and nothing was run since.
    pub(crate) async fn execute_if_unchanged(
        &self,
        code: String,
        taken: u64,
    ) -> Result<RunStarted> {
        let (reply, rx) = oneshot::channel();
        self.send(Command::Execute {
            code,
            cell: None,
            document: None,
            quiet: false,
            when: When::IdleSince(taken),
            by: None,
            reply,
        })
        .await?;
        rx.await.map_err(|_| ended())?
    }

    /// A quiet read that must never queue behind the user's code. The
    /// session actor checks this when it takes the command off its queue.
    pub(crate) async fn execute_quiet_read(&self, code: String) -> Result<RunStarted> {
        let (reply, rx) = oneshot::channel();
        self.send(Command::Execute {
            code,
            cell: None,
            document: None,
            quiet: true,
            when: When::Idle,
            by: None,
            reply,
        })
        .await?;
        rx.await.map_err(|_| ended())?
    }

    /// Requests live-kernel completion without executing or recording code.
    /// Cursor offsets are Unicode scalar positions, as required by Jupyter.
    pub async fn complete(&self, code: String, cursor_pos: usize) -> Result<CompletionReply> {
        let deadline = tokio::time::Instant::now() + COMPLETION_TIMEOUT;
        let (reply, rx) = oneshot::channel();
        tokio::time::timeout_at(deadline, async {
            self.send(Command::Complete {
                code,
                cursor_pos,
                deadline,
                reply,
            })
            .await?;
            rx.await.map_err(|_| ended())?
        })
        .await
        .context("kernel completion timed out")?
    }

    /// Requests live-kernel introspection (detail level 0) at a cursor, like
    /// `complete`: never executes or records code. Offsets are Unicode scalars.
    pub async fn inspect(&self, code: String, cursor_pos: usize) -> Result<InspectReply> {
        let deadline = tokio::time::Instant::now() + COMPLETION_TIMEOUT;
        let (reply, rx) = oneshot::channel();
        tokio::time::timeout_at(deadline, async {
            self.send(Command::Inspect {
                code,
                cursor_pos,
                deadline,
                reply,
            })
            .await?;
            rx.await.map_err(|_| ended())?
        })
        .await
        .context("kernel inspection timed out")?
    }

    /// Checks a Console draft, bounding both queueing and the kernel reply.
    /// `checked` (Juanjose, 2026-12-17, Q1458 B): while the kernel is busy,
    /// or doesn't answer within its second, the session's checker answers
    /// (`checker`), given its own time to start. When it can't: "busy" while
    /// the kernel is busy, or when the checker's time ran out, else
    /// "unknown".
    pub async fn is_complete(&self, code: String, checked: bool) -> IsCompleteReply {
        let now = tokio::time::Instant::now();
        let deadline = now + IS_COMPLETE_TIMEOUT;
        let (reply, rx) = oneshot::channel();
        let asked = async {
            self.send(Command::IsComplete {
                code,
                deadline,
                checked,
                reply,
            })
            .await
            .ok()?;
            rx.await.ok()
        };
        if checked {
            return tokio::time::timeout_at(now + CHECKED_TIMEOUT, asked)
                .await
                .ok()
                .flatten()
                .unwrap_or(IsCompleteReply::Busy);
        }
        tokio::time::timeout_at(deadline, asked)
            .await
            .ok()
            .flatten()
            .unwrap_or(IsCompleteReply::Unknown)
    }

    /// Starts Ark's built-in language server on the daemon's loopback interface.
    /// The caller owns the returned TCP connection and LSP lifecycle.
    pub async fn start_ark_lsp(&self) -> Result<u16> {
        let deadline = tokio::time::Instant::now() + ARK_LSP_TIMEOUT;
        let (reply, rx) = oneshot::channel();
        tokio::time::timeout_at(deadline, async {
            self.send(Command::StartArkLsp { deadline, reply }).await?;
            rx.await.map_err(|_| ended())?
        })
        .await
        .context("Ark language server startup timed out")?
    }

    /// Interrupts what runs, or what was sent to run as soon as the kernel is
    /// in its code. An app that drops the interrupt is interrupted again,
    /// after this returns (`shown_app`).
    pub async fn interrupt(&self) -> Result<()> {
        let (reply, rx) = oneshot::channel();
        let again = None;
        self.send(Command::Interrupt { again, reply }).await?;
        let Some(app) = rx.await.map_err(|_| ended())?? else {
            return Ok(());
        };
        let commands = self.commands.clone();
        tokio::spawn(async move {
            app.follow(async || {
                let (reply, rx) = oneshot::channel();
                let again = Some(app.clone());
                let sent = commands.send(Command::Interrupt { again, reply }).await;
                sent.is_ok() && matches!(rx.await, Ok(Ok(Some(_))))
            })
            .await;
        });
        Ok(())
    }

    /// Stops `run`, one of this session's, at any moment of it: also when
    /// the kernel hasn't taken it up yet, when it would drop an interrupt.
    /// Returns at once; the run then ends as any does. Nothing happens to
    /// a run that has ended, or to the ones after it.
    pub async fn stop_run(&self, run: &str) -> Result<()> {
        let (reply, rx) = oneshot::channel();
        let run = run.to_owned();
        self.send(Command::Stop { run, reply }).await?;
        rx.await.map_err(|_| ended())
    }

    /// Answers the question the running code asked.
    pub async fn input(&self, value: String) -> Result<()> {
        let (reply, rx) = oneshot::channel();
        self.send(Command::Input { value, reply }).await?;
        rx.await.map_err(|_| ended())?
    }

    pub async fn shutdown(&self) -> Result<()> {
        let (reply, rx) = oneshot::channel();
        self.send(Command::Shutdown { reply }).await?;
        rx.await.map_err(|_| ended())?
    }

    pub async fn force_stop(&self) -> Result<()> {
        let (reply, rx) = oneshot::channel();
        self.send(Command::Force { reply }).await?;
        rx.await.map_err(|_| ended())?
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    pub fn is_running(&self) -> bool {
        !self.task.is_finished()
    }

    /// Whether R or Python still lives, by a look at its process now. The
    /// session of one that has ended is over from here on.
    pub(crate) async fn lives(&self) -> bool {
        let (reply, rx) = oneshot::channel();
        self.send(Command::Look { reply }).await.is_ok() && rx.await.is_ok()
    }

    /// Stops managing the kernel without touching it, as if the daemon had
    /// exited. A later [`SessionHandle::reattach`] picks it up again.
    pub fn detach(&self) {
        self.task.abort();
    }

    pub(crate) async fn detach_wait(&self) {
        self.task.abort();
        while !self.task.is_finished() {
            tokio::task::yield_now().await;
        }
    }

    async fn send(&self, command: Command) -> Result<()> {
        self.commands.send(command).await.map_err(|_| ended())
    }
}

fn ended() -> anyhow::Error {
    anyhow!("the session has ended")
}

/// Why a run isn't taken in a session that is over: in words for the user
/// who pressed Run, and which the app knows it by; `quiet` for a read of
/// Sandhill's own.
fn refused(language: &str, quiet: bool) -> anyhow::Error {
    if quiet {
        ended()
    } else {
        anyhow!(sandhill_proto::not_run(language))
    }
}

/// What a session's actor starts with besides its connection.
#[derive(Default)]
struct Begin {
    /// The kernel process, when this daemon started it.
    child: Option<Child>,
    /// Runs that were going when the daemon restarted, and the request that
    /// tells when they are done.
    runs: HashMap<String, RunState>,
    probe_id: Option<String>,
    /// That request couldn't be sent.
    probe_dropped: bool,
    /// The code run at start (see `startup`).
    prelude: Option<String>,
    ark: bool,
    /// The question a run was waiting on when the daemon restarted.
    asking: Option<Asking>,
    /// The kernel process, by birth as well as PID. `child` is another one
    /// where the kernel has a parent of its own (see `kernel::launch`), and
    /// none when this daemon adopted the kernel after a restart.
    kernel: Option<crate::lifecycle::ProcessIdentity>,
    /// What the Console's checker starts from.
    checker: Option<crate::checker::Source>,
}

struct RunState {
    run_id: String,
    /// When it was sent among this daemon's runs of the session, for the
    /// rule that a kernel answers them in order.
    order: u64,
    /// `(status, execution_count)` from `execute_reply`.
    reply: Option<(String, Option<u64>)>,
    /// Saw `status: idle` on IOPub for this run.
    idle: bool,
    /// Started before a daemon restart; its reply may never arrive.
    recovered: bool,
    /// A tool's run: a question from it is answered by interrupting it.
    quiet: bool,
    /// A tool's code, to ask it again.
    code: String,
    /// It may not wait behind the user's code ([`When::Idle`]).
    idle_only: bool,
    /// How often the kernel dropped it before it ran, and when it is asked
    /// again.
    dropped: u32,
    again: Option<tokio::time::Instant>,
    stop: Stopping,
    /// The app it goes on serving.
    app: Option<Arc<App>>,
}

impl RunState {
    fn new(run_id: String, order: u64) -> Self {
        Self {
            run_id,
            order,
            reply: None,
            idle: false,
            recovered: false,
            quiet: false,
            code: String::new(),
            idle_only: false,
            dropped: 0,
            again: None,
            stop: Stopping::default(),
            app: None,
        }
    }
}

/// What stopping a run goes by.
#[derive(Default)]
struct Stopping {
    /// It is interrupted until it ends (`SessionHandle::stop_run`).
    asked: bool,
    /// It is interrupted once, as soon as the kernel is in its code
    /// (`SessionHandle::interrupt`).
    once: bool,
    /// The kernel got an interrupt while the run was with it, which can cost
    /// the run its answer.
    hit: bool,
    /// When the kernel took the run up (`status: busy`), and when it was
    /// done with it (`status: idle`).
    busy: Option<tokio::time::Instant>,
    idle: Option<tokio::time::Instant>,
    interrupted: Option<tokio::time::Instant>,
}

impl Stopping {
    /// When something is next to be done for a run being stopped that has
    /// not answered: the interrupt, once the kernel is in its code; or the
    /// run's end, as ipykernel gives no answer to a run whose interrupt
    /// came right before or after its code.
    fn due(&self) -> Option<tokio::time::Instant> {
        match (self.idle, self.interrupted) {
            (Some(idle), _) if self.asked || self.hit => Some(idle + STOP_AGAIN),
            (None, Some(last)) if self.asked => Some(last + STOP_AGAIN),
            (None, None) if self.asked || self.once => Some(self.busy? + STOP_AFTER),
            _ => None,
        }
    }

    /// The kernel is in the run's code, as far as its Stop goes.
    fn in_code(&self) -> bool {
        let taken_up = |busy: tokio::time::Instant| busy.elapsed() >= STOP_AFTER;
        self.idle.is_none() && self.busy.is_some_and(taken_up)
    }
}

/// The error of code holding a NUL character (pasted, or in a file), for an R
/// or Python session; `None` for other code or other languages. Such code
/// never reaches the kernel: Ark 0.1.252 ends its session on a NUL ("embedded
/// nul in string"), in a run or an is-complete question, and ipykernel never
/// answers a run holding one. It fails at once instead, with the error R (as
/// Ark shows a syntax error) or Python gives such code, and the line the NUL
/// is on, as it can't be seen (Juanjose, 2026-12-18).
fn nul_error(language: &str, code: &str) -> Option<serde_json::Value> {
    let at = code.find('\0')?;
    let line = code[..at].matches('\n').count() + 1;
    match crate::cells::normalize_language(language).as_str() {
        "r" => {
            let said = format!("Error:\n! Syntax error: unexpected nul character on line {line}");
            Some(json!({ "ename": "", "evalue": said, "traceback": [said] }))
        }
        "python" => {
            let said = format!("source code string cannot contain null bytes (line {line})");
            Some(json!({
                "ename": "SyntaxError",
                "evalue": said,
                "traceback": [format!("SyntaxError: {said}")],
            }))
        }
        _ => None,
    }
}

/// An answer to a question the code asked, as the kernel gets it: in R
/// without NUL characters, which an R string can't hold and on which Ark
/// 0.1.252 ends its session; they can't be seen, so R gets what was shown
/// (Juanjose, 2026-12-18). Python takes them as they are.
fn answer_for(language: &str, value: String) -> String {
    if value.contains('\0') && crate::cells::normalize_language(language) == "r" {
        value.replace('\0', "")
    } else {
        value
    }
}

/// How a run ends, once it has (`None` until then): with its reply's status
/// and count when its idle status came too; or, for a run started before a
/// daemon restart, as "unknown" once it is idle, since its reply went to
/// the daemon instance that sent the request.
fn run_end(
    reply: Option<&(String, Option<u64>)>,
    idle: bool,
    recovered: bool,
) -> Option<(&str, Option<u64>)> {
    match (reply, idle, recovered) {
        (Some((status, count)), true, _) => Some((status.as_str(), *count)),
        (None, true, true) => Some((UNKNOWN, None)),
        _ => None,
    }
}

/// A question the running code asked, waiting for the user's answer.
struct Asking {
    /// The `msg_id` of the run's execute request.
    msg_id: String,
    run_id: String,
    prompt: String,
    password: bool,
    /// The kernel's `input_request` header, the parent of the answer.
    header: Header,
}

struct PendingLanguage<T> {
    reply: oneshot::Sender<T>,
    deadline: tokio::time::Instant,
}

/// An is-complete question sent to the kernel; `checked` holds its draft
/// when the checker answers if the kernel doesn't in time.
struct PendingCheck {
    reply: oneshot::Sender<IsCompleteReply>,
    deadline: tokio::time::Instant,
    checked: Option<String>,
}

/// Save on one worker per session. Many output messages for the same
/// finished run can arrive during a write, so keep at most one pending
/// update per run. Dropping the session lets the worker finish its queue.
struct SidecarUpdates {
    pending: Arc<Mutex<HashSet<String>>>,
    wake: mpsc::Sender<()>,
}

impl SidecarUpdates {
    fn start(journal: Arc<Journal>) -> Self {
        let pending = Arc::new(Mutex::new(HashSet::new()));
        let (wake, mut changes) = mpsc::channel(1);
        tokio::spawn({
            let pending = pending.clone();
            async move {
                while changes.recv().await.is_some() {
                    let runs: HashSet<String> = std::mem::take(&mut *pending.lock().unwrap());
                    let journal = journal.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        for run in runs {
                            if let Err(err) = crate::sidecar::record_run(&journal, &run) {
                                tracing::warn!("cannot save outputs of run {run}: {err:#}");
                            }
                        }
                    })
                    .await;
                }
            }
        });
        Self { pending, wake }
    }

    fn queue(&self, run: &str) {
        self.pending.lock().unwrap().insert(run.to_owned());
        let _ = self.wake.try_send(());
    }
}

struct Actor {
    sidecars: SidecarUpdates,
    record: SessionRecord,
    journal: Arc<Journal>,
    conn: KernelConnection,
    kernel_rx: mpsc::Receiver<KernelMsg>,
    command_rx: mpsc::Receiver<Command>,
    events: broadcast::Sender<Event>,
    child: Option<Child>,
    /// See `Begin::kernel`.
    kernel: Option<crate::lifecycle::ProcessIdentity>,
    /// Keyed by the `msg_id` of the execute request.
    runs: HashMap<String, RunState>,
    /// The question asked after a daemon restart, until it is answered: by
    /// then every run from before it is over.
    probe_id: Option<String>,
    /// The kernel dropped that question behind a run that was stopped or
    /// failed, so it is to be asked again.
    probe_dropped: bool,
    /// The `msg_id` of the code run at start (see `startup`), whose
    /// messages stay out of the journal: IRkernel echoes even silent code.
    prelude: Option<String>,
    /// The request the kernel is busy with, for messages that name none:
    /// Ark opens its comms without a parent.
    busy: Option<String>,
    /// Derived from the actual launch spec, not the user-visible kernel name.
    ark: bool,
    completions: HashMap<String, PendingLanguage<Result<CompletionReply>>>,
    inspections: HashMap<String, PendingLanguage<Result<InspectReply>>>,
    completeness_checks: HashMap<String, PendingCheck>,
    /// The Console's checker (`checker`); dropped with the actor, which
    /// stops it.
    checker: Option<crate::checker::Checker>,
    lsp_starts: HashMap<String, PendingLanguage<Result<u16>>>,
    asking: Option<Asking>,
    /// What the runtime checks remember (`sandhill_proto::checks`); nothing
    /// else reads them. The `msg_id` of the code run at start, kept after
    /// `prelude` is cleared, the order of the next run, the highest run
    /// count seen and the last position published.
    started_with: Option<String>,
    /// [`SessionHandle::taken`].
    taken: Arc<AtomicU64>,
    next_order: u64,
    last_count: u64,
    published: Cell<i64>,
    /// The session has ended, and the actor with it.
    over: bool,
}

impl Actor {
    async fn run(mut self) {
        let mut liveness = tokio::time::interval(LIVENESS_INTERVAL);
        loop {
            let language_deadline = self
                .completions
                .values()
                .map(|pending| pending.deadline)
                .chain(self.inspections.values().map(|pending| pending.deadline))
                .chain(
                    self.completeness_checks
                        .values()
                        .map(|pending| pending.deadline),
                )
                .chain(self.lsp_starts.values().map(|pending| pending.deadline))
                .min()
                .unwrap_or_else(|| tokio::time::Instant::now() + STARTUP_TIMEOUT);
            let stop_due = self.stop_due();
            let again_due = self.runs.values().filter_map(|run| run.again).min();
            tokio::select! {
                Some(msg) = self.kernel_rx.recv() => self.on_kernel_message(msg).await,
                command = self.command_rx.recv() => match command {
                    Some(Command::Shutdown { reply }) => {
                        let result = self.shutdown().await;
                        let stopped = result.is_ok();
                        let _ = reply.send(result);
                        if stopped {
                            return;
                        }
                    }
                    Some(Command::Force { reply }) => {
                        let result = self.force_stop().await;
                        let stopped = result.is_ok();
                        let _ = reply.send(result);
                        if stopped {
                            return;
                        }
                    }
                    Some(command) => self.on_command(command).await,
                    // The daemon dropped the handle; keep the kernel running.
                    None => return,
                },
                _ = tokio::time::sleep_until(language_deadline) => self.expire_language_requests(),
                () = async {
                    match stop_due {
                        Some(due) => tokio::time::sleep_until(due).await,
                        None => std::future::pending().await,
                    }
                } => self.stop_runs().await,
                () = async {
                    match again_due {
                        Some(due) => tokio::time::sleep_until(due).await,
                        None => std::future::pending().await,
                    }
                } => self.ask_again().await,
                _ = liveness.tick() => {
                    if !self.found_dead() && self.probe_dropped {
                        self.probe_again().await;
                    }
                }
            }
            if self.over {
                return;
            }
        }
    }

    /// Whether the kernel has ended since its process was last looked at.
    /// Then the session is over.
    fn found_dead(&mut self) -> bool {
        let dead = self.kernel_ended();
        if dead {
            self.finish(EXITED);
        }
        dead
    }

    async fn on_command(&mut self, command: Command) {
        match command {
            Command::Look { reply } => {
                if !self.found_dead() {
                    let _ = reply.send(());
                }
            }
            Command::Execute {
                code,
                cell,
                document,
                quiet,
                when,
                by,
                reply,
            } => {
                // Given to a kernel that has ended, the run would be lost.
                if self.found_dead() {
                    let _ = reply.send(Err(refused(&self.record.language, quiet)));
                    return;
                }
                let changed = matches!(
                    when,
                    When::IdleSince(taken) if taken != self.taken.load(Ordering::Acquire)
                );
                if changed
                    || !matches!(when, When::Queued)
                        && (self.runs.values().any(|run| !run.quiet)
                            || self
                                .busy
                                .as_ref()
                                .is_some_and(|id| !self.runs.contains_key(id))
                            || self.probe_id.is_some()
                            || self.prelude.is_some())
                {
                    let _ = reply.send(Err(anyhow!(CELLMAP_BUSY)));
                    return;
                }
                let idle_only = matches!(when, When::Idle);
                if !idle_only {
                    self.taken.fetch_add(1, Ordering::AcqRel);
                }
                let run = self.execute(code, cell, quiet, idle_only, by, document);
                let _ = reply.send(run.await);
            }
            Command::Complete {
                code,
                cursor_pos,
                deadline,
                reply,
            } => {
                if reply.is_closed() || deadline <= tokio::time::Instant::now() {
                    return;
                }
                if self.language_busy() {
                    let _ = reply.send(Err(anyhow!("kernel_busy: kernel busy")));
                    return;
                }
                let request = JupyterMessage::new(CompleteRequest { code, cursor_pos }, None);
                let id = request.header.msg_id.clone();
                match self.send_language(request, deadline).await {
                    Ok(()) => {
                        self.completions
                            .insert(id, PendingLanguage { reply, deadline });
                    }
                    Err(err) => {
                        let _ = reply.send(Err(err));
                    }
                }
            }
            Command::Inspect {
                code,
                cursor_pos,
                deadline,
                reply,
            } => {
                if reply.is_closed() || deadline <= tokio::time::Instant::now() {
                    return;
                }
                if self.language_busy() {
                    let _ = reply.send(Err(anyhow!("kernel_busy: kernel busy")));
                    return;
                }
                let request = JupyterMessage::new(
                    InspectRequest {
                        code,
                        cursor_pos,
                        detail_level: Some(0),
                    },
                    None,
                );
                let id = request.header.msg_id.clone();
                match self.send_language(request, deadline).await {
                    Ok(()) => {
                        self.inspections
                            .insert(id, PendingLanguage { reply, deadline });
                    }
                    Err(err) => {
                        let _ = reply.send(Err(err));
                    }
                }
            }
            Command::IsComplete {
                code,
                deadline,
                checked,
                reply,
            } => {
                if reply.is_closed() || deadline <= tokio::time::Instant::now() {
                    return;
                }
                // Never asked: Ark ends its session on a NUL.
                if nul_error(&self.record.language, &code).is_some() {
                    let _ = reply.send(IsCompleteReply::Invalid);
                    return;
                }
                // Started at the Console's first Enter, it is ready by the
                // time code runs and Enter is typed ahead.
                if let Some(checker) = &self.checker {
                    checker.warm();
                }
                if self.language_busy() {
                    self.not_asked(code, checked, true, reply);
                    return;
                }
                let request = JupyterMessage::new(IsCompleteRequest { code: code.clone() }, None);
                let id = request.header.msg_id.clone();
                if self.send_language(request, deadline).await.is_ok() {
                    self.completeness_checks.insert(
                        id,
                        PendingCheck {
                            reply,
                            deadline,
                            checked: checked.then_some(code),
                        },
                    );
                } else {
                    self.not_asked(code, checked, false, reply);
                }
            }
            Command::StartArkLsp { deadline, reply } => {
                if reply.is_closed() || deadline <= tokio::time::Instant::now() {
                    return;
                }
                if !self.ark {
                    let _ = reply.send(Err(anyhow!(
                        "ark_lsp_unsupported: R language service requires an Ark session; IRkernel and other kernels do not support positron.lsp"
                    )));
                    return;
                }
                if self.language_busy() {
                    let _ = reply.send(Err(anyhow!("kernel_busy: kernel busy")));
                    return;
                }
                if !self.lsp_starts.is_empty() {
                    let _ = reply.send(Err(anyhow!(
                        "Ark language server startup already in progress"
                    )));
                    return;
                }
                // Ark MIT, commit 4f88ecc8a7161e34ba036f933769ee7d274474cb:
                // amalthea/src/comm/server_comm.rs and socket/shell.rs.
                // Ark binds the port itself and acknowledges it on this comm.
                let id = uuid::Uuid::new_v4().to_string();
                let request = CommOpen {
                    comm_id: CommId(id.clone()),
                    target_name: "positron.lsp".into(),
                    data: serde_json::Map::from_iter([("ip_address".into(), json!("127.0.0.1"))]),
                    target_module: None,
                };
                match self
                    .send_language(JupyterMessage::new(request, None), deadline)
                    .await
                {
                    Ok(()) => {
                        self.lsp_starts
                            .insert(id, PendingLanguage { reply, deadline });
                    }
                    Err(err) => {
                        let _ = reply.send(Err(err));
                    }
                }
            }
            Command::Interrupt { again, reply } => {
                let app = self
                    .runs
                    .values()
                    .filter(|run| run.reply.is_none())
                    .find_map(|run| run.app.clone())
                    .filter(|app| again.as_ref().is_none_or(|asked| Arc::ptr_eq(app, asked)));
                let answer = if again.is_some() && app.is_none() || !self.interrupts_now() {
                    Ok(None)
                } else {
                    self.interrupt().await.map(|()| app)
                };
                let _ = reply.send(answer);
            }
            Command::Stop { run, reply } => {
                let run = self.runs.iter_mut().find(|(_, r)| r.run_id == run);
                if let Some((id, run)) = run {
                    run.stop.asked = true;
                    if run.again.is_some() {
                        let id = id.clone();
                        self.end_dropped(&id);
                    }
                }
                let _ = reply.send(());
            }
            Command::Input { value, reply } => {
                let _ = reply.send(self.answer(value).await);
            }
            Command::Shutdown { .. } | Command::Force { .. } => unreachable!("handled in run()"),
        }
    }

    fn language_busy(&self) -> bool {
        !self.runs.is_empty()
            || self.busy.is_some()
            || self.probe_id.is_some()
            || self.prelude.is_some()
    }

    /// An is-complete question the kernel can't answer now: "unknown", or
    /// for a `checked` one the checker's answer, which it sends itself.
    /// When the checker can't answer, "busy" says the kernel is (`busy`),
    /// so Enter waits for it; a kernel that was asked and is slow, or
    /// couldn't be asked, says "unknown", and the code runs as before.
    fn not_asked(
        &self,
        code: String,
        checked: bool,
        busy: bool,
        reply: oneshot::Sender<IsCompleteReply>,
    ) {
        let otherwise = if checked && busy {
            IsCompleteReply::Busy
        } else {
            IsCompleteReply::Unknown
        };
        match &self.checker {
            Some(checker) if checked => checker.check(code, otherwise, reply),
            _ => {
                let _ = reply.send(otherwise);
            }
        }
    }

    async fn send_language(
        &mut self,
        request: JupyterMessage,
        deadline: tokio::time::Instant,
    ) -> Result<()> {
        let send_deadline = deadline.min(tokio::time::Instant::now() + LANGUAGE_SEND_TIMEOUT);
        tokio::time::timeout_at(send_deadline, self.conn.shell.send(request))
            .await
            .context("kernel language request send timed out")??;
        Ok(())
    }

    fn expire_language_requests(&mut self) {
        let now = tokio::time::Instant::now();
        for (_, pending) in self
            .completions
            .extract_if(|_, pending| pending.deadline <= now || pending.reply.is_closed())
        {
            let _ = pending
                .reply
                .send(Err(anyhow!("kernel completion timed out")));
        }
        for (_, pending) in self
            .inspections
            .extract_if(|_, pending| pending.deadline <= now || pending.reply.is_closed())
        {
            let _ = pending
                .reply
                .send(Err(anyhow!("kernel inspection timed out")));
        }
        let expired: Vec<PendingCheck> = self
            .completeness_checks
            .extract_if(|_, pending| pending.deadline <= now || pending.reply.is_closed())
            .map(|(_, pending)| pending)
            .collect();
        for pending in expired {
            match pending.checked {
                Some(code) if !pending.reply.is_closed() => {
                    self.not_asked(code, true, false, pending.reply);
                }
                _ => {
                    let _ = pending.reply.send(IsCompleteReply::Unknown);
                }
            }
        }
        for (_, pending) in self
            .lsp_starts
            .extract_if(|_, pending| pending.deadline <= now || pending.reply.is_closed())
        {
            let _ = pending
                .reply
                .send(Err(anyhow!("Ark language server startup timed out")));
        }
    }

    async fn execute(
        &mut self,
        code: String,
        cell: Option<CellRef>,
        quiet: bool,
        idle_only: bool,
        by: Option<String>,
        document: Option<QuartoRun>,
    ) -> Result<RunStarted> {
        let run_id = uuid::Uuid::new_v4().simple().to_string();
        let cell = cell.map(|cell| CellRef {
            file: self.journal.file_now(&cell.file),
            ..cell
        });
        let source = cell.as_ref().and_then(|cell| {
            crate::sidecar::source_for_run(&self.journal, &self.record.id, cell, &code, document)
        });
        let source = source.as_ref();
        let figure = source.and_then(|s| s.figure);
        let msg = run_request(code.clone(), quiet, figure, self.ark);
        let msg_id = msg.header.msg_id.clone();
        let run = NewRun {
            cell: cell.as_ref(),
            quiet,
            by: by.as_deref(),
            quarto_source: source.map(|s| s.text.as_str()),
            part: source.and_then(|s| s.part.as_ref()),
        };
        self.journal
            .insert_run(&run_id, &self.record.id, &msg_id, &code, run)?;
        let order = self.next_order;
        self.next_order += 1;
        self.runs.insert(
            msg_id.clone(),
            RunState {
                quiet,
                code: if quiet { code.clone() } else { String::new() },
                idle_only,
                ..RunState::new(run_id.clone(), order)
            },
        );
        let mut started = json!({ "code": code, "cell": cell });
        if quiet {
            started["quiet"] = json!(true);
        }
        if let Some(by) = by {
            started["by"] = json!(by);
        }
        self.publish(Some(&run_id), EVENT_RUN_STARTED, started);
        if let Some(error) = nul_error(&self.record.language, &code) {
            // Never sent: the run fails at once, with the language's own
            // error, and the session goes on.
            self.publish(Some(&run_id), "error", error);
            if let Some(run) = self.runs.get_mut(&msg_id) {
                run.reply = Some(("error".into(), None));
                run.idle = true;
            }
            self.maybe_finish_run(&msg_id);
        } else {
            self.send_run(msg, quiet).await?;
        }
        Ok(RunStarted {
            run: run_id,
            msg_id,
        })
    }

    /// Sends a run to the kernel. A kernel that has just ended is found here
    /// first, as its process is only looked at now and then: the session is
    /// over then, before anyone hears that the run wasn't sent.
    async fn send_run(&mut self, msg: JupyterMessage, quiet: bool) -> Result<()> {
        let Err(err) = self.conn.shell.send(msg).await else {
            return Ok(());
        };
        let given_up = tokio::time::Instant::now() + ENDING;
        while !self.kernel_ended() {
            if tokio::time::Instant::now() > given_up {
                return Err(err.into());
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        self.finish(EXITED);
        Err(refused(&self.record.language, quiet))
    }

    /// When a run being stopped is next to be seen to, if one is.
    fn stop_due(&self) -> Option<tokio::time::Instant> {
        self.runs
            .values()
            .filter(|run| run.reply.is_none())
            .filter_map(|run| run.stop.due())
            .min()
    }

    /// Sees to the runs being stopped whose time has come (`Stopping::due`).
    async fn stop_runs(&mut self) {
        let now = tokio::time::Instant::now();
        let due: Vec<String> = self
            .runs
            .iter()
            .filter(|(_, run)| run.reply.is_none())
            .filter(|(_, run)| run.stop.due().is_some_and(|due| due <= now))
            .map(|(id, _)| id.clone())
            .collect();
        for id in due {
            let Some(run) = self.runs.get_mut(&id) else {
                continue;
            };
            if run.idle {
                run.reply = Some(("aborted".into(), None));
                self.maybe_finish_run(&id);
                continue;
            }
            run.stop.interrupted = Some(now);
            if let Err(err) = self.interrupt().await {
                tracing::warn!("cannot interrupt the run to stop: {err:#}");
            }
        }
    }

    /// Holds a run that the kernel dropped behind an error, before it ran any
    /// of it, to be asked again, if it is one of Sandhill's own, which has
    /// nothing to do with that error. The user's code stays dropped.
    fn held_to_ask_again(&mut self, msg_id: &str) -> bool {
        let Some(run) = self.runs.get_mut(msg_id) else {
            return false;
        };
        if !run.quiet || run.stop.asked || run.dropped == ASKED_AGAIN {
            return false;
        }
        run.dropped += 1;
        run.again = Some(tokio::time::Instant::now() + ASK_AGAIN * run.dropped);
        // Out of the kernel's order until it is sent.
        run.order = u64::MAX;
        true
    }

    /// Sends the dropped runs whose time has come again, each as the same
    /// run by another request.
    async fn ask_again(&mut self) {
        let now = tokio::time::Instant::now();
        let mut due: Vec<(tokio::time::Instant, String)> = self
            .runs
            .iter()
            .filter_map(|(id, run)| Some((run.again.filter(|due| *due <= now)?, id.clone())))
            .collect();
        due.sort();
        for (_, id) in due {
            let run = &self.runs[&id];
            if run.idle_only && self.runs.values().any(|run| !run.quiet) {
                self.end_dropped(&id);
                continue;
            }
            let msg = run_request(run.code.clone(), true, None, self.ark);
            let msg_id = msg.header.msg_id.clone();
            let sent = match self.journal.set_run_request(&run.run_id, &msg_id) {
                Ok(()) => self.send_run(msg, true).await,
                Err(err) => Err(err.into()),
            };
            if self.over {
                return;
            }
            if let Err(err) = sent {
                tracing::warn!("cannot ask a dropped run again: {err:#}");
                self.end_dropped(&id);
                continue;
            }
            let mut run = self.runs.remove(&id).unwrap();
            run.again = None;
            // What the kernel said of the dropped request (ipykernel also
            // says busy and idle for it) says nothing of this one.
            run.idle = false;
            run.stop = Stopping::default();
            run.order = self.next_order;
            self.next_order += 1;
            if !run.idle_only {
                self.taken.fetch_add(1, Ordering::AcqRel);
            }
            self.runs.insert(msg_id, run);
        }
    }

    /// Ends a run that the kernel dropped, and that isn't asked again.
    fn end_dropped(&mut self, id: &str) {
        if let Some(run) = self.runs.get_mut(id) {
            run.reply = Some(("aborted".into(), None));
            run.idle = true;
            self.maybe_finish_run(id);
        }
    }

    /// Whether an interrupt reaches code now. The user's run that the kernel
    /// isn't in yet gets it once it is; the code run at start is left to end.
    fn interrupts_now(&mut self) -> bool {
        let waits = |run: &&mut RunState| run.reply.is_none() && run.again.is_none();
        let next = self
            .runs
            .values_mut()
            .filter(waits)
            .min_by_key(|run| (run.quiet, run.order));
        let Some(next) = next else {
            return self.prelude.is_none();
        };
        if !next.stop.in_code() {
            next.stop.once = true;
        }
        self.runs.values().any(|run| run.stop.in_code())
    }

    async fn interrupt(&mut self) -> Result<()> {
        for run in self.runs.values_mut() {
            run.stop.once &= !run.stop.in_code();
            run.stop.hit = true;
        }
        if self.record.interrupt_mode == "message" {
            let msg = JupyterMessage::new(InterruptRequest {}, None);
            self.conn.control.send(msg).await?;
        } else if let Some(child) = &self.child {
            // An unreaped child's PID can't be reused. Under bubblewrap the
            // kernel is its child, which ends only after the kernel.
            let pid = child.id().context("the kernel process has exited")?;
            rule!(
                "a child the daemon hasn't reaped keeps its process number, so signalling it is safe",
                kernel::unreaped_child(pid),
                "interrupting {pid}"
            );
            let pid = kernel::kernel_pid(pid, self.record.pid).unwrap_or(pid);
            kernel::send_signal(pid, libc::SIGINT)?;
        } else {
            self.kernel
                .as_ref()
                .context("no kernel process recorded")?
                .interrupt()?;
        }
        Ok(())
    }

    /// Answers the open question: the prompt and the answer go into the
    /// run's output as a console would show them, then the kernel gets it.
    async fn answer(&mut self, value: String) -> Result<()> {
        let asking = self
            .asking
            .take()
            .context("nothing is being asked: the code isn't waiting for input")?;
        let value = answer_for(&self.record.language, value);
        let shown = if asking.password { "" } else { value.as_str() };
        self.publish(
            Some(&asking.run_id),
            "stream",
            json!({ "name": "stdout", "text": format!("{}{shown}\n", asking.prompt) }),
        );
        self.publish(Some(&asking.run_id), EVENT_INPUT_REPLY, json!({}));
        let mut reply = JupyterMessage::new(
            InputReply {
                value,
                status: ReplyStatus::Ok,
                error: None,
            },
            None,
        );
        reply.parent_header = Some(asking.header);
        Ok(self.conn.stdin.send(reply).await?)
    }

    async fn shutdown(&mut self) -> Result<()> {
        // A control request can stop IPython's event loops while its
        // first shell request is still starting, leaving it unable to exit.
        // Let our own startup code reach idle before asking it to stop.
        let ready = async {
            while self.prelude.is_some() && self.kernel_alive() {
                tokio::select! {
                    Some(msg) = self.kernel_rx.recv() => self.on_kernel_message(msg).await,
                    _ = tokio::time::sleep(Duration::from_millis(100)) => {}
                }
            }
        };
        tokio::time::timeout(SHUTDOWN_GRACE, ready)
            .await
            .context("The kernel is still getting ready. Try stopping it again in a moment.")?;
        let started = tokio::time::Instant::now();
        let mut deadline = started + SHUTDOWN_GRACE;
        let msg = JupyterMessage::new(ShutdownRequest { restart: false }, None);
        let request_id = msg.header.msg_id.clone();
        // A vanished/disconnected kernel must not hang management forever.
        let sent = match tokio::time::timeout_at(deadline, self.conn.control.send(msg)).await {
            Ok(Ok(())) => "sent",
            Ok(Err(_)) => "could not be sent",
            Err(_) => "timed out sending",
        };
        // A kernel in the middle of a run gets to the request only when the
        // run ends: interrupt it, as stopping the kernel gives the run up
        // anyway. An interrupt is not a kill, so this is still graceful. An
        // idle kernel is left alone: interrupting one that is already
        // shutting down can stop it shutting down.
        let busy = !self.runs.is_empty();
        let interrupt_at = tokio::time::Instant::now() + SHUTDOWN_INTERRUPT;
        let mut interrupted = !busy;
        let mut acknowledged = false;
        while self.kernel_alive() {
            let now = tokio::time::Instant::now();
            if !acknowledged
                && self.conn.shutdown_reply.borrow().as_deref() == Some(request_id.as_str())
            {
                acknowledged = true;
                deadline = now + SHUTDOWN_EXIT_GRACE;
            }
            if now >= deadline {
                break;
            }
            if !interrupted && now >= interrupt_at && !self.runs.is_empty() {
                interrupted = true;
                let _ = tokio::time::timeout_at(deadline, self.interrupt()).await;
            }
            tokio::select! {
                Some(msg) = self.kernel_rx.recv() => self.on_kernel_message(msg).await,
                _ = tokio::time::sleep_until(deadline.min(now + Duration::from_millis(100))) => {}
            }
        }
        if self.kernel_alive() {
            let response = if acknowledged { "acknowledged" } else { sent };
            bail!(
                "{}",
                not_stopped(response, busy, started.elapsed().as_secs_f32())
            );
        }
        // The process may exit immediately after sending its last output.
        // Give the socket readers time to hand off those messages before
        // closing out runs and recording the end of the session.
        let drained = async {
            while let Ok(Some(msg)) =
                tokio::time::timeout(Duration::from_millis(100), self.kernel_rx.recv()).await
            {
                self.on_kernel_message(msg).await;
            }
        };
        let _ = tokio::time::timeout(SHUTDOWN_GRACE, drained).await;
        self.finish("shut down");
        Ok(())
    }

    async fn force_stop(&mut self) -> Result<()> {
        if let Some(child) = self.child.as_mut() {
            // An unreaped child cannot have its PID reused.
            if let Some(pid) = child.id() {
                rule!(
                    "a child the daemon hasn't reaped keeps its process number, so signalling it is safe",
                    kernel::unreaped_child(pid),
                    "force stopping {pid}"
                );
                // Bubblewrap's kernel leads its own group, pinned while
                // bubblewrap, ending only after it, is unreaped.
                if let Some(kernel) = kernel::kernel_pid(pid, self.record.pid) {
                    kernel::kill_process_group(kernel);
                }
                // The retained, unreaped leader pins this process group.
                kernel::kill_process_group(pid);
            }
            child.start_kill()?;
            tokio::time::timeout(SHUTDOWN_GRACE, child.wait())
                .await
                .context("kernel did not exit after explicit force")??;
            self.finish("explicitly force stopped");
            Ok(())
        } else {
            bail!("no retained child handle; identity-checked termination required");
        }
    }

    /// Whether the kernel takes no more code. On Linux its process can have
    /// ended some seconds before `kernel_alive` is told: the last of its
    /// threads is still there while its memory is freed, or its own parent
    /// is.
    fn kernel_ended(&mut self) -> bool {
        !self.kernel_alive() || self.kernel.as_ref().is_some_and(|kernel| kernel.ended())
    }

    /// Whether anything of the kernel is left.
    fn kernel_alive(&mut self) -> bool {
        match (self.child.as_mut(), &self.kernel) {
            // Our own child: try_wait also reaps it, so it never lingers as a zombie.
            (Some(child), _) => matches!(child.try_wait(), Ok(None)),
            // Adopted: the same process, not just a live PID, which another
            // program may hold once the kernel exits.
            (None, Some(kernel)) => !kernel.ended(),
            (None, None) => false,
        }
    }

    async fn on_kernel_message(&mut self, msg: KernelMsg) {
        match msg {
            KernelMsg::IoPub(msg) => self.on_iopub(msg).await,
            KernelMsg::Shell(msg) => self.on_shell(msg),
            KernelMsg::Stdin(msg) => self.on_stdin(msg).await,
        }
    }

    /// A question from running code. The user's runs show it and wait for
    /// the answer; anything else (a tool's quiet run, the code run at
    /// start) is interrupted instead, as nobody would see the question.
    async fn on_stdin(&mut self, msg: JupyterMessage) {
        let JupyterMessageContent::InputRequest(request) = &msg.content else {
            return;
        };
        let parent = msg.parent_header.as_ref().map(|h| h.msg_id.clone());
        let run = parent
            .as_deref()
            .and_then(|p| self.runs.get(p).map(|run| (p, run)))
            .filter(|(_, run)| !run.quiet);
        let Some((msg_id, run)) = run else {
            tracing::info!("interrupting a question nobody sees: {:?}", request.prompt);
            if let Err(err) = self.interrupt().await {
                tracing::warn!("cannot interrupt the kernel's question: {err:#}");
            }
            return;
        };
        let asking = Asking {
            msg_id: msg_id.to_string(),
            run_id: run.run_id.clone(),
            prompt: request.prompt.clone(),
            password: request.password,
            header: msg.header.clone(),
        };
        self.publish(
            Some(&asking.run_id),
            EVENT_INPUT_REQUEST,
            json!({
                "prompt": asking.prompt,
                "password": asking.password,
                "header": msg.header,
            }),
        );
        self.asking = Some(asking);
    }

    async fn on_iopub(&mut self, msg: JupyterMessage) {
        let parent = msg.parent_header.as_ref().map(|h| h.msg_id.clone());
        match &msg.content {
            JupyterMessageContent::CommMsg(comm) => {
                if comm.data.get("msg_type").and_then(|value| value.as_str())
                    == Some("server_started")
                    && let Some(pending) = self.lsp_starts.remove(&comm.comm_id.0)
                {
                    let result = comm
                        .data
                        .get("content")
                        .and_then(|content| content.get("port"))
                        .and_then(|port| port.as_u64())
                        .and_then(|port| u16::try_from(port).ok())
                        .filter(|port| *port != 0)
                        .context("Ark language server returned an invalid TCP port");
                    let _ = pending.reply.send(result);
                    return;
                }
            }
            JupyterMessageContent::CommClose(comm) => {
                if let Some(pending) = self.lsp_starts.remove(&comm.comm_id.0) {
                    let _ = pending.reply.send(Err(anyhow!(
                        "Ark closed positron.lsp before its language server started"
                    )));
                    return;
                }
            }
            _ => {}
        }
        if let JupyterMessageContent::Status(status) = &msg.content {
            if status.execution_state == ExecutionState::Busy {
                // Once the probe reaches the shell, every earlier run has
                // finished. A slow probe reply can overlap graceful shutdown.
                if self.probe_id.is_some() && self.probe_id == parent {
                    self.finish_recovered_runs();
                }
                self.busy = parent.clone();
                if let Some(run) = parent.as_deref().and_then(|p| self.runs.get_mut(p)) {
                    run.stop.busy = Some(tokio::time::Instant::now());
                }
            } else if status.execution_state == ExecutionState::Idle && self.busy == parent {
                self.busy = None;
            }
            if status.execution_state == ExecutionState::Idle && parent == self.prelude {
                self.prelude = None;
            }
            if status.execution_state == ExecutionState::Idle && self.probe_dropped {
                self.probe_again().await;
            }
            if status.execution_state == ExecutionState::Idle
                && let Some(run) = parent.as_deref().and_then(|p| self.runs.get_mut(p))
            {
                run.idle = true;
                run.stop.idle = Some(tokio::time::Instant::now());
                self.maybe_finish_run(parent.as_deref().unwrap());
            }
            return;
        }
        let msg_type = msg.header.msg_type.as_str();
        if !JOURNALED.contains(&msg_type) && msg_type != "comm_open"
            || parent.is_some() && parent == self.prelude
        {
            return;
        }
        let run_id = parent.as_deref().and_then(|p| self.run_id_for(p));
        if run_id.is_none()
            && let Some(parent) = parent.as_deref()
        {
            rule!(
                RUN_ID_RULE,
                !self.runs.contains_key(parent)
                    && !matches!(
                        self.journal.run_by_msg_id(parent),
                        Ok(Some(run)) if run.session_id == self.record.id
                    ),
                "{msg_type} from run request {parent} has no run id"
            );
        }
        let content = match serde_json::to_value(&msg.content) {
            Ok(content) => content,
            Err(err) => return tracing::warn!("cannot serialize {msg_type}: {err}"),
        };
        if msg_type == "stream"
            && let Some((left, pages)) = content["text"].as_str().and_then(viewer::take)
        {
            let run_id = run_id.or_else(|| self.busy.as_deref().and_then(|p| self.run_id_for(p)));
            if !left.is_empty() {
                let mut content = content;
                content["text"] = serde_json::Value::String(left);
                self.publish(run_id.as_deref(), msg_type, content);
            }
            for viewer::Named { target, app } in pages {
                if app {
                    self.serves(parent.as_deref(), &target);
                }
                // Reads the page and the files beside it.
                let shown = tokio::task::spawn_blocking(move || viewer::display(&target))
                    .await
                    .unwrap_or_default();
                self.publish(run_id.as_deref(), "display_data", shown);
            }
            return;
        }
        let content = if matches!(msg_type, "display_data" | "execute_result") {
            if let Some(address) = viewer::app(&content) {
                self.serves(parent.as_deref(), address);
            }
            viewer::name(content)
        } else {
            content
        };
        if let Some((title, comm)) = view::request(msg_type, &content) {
            let run_id = run_id.or_else(|| self.busy.as_deref().and_then(|p| self.run_id_for(p)));
            self.publish(run_id.as_deref(), EVENT_VIEW, json!({ "title": title }));
            if let Some(comm) = comm {
                let close = CommClose {
                    comm_id: CommId(comm),
                    data: Default::default(),
                };
                if let Err(err) = self.conn.shell.send(JupyterMessage::new(close, None)).await {
                    tracing::warn!("cannot close the data explorer comm: {err}");
                }
            }
        } else if JOURNALED.contains(&msg_type) {
            self.publish(run_id.as_deref(), msg_type, content);
        }
    }

    /// The run that `parent` asked for goes on serving the app at `address`.
    fn serves(&mut self, parent: Option<&str>, address: &str) {
        let parent = parent.or(self.busy.as_deref());
        if let Some(run) = parent.and_then(|parent| self.runs.get_mut(parent)) {
            run.app = App::at(address).map(Arc::new);
        }
    }

    fn on_shell(&mut self, msg: JupyterMessage) {
        let Some(parent) = msg.parent_header.as_ref().map(|h| h.msg_id.clone()) else {
            return;
        };
        // Its answer says that the runs before it are over. IRkernel drops
        // this question too when one of them failed or was stopped, and says
        // so in a reply of another name (`kernel_reply`). It isn't done
        // dropping then, and would drop the user's next run: that run ends
        // with its idle status, which comes after.
        if self.probe_id.as_ref() == Some(&parent) {
            if matches!(msg.content, JupyterMessageContent::KernelInfoReply(_)) {
                self.probe_id = None;
                self.finish_recovered_runs();
            } else {
                self.probe_dropped = true;
            }
            return;
        }
        match msg.content {
            JupyterMessageContent::CompleteReply(reply) => {
                if let Some(pending) = self.completions.remove(&parent) {
                    let result = if reply.status == ReplyStatus::Ok {
                        Ok(CompletionReply {
                            matches: reply.matches,
                            cursor_start: reply.cursor_start,
                            cursor_end: reply.cursor_end,
                            metadata: serde_json::Value::Object(reply.metadata),
                        })
                    } else {
                        Err(anyhow!("kernel completion failed: {:?}", reply.error))
                    };
                    let _ = pending.reply.send(result);
                }
            }
            JupyterMessageContent::InspectReply(reply) => {
                if let Some(pending) = self.inspections.remove(&parent) {
                    let result = if reply.status == ReplyStatus::Ok {
                        serde_json::to_value(&reply.data)
                            .map(|data| InspectReply {
                                found: reply.found,
                                data,
                            })
                            .map_err(Into::into)
                    } else {
                        Err(anyhow!("kernel inspection failed: {:?}", reply.error))
                    };
                    let _ = pending.reply.send(result);
                }
            }
            JupyterMessageContent::IsCompleteReply(reply) => {
                if let Some(pending) = self.completeness_checks.remove(&parent)
                    && pending.deadline > tokio::time::Instant::now()
                {
                    let result = match reply.status {
                        IsCompleteReplyStatus::Complete => IsCompleteReply::Complete,
                        IsCompleteReplyStatus::Incomplete => IsCompleteReply::Incomplete {
                            indent: (!reply.indent.is_empty()).then_some(reply.indent),
                        },
                        IsCompleteReplyStatus::Invalid => IsCompleteReply::Invalid,
                        IsCompleteReplyStatus::Unknown => IsCompleteReply::Unknown,
                    };
                    let _ = pending.reply.send(result);
                }
            }
            JupyterMessageContent::ExecuteReply(reply) => {
                let status = serde_json::to_value(&reply.status)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_else(|| "unknown".to_string());
                let count = Some(reply.execution_count.0 as u64).filter(|&n| n > 0);
                rule!(
                    "the code each new kernel runs first succeeds (its reply is never read)",
                    self.started_with.as_deref() != Some(parent.as_str()) || status == "ok",
                    "{status}: {:?}",
                    reply.error
                );
                if cfg!(debug_assertions)
                    && let Some(run) = self.runs.get(&parent)
                    && !run.recovered
                {
                    let order = run.order;
                    rule!(
                        "a kernel answers requests in order, so a reply to a later request means earlier runs ended",
                        self.runs.values().all(|earlier| earlier.recovered
                            || earlier.order >= order
                            || earlier.reply.is_some()),
                        "run {order} answered before an earlier one"
                    );
                    if let Some(count) = count {
                        rule!(
                            "run counts never go down within a session",
                            count >= self.last_count,
                            "count {count} after {}",
                            self.last_count
                        );
                        self.last_count = count;
                    }
                }
                if status == "aborted" && self.held_to_ask_again(&parent) {
                    return;
                }
                if let Some(run) = self.runs.get_mut(&parent) {
                    // An aborted request (queued behind an error) runs no
                    // code, and IRkernel sends no idle status for it, so
                    // the reply alone ends the run.
                    if status == "aborted" {
                        run.idle = true;
                    }
                    run.reply = Some((status, count));
                    self.maybe_finish_run(&parent);
                }
            }
            _ => {}
        }
    }

    /// Asks the dropped question again: once the kernel is idle, or, should
    /// that status be missed, at the next look at the kernel.
    async fn probe_again(&mut self) {
        let probe = JupyterMessage::new(KernelInfoRequest {}, None);
        self.probe_id = Some(probe.header.msg_id.clone());
        self.probe_dropped = self.conn.shell.send(probe).await.is_err();
    }

    fn finish_recovered_runs(&mut self) {
        let recovered: Vec<String> = self
            .runs
            .iter()
            .filter(|(_, run)| run.recovered)
            .map(|(msg_id, _)| msg_id.clone())
            .collect();
        for msg_id in recovered {
            if let Some(run) = self.runs.get_mut(&msg_id) {
                run.idle = true;
                self.maybe_finish_run(&msg_id);
            }
        }
    }

    fn maybe_finish_run(&mut self, msg_id: &str) {
        let Some(run) = self.runs.get(msg_id) else {
            return;
        };
        let Some((status, count)) = run_end(run.reply.as_ref(), run.idle, run.recovered) else {
            return;
        };
        let status = status.to_string();
        let run = self.runs.remove(msg_id).unwrap();
        // A run that ends (interrupted, or failed) asks nothing any more.
        if self.asking.as_ref().is_some_and(|a| a.msg_id == msg_id) {
            self.asking = None;
        }
        if let Err(err) = self.journal.finish_run(&run.run_id, &status, count) {
            tracing::error!("cannot record end of run {}: {err}", run.run_id);
        }
        let content = RunFinished {
            status,
            execution_count: count,
        };
        self.publish(
            Some(&run.run_id),
            EVENT_RUN_FINISHED,
            serde_json::to_value(content).unwrap_or_default(),
        );
        self.sidecars.queue(&run.run_id);
    }

    fn run_id_for(&self, msg_id: &str) -> Option<String> {
        if let Some(run) = self.runs.get(msg_id) {
            return Some(run.run_id.clone());
        }
        self.journal
            .run_by_msg_id(msg_id)
            .ok()
            .flatten()
            .filter(|run| run.session_id == self.record.id)
            .map(|run| run.id)
    }

    fn publish(&self, run_id: Option<&str>, msg_type: &str, content: serde_json::Value) {
        match self
            .journal
            .append(&self.record.id, run_id, msg_type, content)
        {
            Ok(event) => {
                self.check_published(&event);
                if JOURNALED.contains(&msg_type)
                    && let Some(run) = run_id
                    && !self.runs.values().any(|active| active.run_id == run)
                {
                    self.sidecars.queue(run);
                }
                // No receivers is fine: the event is in the journal.
                let _ = self.events.send(event);
            }
            Err(err) => tracing::error!("cannot journal {msg_type}: {err}"),
        }
    }

    /// The rules every event this session sends keeps: positions in
    /// order, and a run's events name a run of this session.
    fn check_published(&self, event: &Event) {
        if !cfg!(debug_assertions) {
            return;
        }
        let before = self.published.replace(event.seq);
        rule!(
            "a session's events go out in position order",
            event.seq > before,
            "{} at {} after {before}",
            event.msg_type,
            event.seq
        );
        if let Some(run) = event.run.as_deref() {
            rule!(
                RUN_ID_RULE,
                self.runs.values().any(|active| active.run_id == run)
                    || self.journal.run_session(run).ok().flatten().as_deref()
                        == Some(self.record.id.as_str()),
                "{} names run {run} of another session",
                event.msg_type
            );
        }
    }

    fn finish(&mut self, reason: &str) {
        // Close out runs that will never get a reply.
        let pending: Vec<String> = self.runs.keys().cloned().collect();
        for msg_id in pending {
            if let Some(run) = self.runs.get_mut(&msg_id) {
                run.idle = true;
                run.recovered = true;
            }
            self.maybe_finish_run(&msg_id);
        }
        if let Some(event) = end_session(&self.journal, &self.record.id, reason) {
            self.check_published(&event);
            let _ = self.events.send(event);
        }
        let _ = std::fs::remove_file(&self.record.connection_file);
        self.over = true;
    }
}

/// The execute request of a run. A tool's `quiet` one must never leave the
/// session waiting for an answer, nor cancel the user's code when it fails.
/// `figure` is the size its plots are asked to have: the request says it, so
/// it holds for this run alone, however it ends. `ark`: the kernel is Ark.
fn run_request(
    code: String,
    quiet: bool,
    figure: Option<crate::qmd::Asked>,
    ark: bool,
) -> JupyterMessage {
    let request = ExecuteRequest {
        code,
        silent: false,
        store_history: !quiet,
        user_expressions: None,
        allow_stdin: !quiet,
        stop_on_error: !quiet,
    };
    let mut content = json!(request);
    redraw::ask(&mut content, figure, ark.then_some(redraw::ARK_INCH));
    let msg_type = "execute_request".into();
    JupyterMessage::new(UnknownMessage { msg_type, content }, None)
}

/// An execute request that runs `code` out of sight: no history, no
/// outputs, and no run in the journal.
fn quietly(code: &str) -> JupyterMessage {
    let request = ExecuteRequest {
        code: code.to_string(),
        silent: true,
        store_history: false,
        user_expressions: None,
        allow_stdin: false,
        stop_on_error: false,
    };
    JupyterMessage::new(request, None)
}

/// Sends `kernel_info_request` until a reply *and* a matching IOPub status
/// message arrive. Seeing IOPub traffic proves the subscription is live, so
/// no output from the first cell can be lost. Returns the language version
/// the reply gives.
pub(crate) async fn wait_until_ready(
    conn: &mut KernelConnection,
    rx: &mut mpsc::Receiver<KernelMsg>,
) -> Result<Option<String>> {
    loop {
        let request = JupyterMessage::new(KernelInfoRequest {}, None);
        let request_id = request.header.msg_id.clone();
        conn.shell.send(request).await?;
        let (mut reply, mut iopub_seen) = (None, false);
        let deadline = tokio::time::Instant::now() + Duration::from_millis(1000);
        while let Ok(Some(msg)) = tokio::time::timeout_at(deadline, rx.recv()).await {
            let (KernelMsg::IoPub(m) | KernelMsg::Shell(m) | KernelMsg::Stdin(m)) = &msg;
            let is_ours =
                m.parent_header.as_ref().map(|h| h.msg_id.as_str()) == Some(request_id.as_str());
            match &msg {
                KernelMsg::Shell(m) if is_ours => {
                    reply = Some(match &m.content {
                        JupyterMessageContent::KernelInfoReply(info) => {
                            Some(version_number(&info.language_info.version))
                        }
                        _ => None,
                    })
                }
                KernelMsg::IoPub(_) if is_ours => iopub_seen = true,
                _ => {}
            }
            if iopub_seen && let Some(version) = reply {
                return Ok(version);
            }
        }
    }
}

/// The number in a kernel's language version: Ark gives R's whole version
/// string, "R version 4.6.1 (2026-06-24)", where IRkernel gives "4.6.1".
fn version_number(said: &str) -> String {
    let start = said.find(|c: char| c.is_ascii_digit());
    let number = start.map(|start| {
        let rest = &said[start..];
        let end = rest
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(rest.len());
        rest[..end].trim_end_matches('.')
    });
    match number {
        Some(number) if number.contains('.') => number.to_string(),
        _ => said.trim().to_string(),
    }
}

/// Marks a session ended in the journal and records why.
/// Returns once the process has ended.
async fn gone(kernel: &crate::lifecycle::ProcessIdentity) {
    while kernel.alive() {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Ends the runs of a session whose kernel ended with no daemon there to
/// see it, as [`Actor::finish`] ends those of one that is watched. What they
/// had shown by then stays.
pub(crate) fn end_runs(journal: &Arc<Journal>, session_id: &str) -> Result<()> {
    let left = journal.unfinished_runs(session_id)?;
    if left.is_empty() {
        return Ok(());
    }
    let sidecars = SidecarUpdates::start(journal.clone());
    for run in left {
        let content = RunFinished {
            status: UNKNOWN.into(),
            execution_count: None,
        };
        journal.finish_run(&run.id, UNKNOWN, None)?;
        journal.append(
            session_id,
            Some(&run.id),
            EVENT_RUN_FINISHED,
            serde_json::to_value(content)?,
        )?;
        sidecars.queue(&run.id);
    }
    Ok(())
}

fn end_session(journal: &Journal, session_id: &str, reason: &str) -> Option<Event> {
    if let Err(err) = journal.set_session_status(session_id, SessionStatus::Ended) {
        tracing::error!("cannot mark session {session_id} ended: {err}");
    }
    journal
        .append(
            session_id,
            None,
            EVENT_SESSION_ENDED,
            json!({ "reason": reason }),
        )
        .map_err(|err| tracing::error!("cannot journal end of {session_id}: {err}"))
        .ok()
}

/// The question a run was left waiting on when the daemon stopped: its last
/// `input_request` with no answer after it.
fn open_question(journal: &Journal, unfinished: &[crate::journal::RunRecord]) -> Option<Asking> {
    for run in unfinished.iter().rev() {
        let events = journal.run_events(&run.id, i64::MAX).ok()?;
        let last = events
            .iter()
            .rev()
            .find(|(msg_type, _)| msg_type == EVENT_INPUT_REQUEST || msg_type == EVENT_INPUT_REPLY);
        let Some((EVENT_INPUT_REQUEST, asked)) = last.map(|(t, c)| (t.as_str(), c)) else {
            continue;
        };
        let header = serde_json::from_value(asked["header"].clone()).ok()?;
        return Some(Asking {
            msg_id: run.msg_id.clone(),
            run_id: run.id.clone(),
            prompt: asked["prompt"].as_str()?.to_string(),
            password: asked["password"].as_bool().unwrap_or(false),
            header,
        });
    }
    None
}

/// Why a kernel didn't stop gracefully, so a stop that fails only now and
/// then (seen on CI) can be told apart: a request that never got there, or
/// a kernel that got it and was slow to exit.
fn not_stopped(response: &str, busy: bool, seconds: f32) -> String {
    format!(
        "kernel did not stop gracefully; explicit force is required \
         (shutdown request {response}; {}; still running after {seconds:.1} s)",
        if busy {
            "a run was interrupted"
        } else {
            "it was idle"
        },
    )
}

#[cfg(test)]
mod tests {
    use super::{answer_for, not_stopped, nul_error, version_number};
    use proptest::prelude::*;

    /// Code holding a NUL is refused in R and Python with the language's
    /// own error and the NUL's line (Juanjose, 2026-12-18); other code, and
    /// other languages, go to the kernel.
    #[test]
    fn a_nul_is_refused_in_r_and_python() {
        let r = nul_error("R", "x <- 1\ny <- \"a\0b\"").unwrap();
        assert_eq!(r["ename"], "");
        assert_eq!(
            r["evalue"],
            "Error:\n! Syntax error: unexpected nul character on line 2"
        );
        assert_eq!(r["traceback"][0], r["evalue"]);
        let python = nul_error("python3", "a\0b").unwrap();
        assert_eq!(python["ename"], "SyntaxError");
        assert_eq!(
            python["traceback"][0],
            "SyntaxError: source code string cannot contain null bytes (line 1)"
        );
        assert!(nul_error("r", "x <- 1").is_none());
        assert!(nul_error("julia", "a\0b").is_none());
    }

    /// R gets an answer without its NULs; Python as it was typed.
    #[test]
    fn an_answer_reaches_r_without_a_nul() {
        assert_eq!(answer_for("R", "a\0b\0".into()), "ab");
        assert_eq!(answer_for("python", "a\0b".into()), "a\0b");
        assert_eq!(answer_for("r", "sample 1".into()), "sample 1");
    }

    proptest! {
        /// Any R or Python code holding a NUL is refused, at its first
        /// NUL's line; code without one never is.
        #[test]
        fn any_code_with_a_nul_is_refused(
            before in any::<String>(),
            after in any::<String>(),
            language in prop::sample::select(vec!["r", "R", "python", "Python", "python3"]),
        ) {
            let clean = before.replace('\0', "");
            prop_assert!(nul_error(language, &clean).is_none());
            let error = nul_error(language, &format!("{clean}\0{after}")).unwrap();
            let line = clean.matches('\n').count() + 1;
            let said = error["evalue"].as_str().unwrap();
            prop_assert!(said.ends_with(&format!("line {line}")) || said.ends_with(&format!("line {line})")), "{}", said);
        }
    }

    /// A stop that fails says what happened (f69f0f39): whether the
    /// request got there, whether a run was interrupted, and how long the
    /// kernel ran on.
    #[test]
    fn a_failed_stop_says_what_happened() {
        assert_eq!(
            not_stopped("timed out sending", true, 20.04),
            "kernel did not stop gracefully; explicit force is required \
             (shutdown request timed out sending; a run was interrupted; \
             still running after 20.0 s)"
        );
        assert!(not_stopped("acknowledged", false, 15.0).contains("acknowledged; it was idle"));
    }

    #[test]
    fn a_kernel_version_is_its_number() {
        assert_eq!(version_number("R version 4.6.1 (2026-06-24)"), "4.6.1");
        assert_eq!(version_number("4.4.1"), "4.4.1");
        assert_eq!(version_number("3.11.9"), "3.11.9");
        assert_eq!(version_number(" nightly "), "nightly");
    }
}

/// The rule Kani proves for every input (`docs/design/property-tests-plan.md`,
/// sections 3.3 and 3.8). A reply's status is one of three words and the
/// rest is numbers and yes or no, so the proof covers every case; the
/// property test runs the same rule with every `cargo test`. Kani runs
/// only in GitHub's Deep checks; normal builds leave out the `proofs`
/// module.
#[cfg(any(test, kani))]
mod rules {
    use super::run_end;

    /// The statuses a kernel's reply carries, as the session writes them
    /// from jupyter-protocol's `ReplyStatus` (checked below); never
    /// "unknown".
    pub(super) const REPLY_STATUSES: [&str; 3] = ["ok", "error", "aborted"];

    /// A run ends only once it is idle: with its reply's status and count
    /// when a reply came, and as "unknown" exactly when none did (a run
    /// from before a restart). It ends once because `maybe_finish_run`
    /// removes it as it ends; that one line is outside this rule.
    pub(super) fn a_run_ends_unknown_exactly_without_a_reply(
        reply: Option<(String, Option<u64>)>,
        idle: bool,
        recovered: bool,
    ) {
        let end = run_end(reply.as_ref(), idle, recovered);
        if end.is_some() {
            assert!(idle);
        }
        match &reply {
            Some((status, count)) => assert_eq!(end, idle.then_some((status.as_str(), *count))),
            None => assert_eq!(end, (idle && recovered).then_some(("unknown", None))),
        }
        if let Some((status, _)) = end {
            assert_eq!(status == "unknown", reply.is_none());
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use jupyter_protocol::ReplyStatus;
        use proptest::prelude::*;

        /// The statuses above are the ones the session writes for a reply.
        #[test]
        fn reply_statuses_are_the_kernels_own() {
            for status in [ReplyStatus::Ok, ReplyStatus::Error, ReplyStatus::Aborted] {
                let written = serde_json::to_value(&status).unwrap();
                assert!(REPLY_STATUSES.contains(&written.as_str().unwrap()));
            }
        }

        proptest! {
            #[test]
            fn a_run_ends_with_unknown_exactly_when_no_reply_came(
                reply in prop::option::of((
                    prop::sample::select(REPLY_STATUSES.to_vec()).prop_map(String::from),
                    any::<Option<u64>>(),
                )),
                idle in any::<bool>(),
                recovered in any::<bool>(),
            ) {
                a_run_ends_unknown_exactly_without_a_reply(reply, idle, recovered);
            }
        }
    }

    /// Kani's proof: every reply or none, with every count, idle or not,
    /// from before a restart or not.
    #[cfg(kani)]
    mod proofs {
        use super::*;

        #[kani::proof]
        #[kani::unwind(8)]
        fn a_run_ends_with_unknown_exactly_when_no_reply_came() {
            let status = REPLY_STATUSES[kani::any_where(|&i: &usize| i < REPLY_STATUSES.len())];
            let reply = kani::any::<bool>().then(|| (status.to_string(), kani::any()));
            a_run_ends_unknown_exactly_without_a_reply(reply, kani::any(), kani::any());
        }
    }
}
