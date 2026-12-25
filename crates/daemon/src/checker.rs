//! Whether a Console draft is finished while its kernel is busy (Juanjose,
//! 2026-12-17, Q1458 B): the session's own R or Python, started apart from
//! the kernel, parses the draft and runs nothing, so unfinished code gets
//! its `+` line instead of running because R was busy.
//!
//! - R: the R the kernel runs (`kernel_versions::program`), with
//!   `--vanilla --no-echo` and `R_DEFAULT_PACKAGES=NULL`: no profile, no
//!   `.Renviron`, no saved workspace and no package but base. It calls
//!   `parse()`, as R's own console does before it runs a line.
//! - Python: the kernel's Python with `-I -B` and the OmicVerse privacy hook
//!   first, as a kernel that ignores its environment gets it
//!   (`python_privacy::protect`): no `PYTHONPATH`, no user site folder, no
//!   bytecode written. It imports IPython and calls the `check_complete`
//!   that ipykernel answers Jupyter's is-complete request with.
//!
//! It starts at the session's first is-complete question, the Console's
//! first Enter, so it is ready once code runs, and lives as long as the
//! session's actor: when that ends its input is closed and it exits of
//! itself, killed after a second if it hasn't. A daemon that dies closes
//! the input as well. Under Sandhill's own R and Python it runs under the
//! same lock as the kernel, as a kernel that isn't kept.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use jupyter_protocol::JupyterKernelspec;
use sandhill_proto::IsCompleteReply;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout};
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

use crate::startup::R_CHARACTERS;

/// How long the checker may take to start (Python imports IPython).
const START_LIMIT: Duration = Duration::from_secs(15);
/// How long one answer may take once it has started.
const ANSWER_LIMIT: Duration = Duration::from_secs(2);
/// How long a checker whose input closed has to exit before it is killed.
const STOP_LIMIT: Duration = Duration::from_secs(1);
/// After a start that failed, how long before another is tried.
const RETRY_AFTER: Duration = Duration::from_secs(60);
/// The longest indent taken from Python's answer.
const LONGEST_INDENT: usize = 256;
/// The checker's own name among its arguments, then the session's id, so
/// it can be told apart (Activity Monitor, `ps`, the tests).
pub(crate) const LABEL: &str = "sandhill-check";

/// R's part: read a line, decode it, parse it and say how that went. The
/// decoding is inside the `tryCatch`: a NUL in the draft is an error of
/// that one line, not the end of the checker. Messages in English, so the
/// two that mean "not finished" read the same in any language. It comes in
/// [`R_CHECK_VAR`]: R's launcher rewrites the spaces, lines and tabs of a
/// `-e` and its `echo` may read backslashes.
const R_CHECK: &str = r#"local({
  input <- file("stdin")
  open(input)
  cat("ready\n")
  flush(stdout())
  repeat {
    line <- readLines(input, n = 1L, warn = FALSE)
    if (!length(line)) break
    answer <- tryCatch({
      n <- nchar(line, type = "bytes")
      code <- if (n >= 2L) rawToChar(as.raw(strtoi(substring(line,
        seq.int(1L, n - 1L, 2L), seq.int(2L, n, 2L)), 16L))) else ""
      Encoding(code) <- "UTF-8"
      parse(text = code, keep.source = FALSE)
      "complete"
    }, error = function(e) {
      said <- conditionMessage(e)
      if (grepl("unexpected end of input|INCOMPLETE_STRING", said)) "incomplete" else "invalid"
    })
    cat(answer, "\n", sep = "")
    flush(stdout())
  }
})"#;

/// What R runs, and the variable that holds [`R_CHECK`].
const R_RUN: &str = "eval(parse(text=Sys.getenv('SANDHILL_CHECK')))";
const R_CHECK_VAR: &str = "SANDHILL_CHECK";

