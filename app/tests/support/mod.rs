//! What the screen tests share beyond `crates/daemon/tests/common`.

pub mod airway;
pub mod bench_errors;
pub mod data_grid;
pub mod document;
pub mod guide_bench;
pub mod guide_held;
pub mod guide_peaks;
pub mod guide_world;
pub mod left;
pub mod menu_bar;
pub mod outside;
pub mod quarto_agent;
pub mod recovery;
pub mod surfaces;
pub mod web;

use std::ffi::OsStr;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use sandhill_proto::skips;

/// Finds the test daemon. Cargo normally supplies its path through `app/.cargo/config.toml`.
/// If it wasn't built, says that the test was skipped. None as well once the
/// test has run in a process of its own (`common::ran_apart`), so it comes
/// before anything that the test puts in the environment. A test with two
/// daemons starts both before the app opens, which leaves the environment
/// pointing at one of them.
#[track_caller]
pub fn sandhilld() -> Option<PathBuf> {
    if crate::common::ran_apart() {
        return None;
    }
    let path = std::env::var_os("SANDHILL_DAEMON")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/debug/sandhilld")
        });
    if !path.exists() {
        skips::test(skips::daemon());
        return None;
    }
    Some(path)
}

/// Points the app at the isolated daemon and gives its attach helper the
/// same kernel scope. Call from a test that owns its process environment.
pub unsafe fn set_daemon(
    dir: &crate::common::TempDir,
    executable: &Path,
    state: &Path,
    default_kernel: bool,
) {
    unsafe {
        std::env::set_var("SANDHILL_DAEMON", dir.app_daemon(executable).unwrap());
        for (name, value) in crate::common::daemon_env(dir.path(), default_kernel) {
            std::env::set_var(name, value);
        }
        std::env::set_var("SANDHILL_SOCKET", state.join("sandhilld.sock"));
        std::env::set_var("SANDHILL_STATE_DIR", state);
    }
}

/// The command for a daemon serving a test's state directory.
/// The caller chooses the child's environment and output.
pub fn daemon_command(executable: &Path, state: &Path) -> Command {
    let mut command = Command::new(executable);
    command.arg("--state-dir").arg(state).arg("serve");
    command
}

/// Starts the daemon and waits until the app can attach to it.
pub fn start_daemon(command: &mut Command, socket: &Path) -> Child {
    let mut child = command.spawn().unwrap();
    wait_for_daemon(socket, &mut child);
    child
}

/// The main window on the headless Mac, at the size the test exercises.
pub fn app_config(width: f32, height: f32) -> nsh_engine::EngineConfig {
    use nsh_core::{
        element::Root,
        geometry::{px, size},
        platform::Os,
    };

    let mut config = nsh_engine::EngineConfig::new(Root::of::<sandhill::App>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(width), px(height));
    config
}

/// Ark, when R is installed too. If not, says that the test was skipped.
#[track_caller]
pub fn ark() -> Option<PathBuf> {
    let found = find_ark();
    if found.is_none() {
        skips::test(skips::kernel("ark"));
    }
    found
}

pub fn find_ark() -> Option<PathBuf> {
    let r = Command::new("R")
        .arg("--version")
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    let found = Command::new("which").arg("ark").output().ok()?;
    (r && found.status.success())
        .then(|| PathBuf::from(String::from_utf8_lossy(&found.stdout).trim()))
}

/// R itself, when it has these packages (only looked for, not loaded). If
/// not, says that the test was skipped.
#[track_caller]
pub fn r_with(packages: &[&str], home: &Path) -> Option<PathBuf> {
    let check = "p <- commandArgs(TRUE); has <- function(x) nzchar(system.file(package = x)); \
                 cat(file.path(R.home('bin'), 'R'), p[!vapply(p, has, TRUE)], sep = '\\n')";
    let args = [&["--vanilla", "-e", check], packages].concat();
    let said = interpreter_probe("Rscript", &args, home)
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok());
    let Some((r, lacks)) = said.as_ref().map(|s| s.split_once('\n').unwrap_or((s, ""))) else {
        skips::test(skips::r());
        return None;
    };
    if !lacks.trim().is_empty() {
        let lacks: Vec<&str> = lacks.lines().collect();
        skips::test(skips::r_packages(lacks.join(", ")));
        return None;
    }
    Some(PathBuf::from(r))
}

/// Registers a test kernel under its own name.
pub fn write_kernelspec(jupyter: &Path, name: &str, spec: serde_json::Value) {
    let dir = jupyter.join("kernels").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("kernel.json"), spec.to_string()).unwrap();
}

/// Runs an interpreter probe with the same home as the test daemon.
pub fn interpreter_probe(program: impl AsRef<OsStr>, args: &[&str], home: &Path) -> Option<Output> {
    let mut command = tokio::process::Command::new(program);
    command
        .args(args)
        .env("HOME", home)
        .current_dir(home)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        // R loads the packages it is asked for: seconds, more on a busy Mac.
        match tokio::time::timeout(Duration::from_secs(120), command.output()).await {
            Ok(output) => output.ok(),
            Err(_) => panic!("interpreter probe timed out: {command:?}"),
        }
    })
}

