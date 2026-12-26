//! The terminal host: one small process per terminal (`sandhilld
//! terminal-host`) that owns the terminal and the program in it. It is not
//! a child of the daemon in any way that matters, so the program keeps
//! running when the daemon restarts, as kernels do; the new daemon finds it
//! by its socket. The host keeps the output on disk ([`super::log`]) and
//! serves it, with input, resizing and agent reports, on a Unix socket in
//! the terminal's folder. It also keeps an agent's conversation
//! ([`super::chat`]), and holds its hooks' questions until the user
//! answers.

use std::collections::HashMap;
use std::ffi::OsString;
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use base64::Engine;
use sandhill_proto::{ChatEntry, TerminalExit};
use serde_json::{Value, json};
use tokio::io::unix::AsyncFd;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{broadcast, mpsc, oneshot};

use super::chat::{self, ChatLog};
use super::log::{self, LogWriter};
use super::{FromHost, Paths, RECENT, ToHost, pty};
use crate::journal::now_ms;

/// Output is sent to clients in pieces of at most this many bytes.
const FRAME: usize = 64 * 1024;
/// After the program exits, output still arriving this soon is kept.
const DRAIN: Duration = Duration::from_millis(200);
/// Commands kept for a program that doesn't listen yet.
const MAX_QUEUED: usize = 64;

pub struct HostOptions {
    pub dir: PathBuf,
    pub cwd: PathBuf,
    pub cols: u16,
    pub rows: u16,
    pub program: Vec<OsString>,
}

#[derive(Clone)]
enum Live {
    Output(u64, Arc<Vec<u8>>),
    Agent(Value),
    Chat(ChatEntry),
    Exit(TerminalExit),
}

struct Shared {
    paths: Paths,
    log: Mutex<LogWriter>,
    chat: Mutex<ChatLog>,
    /// Hooks waiting for the user's answer, by the ask's id.
    asks: Mutex<HashMap<String, oneshot::Sender<Value>>>,
    /// Connections that take the user's commands, and commands that came
    /// before any did.
    listeners: Mutex<Vec<mpsc::UnboundedSender<FromHost>>>,
    queued: Mutex<Vec<Value>>,
    live: broadcast::Sender<Live>,
    agent: Mutex<Value>,
    kind: String,
    /// Where usage is recorded, and what each record says of this
    /// conversation (see `crate::usage`).
    usage_root: Option<std::path::PathBuf>,
    project: Option<String>,
    account: Option<String>,
    /// Locked before agent/child when checking idle retirement.
    activity: Mutex<Option<super::idle::Activity>>,
    exit: Mutex<Option<TerminalExit>>,
    input: mpsc::UnboundedSender<Vec<u8>>,
    master: Arc<AsyncFd<OwnedFd>>,
    pid: u32,
    /// Kept until reaped under this lock; never signal a recycled child PID.
    child: Mutex<Option<std::process::Child>>,
    /// Claude Code stopped by the user (`super::interrupt`).
    interrupt: Mutex<Interrupt>,
}

/// Claude Code stops without a hook; its host watches for it.
#[derive(Default)]
struct Interrupt {
    watching: bool,
    /// The turn ended as interrupted: its late reports are passed over
    /// until the next message.
    ended: Option<String>,
}