/// Python's part: the same, with IPython's check, which gives the indent
/// of the next line as a number of spaces.
const PYTHON_CHECK: &str = r#"import sys
from IPython.core.inputtransformer2 import TransformerManager
check = TransformerManager().check_complete
out = sys.stdout
out.write("ready\n")
out.flush()
while True:
    line = sys.stdin.buffer.readline()
    if not line:
        break
    try:
        status, indent = check(bytes.fromhex(line.decode("ascii").strip()).decode("utf-8"))
    except Exception:
        status, indent = "unknown", None
    out.write(status if indent is None else "%s %d" % (status, indent))
    out.write("\n")
    out.flush()
"#;

/// What a session's kernel was started from.
pub(crate) struct Kernel {
    pub spec: JupyterKernelspec,
    /// Variables from the project's env files.
    pub env: Vec<(String, String)>,
    /// The project's folder.
    pub project: Option<PathBuf>,
}

/// How the checker finds its R or Python.
pub(crate) enum Source {
    /// The kernelspec this daemon started the kernel from.
    Started(Kernel),
    /// A kernel adopted after a daemon restart: its kernelspec is found
    /// again by name, at the first question.
    Adopted {
        kernel: String,
        project: Option<PathBuf>,
    },
}

enum Ask {
    /// Start, if not started.
    Warm,
    /// Answer about `code`: `otherwise` when the checker can't.
    Check {
        code: String,
        otherwise: IsCompleteReply,
        reply: oneshot::Sender<IsCompleteReply>,
    },
}

/// A session's checker. Dropping it stops the checker.
pub(crate) struct Checker {
    asks: mpsc::Sender<Ask>,
    /// Never sent on: dropped with the checker, which tells its task to stop.
    _stop: mpsc::Sender<()>,
    /// Whether it was asked to start: once, so a question never finds the
    /// queue full of starts (a question starts it again if it stopped).
    warmed: std::cell::Cell<bool>,
}

impl Checker {
    /// Starts nothing yet: the checker's process starts at the first
    /// question. `kernels_dir` is the daemon's folder of kernels, where it
    /// runs; `session` names it among its arguments.
    pub(crate) fn new(source: Source, kernels_dir: PathBuf, session: &str) -> Checker {
        let (asks, asked) = mpsc::channel(16);
        let (stop, stopped) = mpsc::channel(1);
        let state = State {
            source: Some(source),
            launch: None,
            kernels_dir,
            session: session.to_owned(),
            running: None,
            failed: None,
        };
        tokio::spawn(state.serve(asked, stopped));
        Checker {
            asks,
            _stop: stop,
            warmed: std::cell::Cell::new(false),
        }
    }

    /// Starts the checker if it hasn't started, without waiting for it.
    pub(crate) fn warm(&self) {
        if !self.warmed.replace(true) {
            let _ = self.asks.try_send(Ask::Warm);
        }
    }

    /// Answers about `code` on `reply`, without waiting: `otherwise` when
    /// it can't.
    pub(crate) fn check(
        &self,
        code: String,
        otherwise: IsCompleteReply,
        reply: oneshot::Sender<IsCompleteReply>,
    ) {
        if let Err(not_sent) = self.asks.try_send(Ask::Check {
            code,
            otherwise,
            reply,
        }) && let Ask::Check {
            otherwise, reply, ..
        } = not_sent.into_inner()
        {
            let _ = reply.send(otherwise);
        }
    }
}

/// The line sent for `code`: its UTF-8 bytes in hex, then a newline, so
/// any draft (newlines, NUL, any script) is one line of ASCII.
pub(crate) fn line(code: &str) -> String {
    let mut line = sandhill_proto::hex(code.as_bytes());
    line.push('\n');
    line
}

