//! Temporary folders for tests that start kernels, daemons or their helpers.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const APP_DAEMON: &str = ".app-sandhilld";

/// A test's temporary folder. Kernels outlive their daemon by design, so
/// shut down the processes that name it before the folder is deleted.
pub struct TempDir {
    dir: tempfile::TempDir,
    roots: Vec<String>,
    /// A broken rule stops the test program at once, without this drop.
    _before_stopping: sandhill_proto::checks::BeforeStopping,
}

pub fn tempdir() -> io::Result<TempDir> {
    tempfile::tempdir().map(TempDir::new)
}

#[allow(dead_code)]
pub fn tempdir_in(base: &Path) -> io::Result<TempDir> {
    tempfile::tempdir_in(base).map(TempDir::new)
}

impl TempDir {
    fn new(dir: tempfile::TempDir) -> Self {
        let mut roots = vec![dir.path().to_string_lossy().into_owned()];
        if let Ok(real) = dir.path().canonicalize()
            && real != dir.path()
        {
            roots.push(real.to_string_lossy().into_owned());
        }
        let _before_stopping = sandhill_proto::checks::before_stopping({
            let roots = roots.clone();
            move || {
                let _ = stop_processes(&roots);
            }
        });
        Self {
            dir,
            roots,
            _before_stopping,
        }
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// The headless app can schedule an attach on a background thread even
    /// as its window is closing. Give it an executable path we can close
    /// before stopping its daemon.
    #[allow(dead_code)]
    pub fn app_daemon(&self, executable: &Path) -> io::Result<PathBuf> {
        let launcher = self.path().join(APP_DAEMON);
        let executable = executable.canonicalize()?;
        // There already for an app that is opened a second time.
        if std::fs::read_link(&launcher).ok().as_ref() != Some(&executable) {
            std::os::unix::fs::symlink(executable, &launcher)?;
        }
        Ok(launcher)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let launcher = self.path().join(APP_DAEMON);
        let closed = std::fs::remove_file(launcher).or_else(|err| {
            if err.kind() == io::ErrorKind::NotFound {
                Ok(())
            } else {
                Err(err)
            }
        });
        let stopped = stop_processes(&self.roots);
        if let Err(err) = closed.map_err(|e| e.to_string()).and(stopped) {
            // Keep the connection files and logs if the cleanup itself failed.
            self.dir.disable_cleanup(true);
            let message = format!(
                "could not clean up test processes in {}: {err}",
                self.path().display()
            );
            if std::thread::panicking() {
                eprintln!("{message}");
            } else {
                panic!("{message}");
            }
        }
    }
}

fn stop_processes(roots: &[String]) -> Result<(), String> {
    // It takes some hundredths of a second, and seconds on a busy Mac.
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut quiet = false;
    loop {
        let remaining = match processes(roots) {
            Ok(mut live) => {
                if live.is_empty() && quiet {
                    return Ok(());
                }
                quiet = live.is_empty();
                // Bridges can launch daemons, and daemons can launch kernels.
                live.sort_unstable_by_key(|p| p.order);
                for p in &live {
                    // Kernels and detached daemons lead their own group.
                    let target = if p.pid == p.group { -p.pid } else { p.pid };
                    // SAFETY: this process names the test's private folder.
                    unsafe { libc::kill(target, libc::SIGKILL) };
                }
                format!(
                    "processes still running: {:?}",
                    live.iter().map(|p| p.pid).collect::<Vec<_>>()
                )
            }
            Err(err) => {
                quiet = false;
                err.to_string()
            }
        };
        if Instant::now() >= deadline {
            return Err(remaining);
        }
        // A fork can be between the old program and its new arguments.
        std::thread::sleep(Duration::from_millis(15));
    }
}

struct Process {
    pid: libc::pid_t,
    group: libc::pid_t,
    order: u8,
}

fn processes(roots: &[String]) -> io::Result<Vec<Process>> {
    let listed = Command::new("/bin/ps")
        .args(["-ww", "-axo", "pid=,pgid=,uid=,stat=,command="])
        .output()?;
    if !listed.status.success() {
        return Err(io::Error::other(format!(
            "ps exited with {}",
            listed.status
        )));
    }
    let own = std::process::id() as libc::pid_t;
    let uid = unsafe { libc::geteuid() };
    Ok(String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter_map(|line| {
            let mut command = line.trim_start();
            let mut column = || {
                let (value, rest) = command.split_once(char::is_whitespace)?;
                command = rest.trim_start();
                Some(value)
            };
            let pid = column()?.parse::<libc::pid_t>().ok()?;
            let group = column()?.parse().ok()?;
            let owner = column()?.parse::<libc::uid_t>().ok()?;
            let status = column()?;
            if pid <= 1
                || pid == own
                || owner != uid
                || status.starts_with('Z')
                || !roots.iter().any(|root| names_folder(command, root))
            {
                return None;
            }
            let order = if command.contains("sandhilld") && command.contains(" attach ") {
                0
            } else if command.contains("sandhilld")
                && (command.contains(" serve ") || command.ends_with(" serve"))
            {
                1
            } else {
                2
            };
            Some(Process { pid, group, order })
        })
        .collect())
}

fn names_folder(command: &str, root: &str) -> bool {
    command.match_indices(root).any(|(start, _)| {
        command[..start]
            .chars()
            .next_back()
            .is_none_or(|c| c.is_whitespace() || matches!(c, '=' | '\'' | '"'))
            && command[start + root.len()..]
                .chars()
                .next()
                .is_none_or(|c| c.is_whitespace() || matches!(c, '/' | '\'' | '"'))
    })
}