/// Gives the daemon a `python3` kernel backed by the exact Python we probe,
/// or says that the test was skipped.
#[track_caller]
pub fn python_kernel(home: &Path) -> Option<PathBuf> {
    crate::common::python()?;
    let kernel = find_python_kernel(home);
    if kernel.is_none() {
        skips::test(skips::python_packages("ipykernel"));
    }
    kernel
}

/// The same for a test that goes on without it. The daemon gets
/// `home/jupyter` as JUPYTER_PATH, ahead of other registrations.
pub fn find_python_kernel(home: &Path) -> Option<PathBuf> {
    let python = sandhill_daemon::test_runtime::find_python()?;
    let output = interpreter_probe(&python, &["-IB", "-c", "import ipykernel"], home);
    if !output.is_some_and(|output| output.status.success()) {
        return None;
    }
    let kernel = home.join("jupyter/kernels/python3");
    std::fs::create_dir_all(&kernel).unwrap();
    std::fs::write(
        kernel.join("kernel.json"),
        serde_json::json!({
            "argv": [python, "-m", "ipykernel_launcher", "-f", "{connection_file}"],
            "display_name": "Test Python",
            "language": "python"
        })
        .to_string(),
    )
    .unwrap();
    Some(python)
}

pub fn python_has_pandas(python: &Path, home: &Path) -> bool {
    interpreter_probe(python, &["-IB", "-c", "import pandas"], home)
        .is_some_and(|output| output.status.success())
}

pub fn fake_codex(executable: &Path, python: &Path) {
    crate::common::write_python_script(
        executable,
        python,
        include_str!("../fixtures/fake-codex.py"),
    );
}

/// Waits until the test's own daemon (`serve`) accepts connections on
/// `socket`, for up to a minute, and fails if it ends first.
///
/// The app connects through `sandhilld attach --start`, which starts a
/// daemon of its own when the socket doesn't answer. A wait that gave up
/// early (5 s for the socket file to appear, as these tests had) let a
/// slow first start of a freshly built daemon race the app's: two daemons
/// on one state folder, the app's with the test's process HOME, and left
/// running after the test (2026-11-25).
fn wait_for_daemon(socket: &Path, serve: &mut Child) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(60) {
        if UnixStream::connect(socket).is_ok() {
            return;
        }
        if let Ok(Some(status)) = serve.try_wait() {
            panic!("the test daemon ended before it listened: {status}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!(
        "the test daemon didn't listen on {} within a minute",
        socket.display()
    );
}

/// Presses `selector` with a click of its own, however soon after the last.
/// The test tool counts clicks as the Mac does, by time and place, and Send,
/// Run and Stop leave out the second of a double click that began before they
/// took each other's place. So each press is at the button's top edge, away
/// from its middle, where `press` goes, and from the last one here.
#[track_caller]
pub fn click(app: &mut nsh_testing::Headless, selector: &str) {
    use nsh_core::geometry::{point, px};
    static ELSEWHERE: AtomicBool = AtomicBool::new(false);
    let across = if ELSEWHERE.fetch_xor(true, Relaxed) {
        6.0
    } else {
        18.0
    };
    app.press_at(selector, point(px(across), px(2.0))).unwrap();
}

/// The second click of a double click, on `selector`, which has come where
/// the first one was. The test tool can't make one: it counts anew on every
/// button, the Mac by the place alone.
#[track_caller]
pub fn second_click(app: &mut nsh_testing::Headless, selector: &str) {
    let button = app.screen().id(selector).unwrap();
    app.engine().control().dispatch_event(
        button,
        nsh_core::EventKind::Press,
        nsh_core::EventPayload::Press(nsh_core::PressEvent {
            clicks: 2,
            ..Default::default()
        }),
    );
    app.settle();
}

/// Opens a project from Welcome, where Sandhill starts, using the folder
/// picker and File → Open Folder… (⌘O).
pub fn open_project(app: &mut nsh_testing::Headless, project: &Path, wait: Duration) {
    app.wait_for_within("id:welcome-sidebar", wait).unwrap();
    app.on_open_dialog(vec![project.to_path_buf()]).unwrap();
    app.press_key("mod+o").unwrap();
}

/// Waits until the main window has closed and Welcome shows: what the last
/// project closing does (stage 3 of `docs/design/done/welcome-back-plan.md`).
pub fn welcome_back(app: &mut nsh_testing::Headless, wait: Duration) {
    let start = Instant::now();
    loop {
        let main = app.window_state("main").unwrap();
        let welcome = app.window_state("welcome").unwrap();
        if main.is_none() && welcome.as_ref().is_some_and(|w| w.visible) {
            return;
        }
        assert!(
            start.elapsed() < wait,
            "Welcome never came back: main {main:?}, welcome {welcome:?}"
        );
        app.wait(Duration::from_millis(100)).unwrap();
    }
}

/// Waits until `done` holds for something outside the window (a file a
/// stand-in writes, a process), `wait` at most, looking between short
/// waits. `wait_until` looks again only when the window draws: with the
/// window idle it waits to its end and fails, though `done` came true
/// meanwhile.
pub fn wait_outside(
    app: &mut nsh_testing::Headless,
    what: &str,
    wait: Duration,
    mut done: impl FnMut() -> bool,
) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < wait, "{what} never happened in {wait:?}");
        app.wait(Duration::from_millis(100)).unwrap();
    }
}