/// What the checker's answer `said` means; `None` when it couldn't say.
pub(crate) fn answer(said: &str) -> Option<IsCompleteReply> {
    let mut words = said.split_whitespace();
    let reply = match words.next()? {
        "complete" => IsCompleteReply::Complete,
        "invalid" => IsCompleteReply::Invalid,
        "incomplete" => IsCompleteReply::Incomplete {
            indent: words
                .next()
                .and_then(|n| n.parse::<usize>().ok())
                .filter(|&n| n > 0)
                .map(|n| " ".repeat(n.min(LONGEST_INDENT))),
        },
        _ => return None,
    };
    words.next().is_none().then_some(reply)
}

/// How to start the checker.
struct Launch {
    python: bool,
    program: PathBuf,
    kernel: Kernel,
    /// Sandhill's own R and Python, when they are the ones used.
    own: Option<PathBuf>,
}

struct State {
    source: Option<Source>,
    /// Found at the first question; `None` inside when there is none.
    launch: Option<Option<Launch>>,
    kernels_dir: PathBuf,
    session: String,
    running: Option<Running>,
    /// When a start last failed.
    failed: Option<Instant>,
}

impl State {
    async fn serve(mut self, mut asked: mpsc::Receiver<Ask>, mut stopped: mpsc::Receiver<()>) {
        loop {
            let ask = tokio::select! {
                biased;
                _ = stopped.recv() => break,
                ask = asked.recv() => match ask {
                    Some(ask) => ask,
                    None => break,
                },
            };
            tokio::select! {
                biased;
                _ = stopped.recv() => break,
                () = self.handle(ask) => {}
            }
        }
        if let Some(running) = self.running.take() {
            running.stop().await;
        }
    }

    async fn handle(&mut self, ask: Ask) {
        match ask {
            Ask::Warm => {
                self.ready().await;
            }
            Ask::Check {
                code,
                otherwise,
                reply,
            } => {
                if reply.is_closed() {
                    return;
                }
                let answer = self.answer(&code).await;
                let _ = reply.send(answer.unwrap_or(otherwise));
            }
        }
    }

    async fn answer(&mut self, code: &str) -> Option<IsCompleteReply> {
        let running = self.ready().await?;
        match running.ask(code).await {
            Ok(answer) => answer,
            Err(err) => {
                // Started again at the next question.
                tracing::info!("the Console's checker stopped answering: {err:#}");
                if let Some(running) = self.running.take() {
                    running.stop().await;
                }
                None
            }
        }
    }

    /// The running checker, started if it isn't and can be.
    async fn ready(&mut self) -> Option<&mut Running> {
        if self.running.is_none() {
            if self.failed.is_some_and(|at| at.elapsed() < RETRY_AFTER) {
                return None;
            }
            if self.launch.is_none() {
                let source = self.source.take()?;
                let found = find(source, self.kernels_dir.clone()).await;
                if found.is_none() {
                    tracing::info!(
                        "no R or Python found to check session {}'s Console drafts",
                        self.session
                    );
                }
                self.launch = Some(found);
            }
            let launch = self.launch.as_ref()?.as_ref()?;
            match Running::start(launch, &self.kernels_dir, &self.session).await {
                Ok(running) => {
                    self.running = Some(running);
                    self.failed = None;
                }
                Err(err) => {
                    tracing::info!("the Console's checker could not start: {err:#}");
                    self.failed = Some(Instant::now());
                    return None;
                }
            }
        }
        self.running.as_mut()
    }
}

