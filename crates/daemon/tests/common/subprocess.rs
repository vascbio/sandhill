//! Setup for a test daemon running in a separate process.

use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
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

/// `sandhilld` for a daemon that runs inside the test program: the shells
/// of its terminals and jobs get a home folder beside `state`. Otherwise
/// they have the test program's own, usually the real one, and leave their
/// history there (`.zsh_history`, `.zsh_sessions`, `.bash_history`).
/// It drops `ZDOTDIR`, so it doesn't suit a test of Sandhill's own
/// environment in a zsh terminal.
pub fn sandhilld_with_own_home(executable: impl AsRef<Path>, state: &Path) -> PathBuf {
    let root = state.parent().unwrap_or(state);
    let home = root.join("shell-home");
    std::fs::create_dir_all(&home).unwrap();
    let quoted = |path: &Path| sandhill_proto::shell_quote(&path.to_string_lossy());
    let script = root.join("sandhilld-with-own-home");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nunset ZDOTDIR HISTFILE\nexport HOME={}\nexec {} \"$@\"\n",
            quoted(&home),
            quoted(executable.as_ref()),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    script
}

/// Connects when the child's socket is ready, within ten seconds.
pub async fn connect_when_ready(socket: &Path, interval: Duration) -> Result<Client, Elapsed> {
    // At once, or after some seconds on a busy Mac.
    timeout(Duration::from_secs(60), async {
        loop {
            if let Ok(client) = Client::connect_unix(socket).await {
                break client;
            }
            sleep(interval).await;
        }
    })
    .await
}
