//! A parent that stays, for a kernel that would end with the daemon.
//!
//! Kernels outlive the daemon (`docs/decisions/devices.md`), but Ark on Linux
//! ends R a few seconds after the process that started it is gone, and has no
//! option against it (`parent_monitor.rs` in Ark 0.1.252, with Linux's
//! `PR_SET_PDEATHSIG`). So a small shell starts Ark and waits for it, as
//! Bubblewrap does under Sandhill's lock. It has nothing else to do and ends
//! right after Ark.

use std::path::Path;
use std::process::Command;

/// Starts its first word with the others and stays until that ends. What
/// follows keeps the shell from becoming the program itself.
const STAYS: &str = "\"$0\" \"$@\"; exit $?";

/// `command` under a shell that stays, for Ark on Linux; `None` where nothing
/// is needed, or this computer has no `setsid`, which gives the kernel a group
/// of its own to be signalled by.
pub(super) fn keeps(command: &Command, engine: Option<&str>) -> Option<Command> {
    if !cfg!(target_os = "linux") || engine != Some("Ark") {
        return None;
    }
    let setsid = ["/usr/bin/setsid", "/bin/setsid"]
        .into_iter()
        .find(|path| crate::own_env::executable(Path::new(path)));
    let Some(setsid) = setsid else {
        tracing::warn!("no setsid here, so Ark ends with the daemon");
        return None;
    };
    Some(under(command, setsid))
}

fn under(command: &Command, setsid: &str) -> Command {
    let mut shell = Command::new("/bin/sh");
    shell.args(["-c", STAYS, setsid]).arg(command.get_program());
    crate::quick::own_lock::carry_over(command, &mut shell);
    shell
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ark_on_linux_needs_a_parent_that_stays() {
        let command = Command::new("/bin/echo");
        assert!(keeps(&command, Some("IRkernel")).is_none());
        assert!(keeps(&command, None).is_none());
        assert_eq!(
            keeps(&command, Some("Ark")).is_some(),
            cfg!(target_os = "linux")
        );
    }

    /// The program's words, variables, folder and exit code are its own; the
    /// shell is there as long as it is. (`env` stands in for `setsid`, which
    /// a Mac doesn't have.)
    #[test]
    fn the_program_runs_as_it_would_alone() {
        let folder = tempfile::tempdir().unwrap();
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", "echo \"$PPID|$1|$2|$KEPT|$PWD\"; exit 7", "x"])
            .args(["two  words", "$(echo no) 'quoted'"])
            .env("KEPT", "yes")
            .current_dir(folder.path().canonicalize().unwrap());
        let child = under(&command, "/usr/bin/env")
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let shell = child.id();
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(7));
        assert_eq!(
            String::from_utf8(output.stdout).unwrap().trim_end(),
            format!(
                "{shell}|two  words|$(echo no) 'quoted'|yes|{}",
                folder.path().canonicalize().unwrap().display()
            )
        );
    }
}