/// The R or Python to start, from the kernelspec.
async fn find(source: Source, kernels_dir: PathBuf) -> Option<Launch> {
    let own = crate::kernel::own_folder(&kernels_dir);
    let kernel = match source {
        Source::Started(kernel) => kernel,
        Source::Adopted { kernel, project } => {
            let found = crate::kernel::find_named(&kernel, project.as_deref(), own.clone()).await;
            Kernel {
                spec: found.ok()?.dir.kernelspec,
                env: Vec::new(),
                project,
            }
        }
    };
    tokio::task::spawn_blocking(move || {
        let language = crate::cells::normalize_language(&kernel.spec.language);
        let search = crate::kernelspecs::Search::from_env()
            .in_project(kernel.project.as_deref())
            .in_own(own.clone());
        let mut program = crate::kernel_versions::program(&kernel.spec, &search)?;
        if language == "r" && program.file_name().is_some_and(|name| name == "Rscript") {
            // IRkernel run by Rscript: the R beside it.
            program = program.with_file_name("R");
            if !search.is_file(&program) {
                return None;
            }
        }
        // Under Sandhill's own R and Python, its own only, as the kernel.
        if let Some(folder) = &own
            && !crate::own_env::inside(folder, &program)
        {
            return None;
        }
        let python = match language.as_str() {
            "python" => true,
            "r" => false,
            _ => return None,
        };
        Some(Launch {
            python,
            program,
            kernel,
            own,
        })
    })
    .await
    .ok()
    .flatten()
}

/// A checker that is running.
struct Running {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Running {
    async fn start(launch: &Launch, kernels_dir: &Path, session: &str) -> Result<Running> {
        let mut command = command(launch, kernels_dir, session).await?;
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let mut child = command
            .spawn()
            .with_context(|| format!("cannot start {}", launch.program.display()))?;
        let input = child.stdin.take().context("no input")?;
        let output = BufReader::new(child.stdout.take().context("no output")?);
        let mut running = Running {
            child,
            input,
            output,
        };
        // An R that can't be kept quiet shows its code first.
        tokio::time::timeout(START_LIMIT, async {
            loop {
                if running.read_line().await? == "ready" {
                    return anyhow::Ok(());
                }
            }
        })
        .await
        .context("it took too long to start")??;
        Ok(running)
    }

    /// The answer about `code`; `None` when the checker couldn't say.
    async fn ask(&mut self, code: &str) -> Result<Option<IsCompleteReply>> {
        tokio::time::timeout(ANSWER_LIMIT, async {
            self.input.write_all(line(code).as_bytes()).await?;
            self.input.flush().await?;
            let said = self.read_line().await?;
            anyhow::Ok(answer(&said))
        })
        .await
        .context("no answer in time")?
    }

    async fn read_line(&mut self) -> Result<String> {
        let mut said = String::new();
        if self.output.read_line(&mut said).await? == 0 {
            bail!("it exited");
        }
        Ok(said.trim().to_owned())
    }

