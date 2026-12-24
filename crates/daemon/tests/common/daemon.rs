//! Starting an isolated daemon and running a test kernel.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sandhill_daemon::{Daemon, DaemonOptions, StateDir};
use sandhill_proto::client::Client;
use sandhill_proto::{Call, CellRef, EVENT_RUN_FINISHED, RunStarted};
use tokio::net::UnixListener;
use tokio::task::JoinHandle;

const RUN_TIMEOUT: Duration = Duration::from_secs(90);

pub struct TestDaemon {
    daemon: Arc<Daemon>,
    socket: PathBuf,
    server: JoinHandle<()>,
}

impl TestDaemon {
    pub async fn start(state: &Path) -> Self {
        let daemon = Daemon::open(StateDir::new(state)).await.unwrap();
        Self::serve(daemon, state)
    }

    /// One whose terminals run under `sandhilld`, not this test, with a home
    /// folder of their own.
    pub async fn with_terminals(state: &Path, sandhilld: &str) -> Self {
        std::fs::create_dir_all(state).unwrap();
        let options = DaemonOptions {
            executable: super::subprocess::sandhilld_with_own_home(sandhilld, state),
            socket: state.join("test.sock"),
            started_by: String::new(),
        };
        let opened = Daemon::open_with(StateDir::new(state), options).await;
        Self::serve(opened.unwrap(), state)
    }

    fn serve(daemon: Arc<Daemon>, state: &Path) -> Self {
        let socket = state.join("test.sock");
        let _ = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket).unwrap();
        let server = tokio::spawn({
            let daemon = daemon.clone();
            async move {
                let _ = daemon.serve(listener).await;
            }
        });
        Self {
            daemon,
            socket,
            server,
        }
    }

    /// As if its process had ended: the kernels go on, for the next one
    /// started on the same folder.
    pub fn leave_kernels(self) {
        self.server.abort();
        self.daemon.detach_all();
    }

    pub async fn client(&self) -> Client {
        Client::connect_unix(&self.socket).await.unwrap()
    }

    pub fn socket(&self) -> &Path {
        &self.socket
    }
}

pub async fn have_kernel(name: &str) -> bool {
    let found = super::find_kernel(name, None).await.is_ok();
    if !found {
        eprintln!("skipping: Jupyter kernel {name:?} is not installed");
    }
    found
}

/// Runs code, marked as `by`'s if given, and waits for it to finish.
pub async fn run(
    client: &mut Client,
    session: &str,
    code: &str,
    cell: Option<CellRef>,
    by: Option<&str>,
) -> String {
    client.subscribe(session, None).await.unwrap();
    let started: RunStarted = client
        .call(Call::Execute {
            session: session.into(),
            code: code.into(),
            cell,
            quiet: false,
            by: by.map(Into::into),
            quarto_text: None,
            chunk_lines: None,
        })
        .await
        .unwrap();
    let status = loop {
        let event = tokio::time::timeout(RUN_TIMEOUT, client.next_event())
            .await
            .expect("timed out waiting for the run")
            .expect("connection closed");
        if event.run.as_deref() == Some(started.run.as_str())
            && event.msg_type == EVENT_RUN_FINISHED
        {
            break event.content["status"].as_str().unwrap_or("").to_string();
        }
    };
    client.unsubscribe(session).await.unwrap();
    status
}
