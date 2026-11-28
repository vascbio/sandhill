//! Single-cell read counting uses simpleaf for the molecules. The caller
//! and the two Matrix Market outputs stay on the device.

pub(super) mod finding;
pub(super) mod joined;
pub(super) mod kit;
pub(super) mod matrix;
pub(super) mod quality;

use std::path::Path;
use std::process::{Command, ExitStatus};
use std::time::Duration;

use anyhow::Result;

pub(super) fn command(program: &Path, home: &Path) -> Command {
    let mut start = if cfg!(target_os = "linux") {
        let mut nice = Command::new("/usr/bin/nice");
        nice.args(["-n", "10"]).arg(program);
        nice
    } else {
        Command::new(program)
    };
    start
        .env("ALEVIN_FRY_HOME", home)
        .env("TMPDIR", home)
        .env("PATH", "/usr/bin:/bin");
    start
}

pub(super) fn simpleaf_paths(simpleaf: &Path, bin: &Path, home: &Path) -> Command {
    let mut start = command(simpleaf, home);
    start
        .arg("set-paths")
        .arg("--piscem")
        .arg(bin.join("piscem"))
        .arg("--alevin-fry")
        .arg(bin.join("alevin-fry"));
    start
}

pub(super) fn wait(command: &mut Command, check: &dyn Fn() -> Result<()>) -> Result<ExitStatus> {
    check()?;
    // Stop the whole tree, including the tools simpleaf starts.
    use std::os::unix::process::CommandExt;
    let mut child = command.process_group(0).spawn()?;
    loop {
        if let Some(exit) = child.try_wait()? {
            return Ok(exit);
        }
        if let Err(error) = check() {
            if let Ok(pid) = i32::try_from(child.id()) {
                // SAFETY: A negative process ID targets the child's own group.
                unsafe { libc::kill(-pid, libc::SIGTERM) };
            }
            for _ in 0..10 {
                if child.try_wait()?.is_some() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            if let Ok(pid) = i32::try_from(child.id()) {
                // SAFETY: Only the private group created above is signalled.
                unsafe { libc::kill(-pid, libc::SIGKILL) };
            }
            let _ = child.wait();
            return Err(error);
        }
        std::thread::sleep(Duration::from_millis(140));
    }
}