    /// Closes its input, which ends it, and kills it if it hasn't ended
    /// within [`STOP_LIMIT`].
    async fn stop(self) {
        let Running {
            mut child, input, ..
        } = self;
        drop(input);
        if tokio::time::timeout(STOP_LIMIT, child.wait())
            .await
            .is_err()
        {
            let _ = child.start_kill();
            let _ = child.wait().await;
        }
    }
}

/// The checker's command: the kernel's program, variables and lock, with
/// the switches that keep it from running anything but the check.
async fn command(
    launch: &Launch,
    kernels_dir: &Path,
    session: &str,
) -> Result<tokio::process::Command> {
    let program = launch.program.to_string_lossy().into_owned();
    let argv: Vec<String> = if launch.python {
        let mut argv = vec![
            program,
            "-I".into(),
            "-B".into(),
            "-c".into(),
            PYTHON_CHECK.into(),
            LABEL.into(),
            session.into(),
        ];
        crate::python_privacy::protect(&mut argv);
        argv
    } else {
        vec![
            program,
            "--vanilla".into(),
            "--no-echo".into(),
            "-e".into(),
            R_RUN.into(),
            "--args".into(),
            LABEL.into(),
            session.into(),
        ]
    };
    let mut command = std::process::Command::new(&argv[0]);
    command.args(&argv[1..]).current_dir(kernels_dir);
    // The kernel's variables, as `kernel::launch` gives them.
    let kernel = &launch.kernel;
    let mut vars = kernel.spec.env.clone().unwrap_or_default();
    for (key, value) in &kernel.env {
        vars.entry(key.clone()).or_insert_with(|| value.clone());
    }
    if let Some(path) = crate::paths::program_path() {
        vars.entry("PATH".into())
            .or_insert_with(|| path.to_string_lossy().into_owned());
    }
    command.envs(vars);
    if let Some(folder) = &launch.own {
        crate::own_env::apply(&mut command, folder);
    }
    if launch.python {
        crate::python_privacy::environment(&mut command, kernels_dir)?;
        command.env("PYTHONDONTWRITEBYTECODE", "1");
    } else {
        command
            .env(R_CHECK_VAR, format!("{R_CHARACTERS}\n{R_CHECK}"))
            .env("R_DEFAULT_PACKAGES", "NULL")
            .env("LANGUAGE", "en");
    }
    let lock = match (&launch.own, kernels_dir.parent()) {
        (Some(_), Some(state)) => {
            crate::quick::own_lock::current_async(state.join(crate::quick::record::FILE)).await
        }
        _ => None,
    };
    if let Some(lock) = lock {
        let run = crate::quick::own_lock::Run::Kernel { persistent: false };
        command = lock
            .wrap(&command, &[], run)
            .context("the lock for Sandhill's own R and Python")?;
    }
    Ok(tokio::process::Command::from(command))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn answers_are_read() {
        use IsCompleteReply::*;
        assert_eq!(answer("complete"), Some(Complete));
        assert_eq!(answer("invalid"), Some(Invalid));
        assert_eq!(answer("incomplete"), Some(Incomplete { indent: None }));
        assert_eq!(answer("incomplete 0"), Some(Incomplete { indent: None }));
        assert_eq!(
            answer("incomplete 4"),
            Some(Incomplete {
                indent: Some("    ".into())
            })
        );
        assert_eq!(
            answer("incomplete 100000"),
            Some(Incomplete {
                indent: Some(" ".repeat(LONGEST_INDENT))
            })
        );
        for said in ["unknown", "", "ready", "complete now", "incomplete x y"] {
            assert_eq!(answer(said), None, "{said:?}");
        }
    }

    /// A kernel run through a wrapper (`conda run`, `uv run`, `env`) has no
    /// R or Python of its own to start apart: the checker answers what it is
    /// told to when it can't ("busy" while the kernel is busy, so Enter
    /// waits for the kernel), and starts nothing.
    #[tokio::test]
    async fn a_wrapped_kernel_has_no_checker() {
        // No kernel is looked up: the wrapper is seen in the kernel's own
        // command, before any search.
        let state = tempfile::tempdir().unwrap();
        let spec: JupyterKernelspec = serde_json::from_value(serde_json::json!({
            "argv": ["/usr/bin/env", "python3", "-m", "ipykernel_launcher", "-f", "{connection_file}"],
            "display_name": "Wrapped Python",
            "language": "python",
        }))
        .unwrap();
        let source = Source::Started(Kernel {
            spec,
            env: Vec::new(),
            project: None,
        });
        let checker = Checker::new(source, state.path().join("kernels"), "wrapped");
        checker.warm();
        for otherwise in [IsCompleteReply::Busy, IsCompleteReply::Unknown] {
            let (reply, answer) = oneshot::channel();
            checker.check("for i in range(3):".into(), otherwise.clone(), reply);
            let said = tokio::time::timeout(Duration::from_secs(10), answer)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(said, otherwise);
        }
    }

    proptest! {
        /// Any draft is sent as one line of hex that reads back as the
        /// draft: newlines, NUL and any script included.
        #[test]
        fn any_draft_is_one_line(code in any::<String>()) {
            let sent = line(&code);
            prop_assert!(sent.ends_with('\n'));
            let hex = &sent[..sent.len() - 1];
            prop_assert!(hex.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
            let bytes: Vec<u8> = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect();
            prop_assert_eq!(String::from_utf8(bytes).unwrap(), code);
        }
    }
}
