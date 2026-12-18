//! The connection to sandhilld through `sandhill-link` and `sandhill-proto`.
//!
//! Those crates run on tokio, and nsh has an engine thread of its own, so the
//! connection lives on a tokio runtime and each call hands back a future that
//! an nsh task awaits: tokio's join handles and channels wake any executor.
//! Nothing here uses tokio's timers or IO from an nsh task.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use anyhow::{Context, Result};
use sandhill_link::{Options, Target};
use sandhill_proto::client::Client;
use sandhill_proto::{AppRequest, Call, Event, PageUrl, TerminalEvent};
use serde::de::DeserializeOwned;
use tokio::process::Child;
use tokio::runtime::Runtime;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

/// The tokio runtime every connection runs on, made once at start-up.
static RUNTIME: OnceLock<Arc<Runtime>> = OnceLock::new();

pub fn init_runtime() -> Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let _ = RUNTIME.set(Arc::new(rt));
    Ok(())
}

pub fn runtime() -> Arc<Runtime> {
    RUNTIME
        .get()
        .expect("the runtime is made at start-up")
        .clone()
}

/// A session event and when it reached this app (on a tokio thread), so the
/// screen can tell how long it took to get there.
pub struct Arrived {
    pub event: Event,
    pub at: Instant,
}

pub struct Streams {
    pub sessions: UnboundedReceiver<Arrived>,
    pub terminals: UnboundedReceiver<TerminalEvent>,
    /// What the daemon asks this app (git's password questions, an
    /// agent's edits), when the connection carries them.
    pub requests: Option<UnboundedReceiver<AppRequest>>,
}

/// A call waiting its turn, and where its reply goes.
type Queued = (
    Call,
    tokio::sync::oneshot::Sender<Result<serde_json::Value>>,
);

pub struct Daemon {
    rt: Arc<Runtime>,
    client: Arc<Client>,
    /// For SSH only: the Mac's listener for each port reached on this device.
    forwarded_ports: Option<Arc<tokio::sync::Mutex<HashMap<u16, u16>>>>,
    /// Calls that must reach the daemon in the order they were made.
    queue: UnboundedSender<Queued>,
    /// The language servers' messages, until the editor takes them.
    lsp: std::sync::Mutex<Option<UnboundedReceiver<sandhill_proto::LspMessage>>>,
    /// The `sandhilld attach` process; the connection ends with it.
    _child: Arc<tokio::sync::Mutex<Child>>,
    /// The helpers the server works without this time, and why.
    missing: Vec<sandhill_link::Missing>,
}

/// The builds of sandhilld to install on servers: `Contents/Resources/daemons`
/// in the Mac app, or `$SANDHILL_DAEMON_BUILDS`.
fn builds_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("SANDHILL_DAEMON_BUILDS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            let exe = std::env::current_exe().ok()?;
            let dir = exe.parent()?.parent()?.join("Resources/daemons");
            dir.is_dir().then_some(dir)
        })
}

fn link_options() -> Options {
    Options {
        builds: builds_dir(),
        downloads: crate::settings::home().map(|h| h.join(".sandhill/cache/servers")),
        proxy: sandhill_daemon::quick::proxy(),
        ssh: std::env::var_os("SANDHILL_SSH").map(Into::into),
    }
}

/// A connection to This Mac's sandhilld on its way: `sandhilld attach`
/// started, greeted and its streams taken, on the link's own threads.
type Connecting = tokio::task::JoinHandle<Result<(sandhill_link::Connection, Streams, bool)>>;

/// The connections to This Mac begun as the program starts
/// ([`Daemon::connect_early`]), until they are taken: the first project's
/// window makes one and the devices' list another, at the same moment.
static EARLY: std::sync::Mutex<Vec<Connecting>> = std::sync::Mutex::new(Vec::new());

/// How many are begun.
const EARLY_CONNECTIONS: usize = 2;

/// How long an early connection nobody took is kept.
const EARLY_KEPT: std::time::Duration = std::time::Duration::from_secs(30);

impl Daemon {
    /// Begins the connections to This Mac's sandhilld now, as the program
    /// starts, so that they are made while the window is built
    /// (`docs/design/performance-plan.md`, phase 4): the window's project
    /// and the devices' list asked for theirs only once the window was
    /// there, 0.3 s in, and then waited for `sandhilld attach` to start
    /// and answer. The first [`Self::connect_first`]s to This Mac take
    /// them; one nobody took is closed after [`EARLY_KEPT`].
    pub fn connect_early() {
        let rt = runtime();
        let Ok(mut early) = EARLY.lock() else {
            return;
        };
        early.extend((0..EARLY_CONNECTIONS).map(|_| Self::begin(&rt, Target::Local)));
        drop(early);
        rt.spawn(async {
            tokio::time::sleep(EARLY_KEPT).await;
            let untaken = EARLY
                .lock()
                .map(|mut early| std::mem::take(&mut *early))
                .unwrap_or_default();
            for connecting in untaken {
                // Dropped with its `sandhilld attach`, which ends with it.
                drop(connecting.await);
            }
        });
    }