/// Waits until `selector`, which just came at the end of the conversation,
/// stands clear above the message box: the conversation scrolls to it a frame
/// after it is drawn, and on glass the message box lies over that end until
/// then.
pub fn above_message_box(app: &mut nsh_testing::Headless, selector: &str, wait: Duration) {
    app.wait_until(&format!("{selector} above the message box"), wait, |s| {
        let bounds = |selector: &str| Some(s.layout(selector).ok()??.bounds);
        bounds(selector)
            .zip(bounds("id:agent-box-tray"))
            .is_some_and(|(it, tray)| it.origin.y.0 + it.size.height.0 <= tray.origin.y.0)
    })
    .unwrap();
}

/// [`wait_outside`] for something the window comes to show of what changed
/// outside it.
pub fn wait_outside_on(
    app: &mut nsh_testing::Headless,
    what: &str,
    wait: Duration,
    done: impl Fn(&nsh_testing::Screen) -> bool,
) {
    let start = Instant::now();
    while !done(app.screen()) {
        assert!(start.elapsed() < wait, "{what} never showed in {wait:?}");
        app.wait(Duration::from_millis(100)).unwrap();
    }
}

/// Opens a CSV or TSV as text from the question that asks how to open it
/// (`id:csv-question`, "Open Text" picked): presses Open once it can be
/// pressed, then waits for the question to go. The question first asks
/// the daemon for the file's size and the live sessions; until both come,
/// Open shows at half opacity and does nothing. A press as soon as the
/// question showed was lost when the daemon answered late on a busy
/// machine, and the question stayed (`linked_quit` on GitHub's Mac,
/// 2026-12-21).
pub fn open_csv_as_text(app: &mut nsh_testing::Headless, wait: Duration) {
    app.wait_for_within("id:csv-question", wait).unwrap();
    let usable = app.wait_until("the CSV question's Open can be pressed", wait, |s| {
        s.view_style("id:csv-open")
            .ok()
            .flatten()
            .is_some_and(|style| style.opacity >= 1.0)
    });
    if let Err(err) = usable {
        panic!("{err}: {:?}", app.screen().texts());
    }
    app.press("id:csv-open").unwrap();
    app.wait_for_gone("id:csv-question", wait).unwrap();
}

pub fn trust_project(app: &mut nsh_testing::Headless, wait: Duration) {
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    app.wait_for_gone("id:trust-folder", wait).unwrap();
}

/// Records in the test's `home` that "Which R and Python should … use?"
/// was already offered for `project`, so it doesn't come up mid-test.
///
/// The app offers that card once per project, after the daemon has listed
/// the kernels. How long that takes varies (a daemon on this Mac's real
/// home asks each environment's R or Python its version), so the card
/// came up at different moments: over the Files pane as a test pressed a
/// notebook (editor.rs:108), or over what files.rs and agents.rs pressed
/// next. Tests about the card itself (guided.rs) don't call this.
pub fn settings_already_asked(home: &Path, project: &Path) {
    let app = home
        .canonicalize()
        .unwrap_or_else(|_| home.to_path_buf())
        .join(sandhill_proto::APP_PATH);
    std::fs::create_dir_all(&app).unwrap();
    let file = app.join("gpui.json");
    let mut settings: serde_json::Value = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    // As given and as the daemon reports it (/var is /private/var).
    let mut asked = vec![project.display().to_string()];
    if let Ok(real) = project.canonicalize() {
        asked.push(real.display().to_string());
    }
    settings["settingsAsked"] = serde_json::json!(asked);
    std::fs::write(&file, settings.to_string()).unwrap();
}

pub fn large_code_setting(home: &Path) {
    let app = home.join(sandhill_proto::APP_PATH);
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(
        app.join("gpui.json"),
        // `version: 2`: sizes chosen after the default became 14, kept.
        r#"{"fonts":{"interfaceSize":15,"codeSize":24,"code":"Menlo","version":2}}"#,
    )
    .unwrap();
}

pub fn code_span(screen: &nsh_testing::Screen, selector: &str, size: f32) {
    let style = screen.span_style(selector).unwrap();
    assert_eq!(style.font_size, nsh_core::geometry::px(size), "{selector}");
    assert_eq!(
        style.font_family,
        Some(nsh_core::FontFamily::new("Menlo")),
        "{selector}"
    );
}

/// A text query that matches `s` exactly, slashes and dots included.
pub fn literal(s: &str) -> String {
    let mut out = String::from("/^");
    for c in s.chars() {
        if "\\.^$|?*+()[]{}/".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out.push_str("$/");
    out
}

/// Reads the analysis record after Create finishes writing it.
pub fn analysis_record(project: &Path) -> serde_json::Value {
    let record = project.join(".sandhill/analysis.json");
    for _ in 0..400 {
        if record.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    serde_json::from_str(&std::fs::read_to_string(record).unwrap()).unwrap()
}