/// Runs the program until it exits, serving clients meanwhile.
pub async fn run(options: HostOptions) -> Result<()> {
    let paths = Paths::new(&options.dir);
    let (program, args) = options.program.split_first().context("no program to run")?;
    // Listening before the program starts: what it runs to talk to the
    // terminal (Codex's bridge, Claude Code's hooks) may connect at once.
    let socket = paths.socket();
    if let Some(parent) = socket.parent()
        && parent != paths.dir()
    {
        use std::os::unix::fs::DirBuilderExt;
        use std::os::unix::fs::MetadataExt;
        let _ = std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(parent);
        // SAFETY: getuid has no preconditions.
        let uid = unsafe { libc::getuid() };
        let meta = std::fs::symlink_metadata(parent)?;
        if !meta.is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
            bail!("{} is not a private folder of this user", parent.display());
        }
    }
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket)
        .with_context(|| format!("cannot listen on {}", socket.display()))?;

    let mut command = std::process::Command::new(program);
    command.args(args).current_dir(&options.cwd);
    let pty::Pty { master, child } = match pty::spawn(&mut command, options.cols, options.rows) {
        Ok(pty) => pty,
        Err(err) => {
            let _ = std::fs::remove_file(&socket);
            return Err(err).with_context(|| format!("cannot start {}", program.to_string_lossy()));
        }
    };
    let pid = child.id();
    write_json(
        &paths.host(),
        &json!({"host": std::process::id(), "pid": pid,
            "host_identity": crate::lifecycle::ProcessIdentity::read(std::process::id()),
            "identity": crate::lifecycle::ProcessIdentity::read(pid),
            "management_stop": true}),
    )?;
    pty::set_nonblocking(master.as_raw_fd())?;
    // SAFETY: `master` is the pseudo-terminal's open descriptor, owned by the
    // `AsyncFd` from here on and closed only when that is dropped.
    let master = Arc::new(unsafe { AsyncFd::register(master) }.map_err(std::io::Error::from)?);

    let (input, input_rx) = mpsc::unbounded_channel();
    let meta = super::read_json::<super::Meta>(&paths.meta());
    let kind = meta.as_ref().map_or("", |meta| meta.kind.as_str());
    let shared = Arc::new(Shared {
        log: Mutex::new(LogWriter::create(&options.dir)?),
        chat: Mutex::new(ChatLog::open(&options.dir)?),
        asks: Mutex::new(HashMap::new()),
        listeners: Mutex::new(Vec::new()),
        queued: Mutex::new(Vec::new()),
        live: broadcast::channel(1024).0,
        // What a restarted program's terminal kept of the agent's report.
        agent: Mutex::new(super::read_json(&paths.agent()).unwrap_or(Value::Null)),
        exit: Mutex::new(None),
        kind: kind.to_string(),
        // `<state>/terminals/<id>`: usage goes in `<state>/usage`.
        usage_root: crate::agents::is_agent(kind)
            .then(|| options.dir.parent()?.parent().map(Path::to_path_buf))
            .flatten(),
        project: meta.as_ref().and_then(|meta| meta.project.clone()),
        account: meta.as_ref().and_then(|meta| meta.options.account.clone()),
        activity: Mutex::new(crate::agents::is_agent(kind).then(super::idle::Activity::new)),
        input,
        master: master.clone(),
        pid,
        child: Mutex::new(Some(child)),
        paths: paths.clone(),
        interrupt: Mutex::new(Interrupt::default()),
    });
    tokio::spawn(write_input(master.clone(), input_rx));
    tokio::spawn(accept(shared.clone(), listener));

    let reaper = shared.clone();
    let mut exited = Box::pin(async move {
        loop {
            {
                let mut child = reaper.child.lock().unwrap();
                if let Some(status) = child.as_mut().expect("single reaper").try_wait()? {
                    *child = None;
                    return std::io::Result::Ok(status);
                }
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    let mut render = meta
        .filter(|meta| meta.kind == sandhill_proto::TERMINAL_JOB)
        .and_then(|meta| meta.job?.path)
        .filter(|file| crate::preview::previewable(Path::new(file)))
        .map(|_| crate::jobs::RenderOutputs::new(options.cwd.clone()));

    let mut buf = vec![0u8; 64 * 1024];
    let mut status = None;
    loop {
        tokio::select! {
            read = read_some(&master, &mut buf) => match read {
                Some(n) => {
                    if let Some(render) = &mut render {
                        render.push(&buf[..n]);
                    }
                    shared.publish(&buf[..n]);
                }
                // The terminal closed: everything holding it has exited.
                None => break,
            },
            result = &mut exited, if status.is_none() => {
                status = Some(result.ok());
                // Keep what is still on its way, then stop even if a
                // background process holds the terminal open.
                while let Ok(Some(n)) =
                    tokio::time::timeout(DRAIN, read_some(&master, &mut buf)).await
                {
                    if let Some(render) = &mut render {
                        render.push(&buf[..n]);
                    }
                    shared.publish(&buf[..n]);
                }
                break;
            }
        }
    }
    let status = match status {
        Some(status) => status,
        None => exited.await.ok(),
    };
    let exit = TerminalExit {
        code: status.and_then(|s| s.code()),
        signal: status.and_then(|s| std::os::unix::process::ExitStatusExt::signal(&s)),
        ended_ms: now_ms(),
        idle: shared
            .activity
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|a| a.stopped),
    };
    if exit.code == Some(0)
        && exit.signal.is_none()
        && let Some(render) = render
    {
        write_json(
            &paths.render_outputs(),
            &serde_json::to_value(render.finish())?,
        )?;
    }
    write_json(&paths.exit(), &serde_json::to_value(&exit)?)?;
    *shared.exit.lock().unwrap() = Some(exit.clone());
    let _ = shared.live.send(Live::Exit(exit));
    // New clients read the files from now on; give current ones a moment
    // to receive the end.
    let _ = std::fs::remove_file(paths.socket());
    tokio::time::sleep(Duration::from_millis(300)).await;
    Ok(())
}

/// Reads what the program printed; `None` once the terminal is closed.
async fn read_some(master: &AsyncFd<OwnedFd>, buf: &mut [u8]) -> Option<usize> {
    loop {
        let mut guard = master.readable().await.ok()?;
        match guard.try_io(|fd| {
            // SAFETY: reading into a buffer we own, of its length.
            let n = unsafe { libc::read(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
            if n < 0 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(n as usize)
            }
        }) {
            Ok(Ok(0)) => return None,
            Ok(Ok(n)) => return Some(n),
            Ok(Err(err)) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            // EIO: the program and everything it started have exited.
            Ok(Err(_)) => return None,
            Err(_would_block) => continue,
        }
    }
}

/// Writes typed input to the terminal, in order.
async fn write_input(master: Arc<AsyncFd<OwnedFd>>, mut input: mpsc::UnboundedReceiver<Vec<u8>>) {
    while let Some(bytes) = input.recv().await {
        let mut rest = &bytes[..];
        while !rest.is_empty() {
            let Ok(mut guard) = master.writable().await else {
                return;
            };
            match guard.try_io(|fd| {
                // SAFETY: writing from a buffer we own, of its length.
                let n = unsafe { libc::write(fd.as_raw_fd(), rest.as_ptr().cast(), rest.len()) };
                if n < 0 {
                    Err(std::io::Error::last_os_error())
                } else {
                    Ok(n as usize)
                }
            }) {
                Ok(Ok(n)) => rest = &rest[n..],
                Ok(Err(err)) if err.kind() == std::io::ErrorKind::Interrupted => {}
                Ok(Err(_)) => return,
                Err(_would_block) => {}
            }
        }
    }
}

async fn accept(shared: Arc<Shared>, listener: UnixListener) {
    while let Ok((stream, _)) = listener.accept().await {
        tokio::spawn(serve(shared.clone(), stream));
    }
}

/// One client: usually the daemon, for a subscription or for input.
async fn serve(shared: Arc<Shared>, stream: UnixStream) {
    let (reader, mut writer) = stream.into_split();
    let (out, mut out_rx) = mpsc::unbounded_channel::<FromHost>();
    let writer_task = tokio::spawn(async move {
        while let Some(message) = out_rx.recv().await {
            let Ok(mut line) = serde_json::to_vec(&message) else {
                continue;
            };
            line.push(b'\n');
            if writer.write_all(&line).await.is_err() {
                return;
            }
        }
    });
    let mut subscription: Option<tokio::task::JoinHandle<()>> = None;
    // What this connection's hook asked and still waits for.
    let mut asked = Vec::new();
    let mut lines = BufReader::new(reader).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let Ok(message) = serde_json::from_str::<ToHost>(&line) else {
            continue;
        };
        match message {
            ToHost::Subscribe { from, chat_from } => {
                if let Some(old) = subscription.take() {
                    old.abort();
                }
                subscription = Some(tokio::spawn(subscribe(
                    shared.clone(),
                    from,
                    chat_from,
                    out.clone(),
                )));
            }
            ToHost::Input { data } => {
                shared.touch();
                let stops = shared.kind == "claude" && super::interrupt::stops(data.as_bytes());
                let _ = shared.input.send(data.into_bytes());
                if stops {
                    shared.clone().watch_interrupt();
                }
            }
            ToHost::Resize { cols, rows } => shared.resize(cols, rows),
            ToHost::Hangup => shared.hang_up(),
            ToHost::Stop { force } => {
                shared.stop_program(force);
            }
            ToHost::StopIfIdle { limit_ms } => {
                shared.stop_if_idle(Duration::from_millis(limit_ms));
            }
            ToHost::Agent { value } => shared.report(value),
            ToHost::Chat { event } => shared.add_chat(event),
            ToHost::Ask { id, event } => {
                let (tx, rx) = oneshot::channel();
                shared.asks.lock().unwrap().insert(id.clone(), tx);
                shared.add_chat(event);
                asked.push(id);
                let out = out.clone();
                tokio::spawn(async move {
                    if let Ok(answer) = rx.await {
                        let _ = out.send(FromHost::Answer { answer });
                    }
                });
            }
            ToHost::Answer { id, answer } => {
                shared.touch();
                shared.answer(&id, answer);
            }
            ToHost::Listen => shared.listen(out.clone()),
            ToHost::Command { command } => {
                shared.touch();
                shared.command(command);
            }
        }
    }
    if let Some(task) = subscription {
        task.abort();
    }
    // The hook stopped waiting (the agent gave up on it, or was stopped).
    for id in asked {
        shared.answer(&id, Value::Null);
    }
    shared
        .listeners
        .lock()
        .unwrap()
        .retain(|listener| !listener.same_channel(&out));
    drop(out);
    let _ = writer_task.await;
}

/// Sends the output from `from` on (and the conversation from `chat_from`
/// on, if asked), then follows them live.
async fn subscribe(
    shared: Arc<Shared>,
    from: Option<u64>,
    chat_from: Option<u64>,
    out: mpsc::UnboundedSender<FromHost>,
) {
    let (mut live, end, chat_end) = shared.follow();
    let recent = from.is_none();
    let from = from.map_or_else(|| end.saturating_sub(RECENT), |f| f.min(end));
    let Ok((start, bytes)) = log::read(shared.paths.dir(), from, end) else {
        return;
    };
    let (start, bytes) = if recent && start > 0 {
        after_line_break(start, bytes)
    } else {
        (start, bytes)
    };
    if out.send(FromHost::Start { from: start }).is_err() {
        return;
    }
    send_output(&out, start, &bytes);
    let mut next = end;
    // The conversation: what is on disk now, then what comes live.
    let mut next_chat = chat_end;
    if let Some(chat_from) = chat_from
        && !send_chat(&out, &shared, chat_from, chat_end)
    {
        return;
    }
    if !send_state(&out, &shared) {
        return;
    }
    loop {
        match live.recv().await {
            Ok(Live::Output(offset, bytes)) if offset >= next => {
                next = offset + bytes.len() as u64;
                if !send_output(&out, offset, &bytes) {
                    return;
                }
            }
            Ok(Live::Output(..)) => {}
            Ok(Live::Agent(value)) => {
                let _ = out.send(FromHost::Agent { value });
            }
            Ok(Live::Chat(entry)) if chat_from.is_some() && entry.seq >= next_chat => {
                next_chat = entry.seq + 1;
                if out.send(FromHost::Chat { entry }).is_err() {
                    return;
                }
            }
            Ok(Live::Chat(_)) => {}
            Ok(Live::Exit(exit)) => {
                let _ = out.send(FromHost::Exit { exit });
                return;
            }
            // A slow client fell behind: catch up from disk, and with the
            // agent's state as it is now, which the disk's output and
            // conversation don't say.
            Err(broadcast::error::RecvError::Lagged(_)) => {
                let (fresh, end, chat_end) = shared.follow();
                live = fresh;
                let Ok((start, bytes)) = log::read(shared.paths.dir(), next, end) else {
                    return;
                };
                if !send_output(&out, start, &bytes) {
                    return;
                }
                next = end;
                if chat_from.is_some() {
                    if !send_chat(&out, &shared, next_chat, chat_end) {
                        return;
                    }
                    next_chat = chat_end;
                }
                if !send_state(&out, &shared) {
                    return;
                }
            }
            Err(broadcast::error::RecvError::Closed) => return,
        }
    }
}

/// Sends what the agent last reported, and the program's end once it has
/// ended: `false` then, as nothing comes after it.
fn send_state(out: &mpsc::UnboundedSender<FromHost>, shared: &Shared) -> bool {
    let agent = shared.agent.lock().unwrap().clone();
    if !agent.is_null() {
        let _ = out.send(FromHost::Agent { value: agent });
    }
    let exit = shared.exit.lock().unwrap().clone();
    let goes_on = exit.is_none();
    if let Some(exit) = exit {
        let _ = out.send(FromHost::Exit { exit });
    }
    goes_on
}

/// Sends the conversation's entries from `from` up to `end` from disk.
fn send_chat(out: &mpsc::UnboundedSender<FromHost>, shared: &Shared, from: u64, end: u64) -> bool {
    chat::read(shared.paths.dir(), from)
        .into_iter()
        .take_while(|entry| entry.seq < end)
        .all(|entry| out.send(FromHost::Chat { entry }).is_ok())
}

fn send_output(out: &mpsc::UnboundedSender<FromHost>, offset: u64, bytes: &[u8]) -> bool {
    let engine = base64::engine::general_purpose::STANDARD;
    for (i, piece) in bytes.chunks(FRAME).enumerate() {
        let message = FromHost::Output {
            offset: offset + (i * FRAME) as u64,
            data: engine.encode(piece),
        };
        if out.send(message).is_err() {
            return false;
        }
    }
    true
}

/// Recent output starts at an arbitrary byte, which may be inside an
/// escape sequence or a character; start after the next line break instead
/// when there is one near.
pub(super) fn after_line_break(start: u64, bytes: Vec<u8>) -> (u64, Vec<u8>) {
    match bytes.iter().take(4096).position(|&b| b == b'\n') {
        Some(i) => (start + i as u64 + 1, bytes[i + 1..].to_vec()),
        None => (start, bytes),
    }
}

impl Shared {
    fn touch(&self) {
        if let Some(activity) = self.activity.lock().unwrap().as_mut() {
            activity.touch();
        }
    }

    fn stop_if_idle(&self, limit: Duration) {
        let mut activity = self.activity.lock().unwrap();
        let Some(activity) = activity.as_mut() else {
            return;
        };
        let agent = self.agent.lock().unwrap();
        if activity.expired(limit) && super::idle::resumable_idle(&self.kind, &agent) {
            // Record the reason before the reaper can publish the exit.
            activity.stopped = self.stop_program(false);
        }
    }

    /// The live feed from now on, and where the output and the conversation
    /// on the disk end. Taken together, so that nothing falls between what
    /// is read from there and what arrives live.
    fn follow(&self) -> (broadcast::Receiver<Live>, u64, u64) {
        let log = self.log.lock().unwrap();
        let chat = self.chat.lock().unwrap();
        (self.live.subscribe(), log.end(), chat.next())
    }

    fn publish(&self, bytes: &[u8]) {
        self.touch();
        let mut log = self.log.lock().unwrap();
        let offset = log.end();
        if let Err(err) = log.append(bytes) {
            eprintln!("cannot save terminal output: {err}");
        }
        let _ = self
            .live
            .send(Live::Output(offset, Arc::new(bytes.to_vec())));
    }

    fn resize(&self, cols: u16, rows: u16) {
        let fd = self.master.get_ref().as_raw_fd();
        if pty::resize(fd, cols, rows).is_ok() {
            // Redraw even when the size didn't change: a client that just
            // attached wants a fresh screen.
            let group = pty::foreground_group(fd).unwrap_or(self.pid as libc::pid_t);
            // SAFETY: signalling a process group in our own session.
            unsafe { libc::kill(-group, libc::SIGWINCH) };
        }
    }

    /// The same owned-child path is used for closing a terminal and Stop All.
    /// Never schedule a delayed numeric-PID kill after the child was reaped.
    fn hang_up(&self) {
        self.stop_program(false);
    }

    fn stop_program(&self, force: bool) -> bool {
        let child = self.child.lock().unwrap();
        if child.is_none() {
            return false;
        }
        let signal = if force { libc::SIGKILL } else { libc::SIGHUP };
        let _ = pty::signal_foreground(self.master.get_ref().as_raw_fd(), signal);
        // Holding the unreaped child fixes the identity of the process-group
        // leader. This group cannot be recycled while that child exists.
        unsafe { libc::kill(-(self.pid as libc::pid_t), signal) };
        true
    }

    /// After a lone Escape or Ctrl+C into a Claude Code that is busy or
    /// asking: reads Claude Code's record for a while, and ends the turn
    /// as interrupted only when the record says so (a timer alone never
    /// does: Send would then type into a Claude Code still at work).
    fn watch_interrupt(self: Arc<Self>) {
        if !self.going() {
            return;
        }
        {
            let mut interrupt = self.interrupt.lock().unwrap();
            if interrupt.watching {
                return;
            }
            interrupt.watching = true;
        }
        tokio::spawn(async move {
            let turn = super::chat::read(self.paths.dir(), 0)
                .into_iter()
                .rev()
                .find(|entry| entry.event["kind"] == "prompt")
                .and_then(|entry| entry.event["turn"].as_str().map(str::to_owned));
            let (watch, every) = super::interrupt::timing();
            let end = tokio::time::Instant::now() + watch;
            while let Some(turn) = &turn {
                if !self.going() {
                    break;
                }
                let transcript = self.agent.lock().unwrap()["transcript"]
                    .as_str()
                    .map(PathBuf::from);
                if transcript
                    .as_deref()
                    .and_then(super::interrupt::read_tail)
                    .is_some_and(|tail| super::interrupt::interrupted(&tail, turn))
                {
                    self.end_interrupted(turn);
                    break;
                }
                if tokio::time::Instant::now() >= end {
                    break;
                }
                tokio::time::sleep(every).await;
            }
            self.interrupt.lock().unwrap().watching = false;
        });
    }

    /// Whether the agent's turn goes on: busy, or asking the user.
    fn going(&self) -> bool {
        let agent = self.agent.lock().unwrap();
        agent["state"] == "busy" || agent["state"] == "waiting"
    }

    /// Ends `turn` as Claude Code's interrupt left it: its open questions
    /// closed, the agent idle, then the turn's end, as Codex's is written.
    fn end_interrupted(&self, turn: &str) {
        self.interrupt.lock().unwrap().ended = Some(turn.to_owned());
        let open: Vec<String> = self.asks.lock().unwrap().keys().cloned().collect();
        for id in open {
            self.answer(&id, Value::Null);
        }
        self.report(json!({"state": "idle"}));
        self.add_chat(
            json!({"kind": "stop", "turn": turn, "status": "interrupted", "at_ms": now_ms()}),
        );
    }

    /// Merges what an agent reported (`{state}` from a hook, `{status}` from
    /// its status line) and tells the clients.
    fn report(&self, mut value: Value) {
        // A late hook of a turn ended as interrupted doesn't start it again.
        if let Some(ended) = &self.interrupt.lock().unwrap().ended
            && value["turn"].as_str() == Some(ended)
            && let Some(update) = value.as_object_mut()
        {
            update.remove("state");
            update.remove("message");
        }
        let mut activity = self.activity.lock().unwrap();
        if let Some(activity) = activity.as_mut() {
            activity.touch();
        }
        let (merged, before) = {
            let mut agent = self.agent.lock().unwrap();
            if !agent.is_object() {
                *agent = json!({});
            }
            let before = agent["status"].clone();
            if let (Some(agent), Some(update)) = (agent.as_object_mut(), value.as_object()) {
                // A new state replaces the message that came with the old one.
                if update.contains_key("state") && !update.contains_key("message") {
                    agent.remove("message");
                }
                for (key, value) in update {
                    agent.insert(key.clone(), value.clone());
                }
                agent.insert("ts_ms".into(), json!(now_ms()));
            }
            (agent.clone(), before)
        };
        drop(activity);
        let _ = write_json(&self.paths.agent(), &merged);
        crate::accounts::observe(&self.kind, &value);
        self.record_status(&before, &value["status"]);
        let _ = self.live.send(Live::Agent(merged));
    }

    /// A status line (Claude Code's) or token report (Codex's) with a new
    /// last request: that request's usage (see [`crate::usage::new_request`]).
    fn record_status(&self, before: &Value, status: &Value) {
        if let Some((counts, model, cost)) = crate::usage::new_request(before, status) {
            self.record_usage(&counts, model, cost);
        }
    }

    /// Records a request's usage: `counts` in the shape `{input,
    /// cache_read, cache_write, output, reasoning}`.
    fn record_usage(&self, counts: &Value, model: Option<String>, cost: Option<f64>) {
        let Some(root) = &self.usage_root else {
            return;
        };
        let mut record = crate::usage::Record {
            ts_ms: now_ms(),
            agent: self.kind.clone(),
            account: self.account.clone(),
            project: self.project.clone(),
            model,
            cost,
            ..Default::default()
        };
        if record.tokens(counts)
            && let Err(err) = crate::usage::append(root, &record)
        {
            eprintln!("cannot record usage: {err}");
        }
    }

    /// Keeps an entry of the agent's conversation and tells the clients.
    fn add_chat(&self, event: Value) {
        {
            let mut interrupt = self.interrupt.lock().unwrap();
            if event["kind"] == "prompt" {
                interrupt.ended = None;
            } else if event["kind"] == "stop"
                && event["status"].is_null()
                && interrupt.ended.is_some()
                && event["turn"].as_str() == interrupt.ended.as_deref()
            {
                // A late Stop of a turn already ended as interrupted.
                return;
            }
        }
        self.touch();
        let mut chat = self.chat.lock().unwrap();
        match chat.append(event) {
            Ok(entry) => {
                let _ = self.live.send(Live::Chat(entry));
            }
            Err(err) => eprintln!("cannot save the conversation: {err}"),
        }
    }

    /// Takes the user's commands on `out` from now on, starting with those
    /// that waited.
    fn listen(&self, out: mpsc::UnboundedSender<FromHost>) {
        let mut listeners = self.listeners.lock().unwrap();
        for command in self.queued.lock().unwrap().drain(..) {
            let _ = out.send(FromHost::Command { command });
        }
        listeners.push(out);
    }

    /// Passes a command from the user to the listening program and records
    /// where the agent's code goes for the MCP server (Claude Code doesn't
    /// listen; its commands just wait here).
    fn command(&self, command: Value) {
        // What the app put back after a turn was taken out (the files it
        // changed): kept in the conversation for any agent, never passed
        // on to the agent (docs/design/agent-stop-edit-plan.md). Claude
        // Code takes turns out through its own menu, which only the app
        // reads, so for it the app also writes the take-out (`revert`),
        // one given up after Claude Code started again (`returned`), and
        // why one failed (`error`, naming its `op`).
        if command["kind"] == "chat_note" {
            let kind = command["event"]["kind"].as_str().unwrap_or_default();
            let claude = self.kind == "claude"
                && matches!(kind, "revert" | "returned" | "error")
                && (command["event"]["op"].is_string() || command["event"]["ops"].is_array());
            if kind == "put_back" || claude {
                let mut event = command["event"].clone();
                event["at_ms"] = json!(now_ms());
                self.add_chat(event);
            }
            return;
        }
        if command["kind"] == "set"
            && let Some(code) = command.get("code")
        {
            self.report(json!({ "code": super::code_to(code.as_str()) }));
        }
        // The pinned file and what was added to the next message, with a
        // set command or with the message itself.
        let choices: serde_json::Map<String, Value> = super::choices::KEYS
            .iter()
            .filter(|key| command["kind"] == "set" || **key == "refs")
            .filter_map(|key| Some((key.to_string(), command.get(*key)?.clone())))
            .collect();
        if !choices.is_empty() {
            self.report(Value::Object(choices));
        }
        let mut listeners = self.listeners.lock().unwrap();
        listeners.retain(|out| !out.is_closed());
        if listeners.is_empty() {
            let mut queued = self.queued.lock().unwrap();
            if queued.len() < MAX_QUEUED {
                queued.push(command);
            }
            return;
        }
        for out in listeners.iter() {
            let _ = out.send(FromHost::Command {
                command: command.clone(),
            });
        }
    }

    /// Gives the user's answer to the hook waiting for it, and notes it in
    /// the conversation. A null answer means the hook stopped waiting.
    fn answer(&self, id: &str, answer: Value) {
        let Some(waiting) = self.asks.lock().unwrap().remove(id) else {
            return;
        };
        if !answer.is_null() {
            let _ = waiting.send(answer.clone());
        }
        self.add_chat(json!({"kind": "answered", "id": id, "answer": answer, "at_ms": now_ms()}));
    }
}

fn write_json(path: &Path, value: &Value) -> Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec(value)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A terminal whose program prints nothing by itself.
    fn quiet(dir: &Path) -> Arc<Shared> {
        let mut program = std::process::Command::new("/bin/cat");
        let pty::Pty { master, child } = pty::spawn(&mut program, 80, 24).unwrap();
        pty::set_nonblocking(master.as_raw_fd()).unwrap();
        // SAFETY: `master` is the pseudo-terminal's open descriptor, owned by
        // the `AsyncFd` from here on.
        let master = unsafe { AsyncFd::register(master) }.map_err(std::io::Error::from);
        Arc::new(Shared {
            paths: Paths::new(dir),
            log: Mutex::new(LogWriter::create(dir).unwrap()),
            chat: Mutex::new(ChatLog::open(dir).unwrap()),
            asks: Mutex::default(),
            listeners: Mutex::default(),
            queued: Mutex::default(),
            live: broadcast::channel(1024).0,
            agent: Mutex::new(Value::Null),
            kind: String::new(),
            usage_root: None,
            project: None,
            account: None,
            activity: Mutex::new(None),
            exit: Mutex::new(None),
            input: mpsc::unbounded_channel().0,
            master: Arc::new(master.unwrap()),
            pid: child.id(),
            child: Mutex::new(Some(child)),
            interrupt: Mutex::default(),
        })
    }

    /// Everything that the follower of `shared` is told until it waits again.
    async fn told(out: &mut mpsc::UnboundedReceiver<FromHost>) -> Vec<FromHost> {
        let mut told = Vec::new();
        while let Ok(message) = tokio::time::timeout(Duration::from_millis(300), out.recv()).await {
            let Some(message) = message else { break };
            told.push(message);
        }
        told
    }

    /// The program prints more than a follower can take at once, right after
    /// the agent said that it waits for the user: that was lost, and the
    /// window went on saying "working". This runs on one thread, so the
    /// follower takes nothing until the test waits for it.
    #[tokio::test]
    async fn a_follower_that_falls_behind_hears_the_newest_state() {
        let dir = tempfile::tempdir().unwrap();
        let shared = quiet(dir.path());
        shared.report(json!({"state": "busy"}));
        let (out, mut heard) = mpsc::unbounded_channel();
        let follower = tokio::spawn(subscribe(shared.clone(), None, Some(0), out));
        told(&mut heard).await;

        shared.report(json!({"state": "waiting", "message": "May I?"}));
        shared.add_chat(json!({"kind": "ask", "id": "one"}));
        for _ in 0..3000 {
            shared.publish(b"line\r\n");
        }
        let (mut states, mut printed, mut asks) = (Vec::new(), 0, 0);
        for message in told(&mut heard).await {
            match message {
                FromHost::Agent { value } => states.push(value["state"].clone()),
                FromHost::Output { offset, data } => {
                    assert_eq!(offset, printed, "output is missing or comes twice");
                    let engine = base64::engine::general_purpose::STANDARD;
                    printed += engine.decode(data).unwrap().len() as u64;
                }
                FromHost::Chat { .. } => asks += 1,
                _ => {}
            }
        }
        assert_eq!(states, ["waiting"]);
        assert_eq!((printed, asks), (3000 * 6, 1));

        // The program's end is told also when it comes while behind.
        shared.report(json!({"state": "idle"}));
        for _ in 0..3000 {
            shared.publish(b"line\r\n");
        }
        let exit = TerminalExit {
            code: Some(0),
            signal: None,
            ended_ms: 1,
            idle: false,
        };
        *shared.exit.lock().unwrap() = Some(exit.clone());
        let _ = shared.live.send(Live::Exit(exit));
        let last = told(&mut heard).await;
        let state = last.iter().rev().find_map(|message| match message {
            FromHost::Agent { value } => Some(value["state"].clone()),
            _ => None,
        });
        assert_eq!(state, Some(json!("idle")));
        let ends = last.iter().filter(|m| matches!(m, FromHost::Exit { .. }));
        assert_eq!(ends.count(), 1);
        assert!(matches!(last.last(), Some(FromHost::Exit { .. })));
        follower.await.unwrap();
        shared.stop_program(true);
    }
}
