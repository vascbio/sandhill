//! Setup for a test daemon running in a separate process.

use std::ffi::OsStr;
use std::path::Path;
use std::time::Duration;

use sandhill_proto::client::Client;
use tokio::process::Command;
use tokio::time::{error::Elapsed, sleep, timeout};

/// Starts with a cleared environment and a home owned by the test. Each
/// caller adds the paths and interpreter settings needed by its fixture.
/// The daemon knows it is a test's, so it finds no agent of this computer.
pub fn isolated_daemon(executable: impl AsRef<OsStr>, state: &Path, home: &Path) -> Command {
    let mut command = Command::new(executable);
    command
        .args(["--state-dir", state.to_str().unwrap(), "serve"])
        .env_clear()
        .envs(sandhill_daemon::test_runtime::daemon_env(
            home.parent().unwrap_or(home),
            false,
        ))
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin");
    command
}

/// Connects when the child's socket is ready, within ten seconds.
pub async fn connect_when_ready(socket: &Path, interval: Duration) -> Result<Client, Elapsed> {
    timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(client) = Client::connect_unix(socket).await {
                break client;
            }
            sleep(interval).await;
        }
    })
    .await
}