    /// [`Self::connect`] for what connects as the program starts (a
    /// project's window, the devices' list): to This Mac, with a
    /// connection begun as the program started while one is still there.
    pub fn connect_first(target: Target) -> impl Future<Output = Result<(Daemon, Streams)>> {
        let early = matches!(target, Target::Local)
            .then(|| EARLY.lock().ok()?.pop())
            .flatten();
        let rt = runtime();
        let task = early.unwrap_or_else(|| Self::begin(&rt, target));
        Self::finish(rt, task)
    }

    /// Connects to the daemon on `target`, starting it if needed. Also
    /// returns the stream of session events, stamped as they arrive.
    pub fn connect(target: Target) -> impl Future<Output = Result<(Daemon, Streams)>> {
        let rt = runtime();
        let task = Self::begin(&rt, target);
        Self::finish(rt, task)
    }

    /// The part of connecting that needs nothing of a window: on the
    /// link's threads from the moment this is called.
    fn begin(rt: &Arc<Runtime>, target: Target) -> Connecting {
        rt.spawn(async move {
            let progress = |message: &str| tracing::info!("{message}");
            let mut conn = sandhill_link::connect(&target, &link_options(), &progress).await?;
            // This Mac's file history limits, sent on every connect as
            // today's app does (Juanjose, 2026-11-18); older daemons ignore
            // them. Read after connecting so an edit made during a slow
            // attach is not lost.
            let limits = crate::settings::file_history_limits();
            let _ = tokio::time::timeout(
                std::time::Duration::from_secs(2),
                conn.client.call::<()>(limits.into()),
            )
            .await;
            let mut events = conn.client.take_events().context("no event stream")?;
            // Stamp each event on the tokio thread it arrives on, then hand it
            // to the screen's task.
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            tokio::spawn(async move {
                while let Some(event) = events.recv().await {
                    if tx
                        .send(Arrived {
                            event,
                            at: Instant::now(),
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            });
            let terminals = conn
                .client
                .take_terminal_events()
                .context("no terminal stream")?;
            let requests = conn.client.take_requests();
            anyhow::Ok((
                conn,
                Streams {
                    sessions: rx,
                    terminals,
                    requests,
                },
                matches!(target, Target::Ssh(_)),
            ))
        })
    }

    /// The rest, where the window's task waits for it.
    async fn finish(rt: Arc<Runtime>, task: Connecting) -> Result<(Daemon, Streams)> {
        let (mut conn, events, remote) = task.await??;
        let lsp = conn.client.take_lsp_messages();
        let client = Arc::new(conn.client);
        let (queue, mut queued) = tokio::sync::mpsc::unbounded_channel::<Queued>();
        let sender = client.clone();
        rt.spawn(async move {
            while let Some((call, reply)) = queued.recv().await {
                let _ = reply.send(
                    sender
                        .call::<serde_json::Value>(call)
                        .await
                        .map_err(Into::into),
                );
            }
        });
        Ok((
            Daemon {
                rt,
                client,
                forwarded_ports: remote.then(Default::default),
                queue,
                lsp: std::sync::Mutex::new(lsp),
                _child: Arc::new(tokio::sync::Mutex::new(conn.child)),
                missing: conn.missing,
            },
            events,
        ))
    }

    /// Runs `work` with the connection's client on the daemon link's own
    /// threads: it finishes even when the window that started it closes
    /// (an explored table's session ending as its project closes).
    pub fn detached<F, Fut>(&self, work: F)
    where
        F: FnOnce(Arc<Client>) -> Fut,
        Fut: Future<Output = ()> + Send + 'static,
    {
        self.rt.spawn(work(self.client.clone()));
    }

    /// The helpers the server works without since this connection was
    /// made, and why: a damaged download is thrown away and named
    /// (Juanjose, 2026-12-06, Q707).
    pub fn missing(&self) -> &[sandhill_link::Missing] {
        &self.missing
    }

    /// The connection's client, for the editor's language servers.
    pub fn client(&self) -> Arc<sandhill_proto::client::Client> {
        self.client.clone()
    }

    /// The language servers' messages (once: the editor takes them).
    pub fn take_lsp_messages(&self) -> Option<UnboundedReceiver<sandhill_proto::LspMessage>> {
        self.lsp.lock().ok()?.take()
    }

    /// Sends one request; the reply arrives on the returned future.
    pub fn call<T>(&self, call: Call) -> impl Future<Output = Result<T>> + 'static
    where
        T: DeserializeOwned + Send + 'static,
    {
        let client = self.client.clone();
        let task = self.rt.spawn(async move { client.call::<T>(call).await });
        async move { Ok(task.await??) }
    }

    /// Serves a file and its folder at an address reachable from this Mac.
    pub async fn serve_file(&self, path: String) -> Result<PageUrl> {
        let url = self.call(Call::ServePage { path }).await?;
        self.reach_page(url).await
    }

    /// Keeps the signed path and makes only the port local. A page and its
    /// relative assets share one listener, which ends with this SSH link.
    pub(crate) async fn reach_page(&self, mut url: PageUrl) -> Result<PageUrl> {
        let Some(ports) = self.forwarded_ports.clone() else {
            return Ok(url);
        };
        let remote_port = url.port;
        let client = self.client.clone();
        url.port = self
            .rt
            .spawn(async move {
                let mut ports = ports.lock().await;
                if let Some(&local) = ports.get(&remote_port) {
                    return Ok(local);
                }
                let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
                let local = listener.local_addr()?.port();
                let link = client.clone();
                tokio::spawn(async move {
                    let forward =
                        sandhill_link::forward::forward(listener, remote_port, move || {
                            Some(client.clone())
                        });
                    tokio::select! {
                        _ = link.wait_closed() => {}
                        _ = forward => {}
                    }
                });
                ports.insert(remote_port, local);
                anyhow::Ok(local)
            })
            .await??;
        Ok(url)
    }

    /// Sends one request for the open project (`project`), so the daemon
    /// keeps the file's history under it, as today's app does.
    pub fn call_in_project<T>(
        &self,
        project: Option<String>,
        call: Call,
    ) -> impl Future<Output = Result<T>> + 'static
    where
        T: DeserializeOwned + Send + 'static,
    {
        let client = self.client.clone();
        let task = self
            .rt
            .spawn(async move { client.call_in_project::<T>(project, call).await });
        async move { Ok(task.await??) }
    }

    /// Sends a request after every earlier one sent this way, so Run All runs
    /// the cells in order.
    pub fn call_in_order<T>(&self, call: Call) -> impl Future<Output = Result<T>> + 'static
    where
        T: DeserializeOwned + Send + 'static,
    {
        let (reply, answer) = tokio::sync::oneshot::channel();
        let sent = self.queue.send((call, reply));
        async move {
            sent.map_err(|_| anyhow::anyhow!("the connection to sandhilld ended"))?;
            let value = answer
                .await
                .map_err(|_| anyhow::anyhow!("the connection to sandhilld ended"))??;
            Ok(serde_json::from_value(value)?)
        }
    }

    /// [`Self::call`] with a time limit, as Resources and Storage asks
    /// (`app/src/daemon.rs`'s `call_within`).
    pub fn call_within<T>(
        &self,
        call: Call,
        limit: std::time::Duration,
    ) -> impl Future<Output = Result<T>> + 'static
    where
        T: DeserializeOwned + Send + 'static,
    {
        let client = self.client.clone();
        let task = self.rt.spawn(async move {
            match tokio::time::timeout(limit, client.call::<T>(call)).await {
                Ok(answer) => answer.map_err(anyhow::Error::from),
                Err(_) => Err(anyhow::anyhow!("no answer within {} s", limit.as_secs())),
            }
        });
        async move { task.await? }
    }

    /// Stops the daemon and waits until it has gone: the link closes and
    /// the attach process ends well (`app/src/daemon.rs`).
    pub fn stop_confirmed(&self) -> impl Future<Output = Result<()>> + 'static {
        let client = self.client.clone();
        let child = self._child.clone();
        let task = self.rt.spawn(async move {
            tokio::time::timeout(std::time::Duration::from_secs(30), async {
                let _: serde_json::Value = client.call(Call::StopDaemon).await?;
                client.wait_closed().await;
                let status = child.lock().await.wait().await?;
                anyhow::ensure!(
                    status.success(),
                    "daemon exit was not confirmed: attach exited {status}"
                );
                anyhow::Ok(())
            })
            .await
            .context("daemon shutdown did not complete within 30 s")?
        });
        async move { task.await? }
    }

    /// Ends the connection now (the device menu's Disconnect and
    /// Reconnect): the `sandhilld attach` process is stopped, so the link
    /// closes whoever still holds it. The daemon and its kernels go on.
    pub fn close(&self) {
        let child = self._child.clone();
        self.rt.spawn(async move {
            let _ = child.lock().await.start_kill();
        });
    }

    /// Sends a request whose reply nobody waits for.
    pub fn fire(&self, call: Call) {
        let client = self.client.clone();
        self.rt.spawn(async move {
            if let Err(err) = client.call::<serde_json::Value>(call).await {
                tracing::warn!("{err:#}");
            }
        });
    }
}
