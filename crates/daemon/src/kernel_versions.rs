//! Which R or Python a kernel runs, for its name (Juanjose, 2026-11-15: "R
//! 4.6.2 · Ark", "Python 3.12 (omicverse)"). A kernel that isn't running
//! can't say, so its program is asked once (`python --version`,
//! `R --version`) and the answer kept while that program is unchanged.
//! Nothing in a project runs.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use jupyter_protocol::JupyterKernelspec;

use crate::kernelspecs::Search;

/// How long a program may take to say its version.
const ASK_LIMIT: Duration = Duration::from_secs(5);

/// A program's modification time when asked, and what it said.
type Answer = (Option<SystemTime>, Option<String>);

/// Answers by program.
static ANSWERS: Mutex<Option<HashMap<PathBuf, Answer>>> = Mutex::new(None);

/// For an R kernel, which one it is: Ark, or IRkernel.
pub fn engine(spec: &JupyterKernelspec) -> Option<&'static str> {
    if !spec.language.eq_ignore_ascii_case("r") {
        return None;
    }
    let program = spec.argv.first().map(|p| file_name(p))?;
    if matches!(program.as_str(), "ark" | "ark.exe") {
        Some("Ark")
    } else if spec.argv.iter().any(|arg| arg.contains("IRkernel")) {
        Some("IRkernel")
    } else {
        None
    }
}

/// The versions of `specs`' languages, asked of their programs at once.
/// The search path is used for a bare program name if the kernel sets no PATH.
pub fn versions(specs: &[&JupyterKernelspec], search: &Search) -> Vec<Option<String>> {
    std::thread::scope(|scope| {
        let asks: Vec<_> = specs
            .iter()
            .map(|spec| scope.spawn(move || version(spec, search)))
            .collect();
        asks.into_iter()
            .map(|ask| ask.join().ok().flatten())
            .collect()
    })
}

/// The R or Python a kernel runs, as its kernelspec says: Python's own
/// program (not a wrapper such as `conda run` or `uv run`), the R at Ark's
/// R_HOME else the first on PATH, or IRkernel's `R` or `Rscript`. As
/// given, not with links followed: a venv's `python` is a link that picks
/// its environment. The search path is used for a bare program name if the
/// kernel sets no PATH.
pub(crate) fn program(spec: &JupyterKernelspec, search: &Search) -> Option<PathBuf> {
    let language = spec.language.to_ascii_lowercase();
    let vars = spec.env.as_ref();
    let kernel_path = vars
        .and_then(|vars| vars.get("PATH"))
        .map(|p| p.as_ref())
        .or(search.path.as_deref());
    if language.starts_with("python") {
        let program = spec.argv.first()?;
        // Wrappers (`conda run`, `uv run`) aren't asked.
        if !file_name(program).starts_with("python") {
            return None;
        }
        locate(program, kernel_path, search)
    } else if language == "r" {
        match engine(spec) {
            // Ark runs the R at R_HOME, else the first on PATH.
            Some("Ark") => match vars.and_then(|vars| vars.get("R_HOME")) {
                Some(home) => {
                    let program = Path::new(home).join("bin/R");
                    search.is_file(&program).then_some(program)
                }
                None => locate("R", kernel_path, search),
            },
            _ => {
                let program = spec.argv.first()?;
                if !matches!(file_name(program).as_str(), "R" | "Rscript") {
                    return None;
                }
                locate(program, kernel_path, search)
            }
        }
    } else {
        None
    }
}

fn version(spec: &JupyterKernelspec, search: &Search) -> Option<String> {
    let vars = spec.env.as_ref();
    let kernel_path = vars
        .and_then(|vars| vars.get("PATH"))
        .map(|p| p.as_ref())
        .or(search.path.as_deref());
    let program = program(spec, search)?;
    let program = std::fs::canonicalize(&program).unwrap_or(program);
    let modified = std::fs::metadata(&program).and_then(|m| m.modified()).ok();
    if let Some((when, said)) = ANSWERS
        .lock()
        .ok()
        .and_then(|answers| answers.as_ref()?.get(&program).cloned())
        && when == modified
    {
        return said;
    }
    let said = ask(&program, vars, kernel_path, search);
    if let Ok(mut answers) = ANSWERS.lock() {
        answers
            .get_or_insert_with(HashMap::new)
            .insert(program, (modified, said.clone()));
    }
    said
}

/// Runs `<program> --version` and returns the version number it printed.
fn ask(
    program: &Path,
    vars: Option<&HashMap<String, String>>,
    path: Option<&OsStr>,
    search: &Search,
) -> Option<String> {
    let mut command = Command::new(program);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(vars) = vars {
        command.envs(vars);
    }
    if let Some(path) = path {
        if cfg!(target_os = "macos") {
            command.env(
                "PATH",
                crate::paths::filter_discovery_path(path, |p| search.permits(p))?,
            );
        } else if vars.is_none() {
            command.env("PATH", path);
        }
    } else if cfg!(target_os = "macos")
        && let Some(path) = crate::paths::discovery_path()
    {
        command.env("PATH", path);
    }
    let mut child = command.spawn().ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < ASK_LIMIT => {
                std::thread::sleep(Duration::from_millis(10))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let output = child.wait_with_output().ok()?;
    // Python 2 says it on stderr.
    [output.stdout, output.stderr]
        .iter()
        .find_map(|bytes| sandhill_proto::version_in(&String::from_utf8_lossy(bytes)))
}

/// A program by path, or by name on `path`.
fn locate(program: &str, path: Option<&OsStr>, search: &Search) -> Option<PathBuf> {
    if program.contains('/') {
        let program = PathBuf::from(program);
        return search.is_file(&program).then_some(program);
    }
    std::env::split_paths(path?)
        .map(|dir| dir.join(program))
        .find(|candidate| search.is_file(candidate))
}

fn file_name(program: &str) -> String {
    Path::new(program)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}
