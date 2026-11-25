//! A single nsh window connected to a login shell on a real pseudo-terminal.

#[path = "check/mod.rs"]
mod check;

use std::{
    cell::Cell,
    io::{Read, Write},
    path::PathBuf,
    rc::Rc,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

use anyhow::{Context, Result};
use nsh_core::{element::Root, prelude::*};
use nsh_platform_macos::{AppOptions, AppSource, Appearance, run_app};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use sandhill_next_terminal::{
    GhosttyTerminal, GhosttyTerminalApi, GhosttyTerminalEvent, ghostty_terminal,
    register_native_terminal,
};

static CHECK: OnceLock<PathBuf> = OnceLock::new();
static NATIVE: OnceLock<()> = OnceLock::new();
static CHECK_FAILED: AtomicBool = AtomicBool::new(false);

enum Input {
    Bytes(Vec<u8>),
    Size(u32, u32),
}

struct Shell {
    input: mpsc::Sender<Input>,
    output: mpsc::Receiver<Vec<u8>>,
}

impl Shell {
    fn start() -> Result<Self> {
        let pty = native_pty_system().openpty(pty_size(80, 24))?;
        let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into());
        let mut command = CommandBuilder::new(shell);
        command.args(["-l", "-i"]);
        command.cwd(std::env::current_dir()?);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("TERM_PROGRAM", "Sandhill");
        if CHECK.get().is_some() {
            // Keep account and cloud context from the user's prompt out of
            // the check pictures. The shell still runs its login startup.
            command.env(
                "STARSHIP_CONFIG",
                example_data().join("check-starship.toml"),
            );
        }
        let mut child = pty.slave.spawn_command(command)?;
        drop(pty.slave);

        let mut reader = pty.master.try_clone_reader()?;
        let mut writer = pty.master.take_writer()?;
        let (output, receive) = mpsc::sync_channel(64);
        std::thread::spawn(move || {
            let mut buf = [0; 32 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if output.send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        });
        let (input, requests) = mpsc::channel();
        std::thread::spawn(move || {
            for input in requests {
                let result = match input {
                    Input::Bytes(bytes) => writer.write_all(&bytes).map_err(anyhow::Error::from),
                    Input::Size(cols, rows) => {
                        pty.master.resize(pty_size(cols as u16, rows as u16))
                    }
                };
                if let Err(error) = result {
                    tracing::debug!(%error, "shell input ended");
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            if let Err(error) = child.wait() {
                tracing::warn!(%error, "cannot wait for the login shell");
            }
        });
        Ok(Self {
            input,
            output: receive,
        })
    }
}

fn pty_size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        cols,
        rows,
        pixel_width: 0,
        pixel_height: 0,
    }
}

#[component]
fn Demo() -> impl IntoElement {
    let shell = match Shell::start() {
        Ok(shell) => shell,
        Err(error) => return text(format!("Could not start the shell. {error:#}")).into_element(),
    };

    let terminal = component_ref::<GhosttyTerminal>();
    let command = shell.input.clone();
    let total_bytes = Rc::new(Cell::new(0));
    let total = total_bytes.clone();
    spawn(async move {
        let mut batch = Vec::with_capacity(128 * 1024);
        let mut done = false;
        while !done {
            next_frame().await;
            let Some(api) = terminal.api::<GhosttyTerminalApi>() else {
                continue;
            };
            batch.clear();
            // Bound the amount of work before nsh can draw again. Preserve
            // back pressure when a command generates data faster than this.
            while batch.len() < 128 * 1024 {
                match shell.output.try_recv() {
                    Ok(bytes) => batch.extend(bytes),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        done = true;
                        break;
                    }
                }
            }
            if !batch.is_empty() {
                total.set(total.get() + batch.len());
                api.write(&batch);
            }
        }
    });

    request_animation_frame(move |_| {
        if let Some(api) = terminal.api::<GhosttyTerminalApi>() {
            api.focus();
        }
    });

    if let Some(dir) = CHECK.get() {
        check::start(terminal, command.clone(), dir.clone(), total_bytes);
    }

    view()
        .size_full()
        .p(px(8.0))
        .bg(nsh_base::theme().background)
        .child(
            ghostty_terminal()
                .size_full()
                .component_ref(&terminal)
                .native_renderer(NATIVE.get().is_some())
                .font_family(Some(SharedString::from("Menlo")))
                .on_data(move |bytes: &Vec<u8>| {
                    let _ = command.send(Input::Bytes(bytes.clone()));
                })
                .on_resize(move |event: &GhosttyTerminalEvent| {
                    if let GhosttyTerminalEvent::Resize(cols, rows) = *event {
                        tracing::info!(target: "terminal_check", cols, rows, "terminal size");
                        let _ = shell.input.send(Input::Size(cols, rows));
                    }
                }),
        )
        .into_element()
}

#[allow(clippy::field_reassign_with_default)]
fn main() -> Result<std::process::ExitCode> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,nsh::fps=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();

    let mut args = std::env::args_os().skip(1);
    while let Some(flag) = args.next() {
        if flag == "--check" && CHECK.get().is_none() {
            let dir = args
                .next()
                .context("--check needs a screenshot directory")?;
            std::fs::create_dir_all(&dir)?;
            let _ = CHECK.set(PathBuf::from(dir));
        } else if flag == "--native" && NATIVE.get().is_none() {
            let _ = NATIVE.set(());
        } else {
            anyhow::bail!("usage: terminal [--native] [--check SCREENSHOT_DIR]");
        }
    }

    if CHECK.get().is_some() {
        std::fs::create_dir_all(example_data())?;
        std::fs::write(
            example_data().join("check-starship.toml"),
            "format = '$character'\nadd_newline = false\n",
        )?;
    }
    let mut options = AppOptions::default();
    options.app_id = "dev.sandhill.terminal-check".into();
    options.title = if NATIVE.get().is_some() {
        "Sandhill Terminal (native view)"
    } else {
        "Sandhill Terminal (nsh rows)"
    }
    .into();
    options.size = (1650, 962);
    options.keep_size = true;
    options.appearance = Appearance::Dark;
    options.fps = CHECK.get().is_some();
    register_native_terminal(&options.components);
    options.cache = nsh_platform_macos::CacheOptions::off();
    options.data_dir = Some(example_data());
    let exit = run_app(AppSource::Rust(Root::of::<Demo>()), options);
    Ok(if CHECK_FAILED.load(Ordering::Relaxed) {
        std::process::ExitCode::FAILURE
    } else {
        exit
    })
}

fn example_data() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/example-data")
}
