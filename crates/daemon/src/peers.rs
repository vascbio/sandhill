//! Whose connection it is: an agent's, or anybody else's. An agent that has
//! a command line can open a connection of its own, by `sandhilld attach` or
//! on the socket, and says nothing of it there. The programs that started
//! the one at the other end tell (Juanjose, 2026-12-25,
//! `docs/decisions/agents.md`).
//!
//! It is a hurdle and no wall: what they don't tell, such as a program left
//! running when its parent ended or one that came over ssh, goes on as
//! anybody's. `SANDHILL_TERMINAL` isn't asked, for it is inherited: an app
//! opened from an agent's terminal could carry it, and the user's own window
//! would then be taken for the agent's.

use std::path::Path;

use tokio::net::UnixStream;

use crate::agents;
use crate::lifecycle::ProcessIdentity;
use crate::terminal::Terminals;

/// More parents than any program has. They are read one by one while others
/// end, so nothing else promises an end.
const PARENTS: usize = 64;

/// What the app's own program is called in its bundle. The command line tool
/// has the same name, so the folders count.
const APP: &str = "Sandhill.app/Contents/MacOS/sandhill";

/// Programs that run a script, whose name is then the script's: Claude Code
/// and Codex are both also installed as one.
const INTERPRETERS: [&str; 6] = ["node", "bun", "sh", "bash", "dash", "zsh"];

/// Whether an agent in one of `terminals` started the program that connected
/// on `stream`. To be asked as soon as it connects: parents end.
pub(crate) fn from_agent(stream: &UnixStream, terminals: &Terminals) -> bool {
    let peer = stream.peer_cred().ok().and_then(|peer| peer.pid());
    let Some(pid) = peer.and_then(|pid| u32::try_from(pid).ok()) else {
        return false;
    };
    started_by_agent(and_parents(pid), |id| terminals.kind(id))
}

/// The program `pid` and those that started it, nearest first. This daemon
/// and what is above it are left out: it may itself have been started from
/// an agent's terminal, and the user's kernels run below it.
fn and_parents(pid: u32) -> impl Iterator<Item = Program> {
    let own = std::process::id();
    let above = move |pid: u32| (pid > 1 && pid != own).then_some(pid);
    std::iter::successors(above(pid), move |pid| {
        ProcessIdentity::parent(*pid).and_then(above)
    })
    .take(PARENTS)
    // One that can't be read says nothing, and its parents still count.
    .map(|pid| Program::read(pid).unwrap_or_default())
}

/// Whether an agent is in `line`, a program and its parents, on this side of
/// the nearest terminal that `kind` knows. A terminal is an agent's by its
/// kind, or by the agent that the user started in it: the shell there is the
/// user's own again once that has ended.
fn started_by_agent(
    line: impl IntoIterator<Item = Program>,
    kind: impl Fn(&str) -> Option<String>,
) -> bool {
    let mut agent = false;
    for program in line {
        // The user's window, whoever opened it.
        if program.is_app() {
            return false;
        }
        if let Some(kind) = program.terminal().and_then(&kind) {
            return agent || agents::is_agent(&kind);
        }
        agent |= program.is_agent();
    }
    // In no terminal of this daemon's: an agent elsewhere isn't Sandhill's
    // to tell, and may be what runs its tests.
    false
}

/// How a program was started.
#[derive(Debug, Default, PartialEq)]
struct Program {
    /// Its file, where the system says it as it was given: with links
    /// followed, Claude Code's is named after its version.
    path: String,
    args: Vec<String>,
}

impl Program {
    #[cfg(target_os = "linux")]
    fn read(pid: u32) -> Option<Self> {
        let line = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
        let line = line.strip_suffix(b"\0").unwrap_or(&line);
        let args = line.split(|byte| *byte == 0).map(text).collect();
        Some(Self {
            path: String::new(),
            args,
        })
    }

    #[cfg(target_os = "macos")]
    fn read(pid: u32) -> Option<Self> {
        let mut name = [
            libc::CTL_KERN,
            libc::KERN_PROCARGS2,
            i32::try_from(pid).ok()?,
        ];
        let mut ask = |buffer: *mut libc::c_void, size: &mut usize| {
            // SAFETY: `name` has the three parts said, `size` is how much of
            // `buffer` may be written, and a null buffer asks for the size.
            let answer = unsafe {
                libc::sysctl(
                    name.as_mut_ptr(),
                    name.len() as u32,
                    buffer,
                    size,
                    std::ptr::null_mut(),
                    0,
                )
            };
            (answer == 0).then_some(())
        };
        let mut size = 0;
        ask(std::ptr::null_mut(), &mut size)?;
        let mut buffer = vec![0_u8; size];
        ask(buffer.as_mut_ptr().cast(), &mut size)?;
        Self::parse(buffer.get(..size)?)
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    fn read(_pid: u32) -> Option<Self> {
        None
    }

    /// macOS's answer: how many arguments there are, the file, and then the
    /// arguments. The environment that follows is nobody's business.
    #[cfg(any(target_os = "macos", test))]
    fn parse(answer: &[u8]) -> Option<Self> {
        let (count, rest) = answer.split_first_chunk::<4>()?;
        let count = usize::try_from(i32::from_ne_bytes(*count)).ok()?;
        let end = rest.iter().position(|byte| *byte == 0)?;
        let (path, rest) = rest.split_at(end);
        let start = rest.iter().position(|byte| *byte != 0);
        let args = &rest[start.unwrap_or(rest.len())..];
        Some(Self {
            path: text(path),
            args: args
                .split(|byte| *byte == 0)
                .take(count)
                .map(text)
                .collect(),
        })
    }

    fn is_app(&self) -> bool {
        let first = self.args.first().map(String::as_str);
        [Some(self.path.as_str()), first]
            .into_iter()
            .flatten()
            .any(|path| Path::new(path).ends_with(APP))
    }

    /// The number of the terminal whose host this is (`terminal::Terminals`).
    fn terminal(&self) -> Option<&str> {
        match &self.args[..] {
            [_, host, flag, folder, ..] if host == "terminal-host" && flag == "--dir" => {
                Path::new(folder).file_name()?.to_str()
            }
            _ => None,
        }
    }

    fn is_agent(&self) -> bool {
        let mut args = self.args.iter().map(String::as_str);
        let first = args.next().unwrap_or_default();
        let named = |path: &str| agents::is_agent(name(path));
        if named(&self.path) || named(first) {
            return true;
        }
        let script = args.find(|arg| !arg.starts_with("--"));
        let runs = |path: &str| INTERPRETERS.contains(&name(path));
        (runs(&self.path) || runs(first)) && script.is_some_and(named)
    }
}

/// The last part of `path`; a login shell's starts with a dash.
fn name(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_prefix('-').unwrap_or(name)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(test)]
mod tests;
