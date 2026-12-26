//! The Guide's recovery after its kernel stops mid-step
//! (`src/quick/guided/stopped.rs`), shared by `guided_recovery_r.rs` and
//! `guided_recovery_python.rs`: a single-cell analysis of the local PBMC3k
//! matrix reads its samples, its kernel is killed while the Quality check
//! runs, the step says so plainly, and its Run starts a new kernel in the
//! project and finishes the step.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use nsh_testing::Headless;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedStatus, GuidedStepId, SessionInfo, SessionRun, SessionRuns,
    SessionStatus, client, skips,
};

/// The local PBMC3k 10x matrix, read only.
#[track_caller]
pub fn pbmc3k() -> Option<PathBuf> {
    let matrix = std::env::var_os("SANDHILL_PBMC3K_MATRIX")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| {
                PathBuf::from(home).join(
                    "Documents/projects/sandhill-sample-real/data/pbmc3k/filtered_gene_bc_matrices/hg19",
                )
            })
        })
        .filter(|path| path.is_dir());
    if matrix.is_none() {
        skips::test(skips::data("PBMC3k", "SANDHILL_PBMC3K_MATRIX"));
    }
    matrix
}

/// One call to the test's daemon, on a connection of its own.
pub fn call<T: serde::de::DeserializeOwned>(socket: &Path, request: Call) -> T {
    try_call(socket, request).unwrap()
}

/// The same for a request that the daemon may refuse.
pub fn try_call<T: serde::de::DeserializeOwned>(
    socket: &Path,
    request: Call,
) -> Result<T, client::ClientError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(120), async {
                let client = client::Client::connect_unix(socket).await?;
                client.call::<T>(request).await
            })
            .await
            .expect("the test daemon didn't answer within two minutes")
        })
}

/// The test daemon, seeing only the test's home and optional pinned Python. Its
/// kernels keep their caches there and write no bytecode.
pub fn serve(exe: &Path, home: &Path, state: &Path, python: Option<&Path>) -> Child {
    let log = std::fs::File::create(state.with_extension("log")).unwrap();
    let mut command = super::daemon_command(exe, state);
    command
        .env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .env("JUPYTER_DATA_DIR", home.join("jupyter"))
        .env("JUPYTER_PATH", home.join("jupyter"))
        .env("IPYTHONDIR", home.join("ipython"))
        .env("MPLCONFIGDIR", home.join("matplotlib"))
        .env("NUMBA_CACHE_DIR", home.join("numba"))
        .envs(crate::common::daemon_env(home.parent().unwrap(), false));
    // The R library the test run names (one made for the tests, read
    // only), so the kernels see what the probes saw; none, R's own.
    for key in ["R_LIBS_USER", "R_LIBS_SITE"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    if let Some(python) = python {
        command.envs([crate::common::pin_env(python)]);
    }
    super::start_daemon(
        command.stdin(Stdio::null()).stderr(log),
        &state.join("sandhilld.sock"),
    )
}

/// The app on the headless driver with the test's home and daemon, and
/// `project` opened.
pub fn open(exe: &Path, home: &Path, state: &Path, project: &str) -> Headless {
    set_env(exe, home, state);
    super::settings_already_asked(home, Path::new(project));
    sandhill::init().unwrap();
    let config = super::app_config(1650.0, 962.0);
    let mut app = Headless::start(config).unwrap();
    app.wait_for_within("id:welcome-sidebar", Duration::from_secs(120))
        .unwrap();
    app.on_open_dialog(vec![PathBuf::from(project)]).unwrap();
    app.press_key("mod+o").unwrap();
    app
}

/// The app this process starts next finds the test's home and daemon.
pub fn set_env(exe: &Path, home: &Path, state: &Path) {
    // SAFETY: this test is the only one in its process that reads them.
    unsafe {
        std::env::set_var("HOME", home);
        std::env::set_var("SANDHILL_DAEMON", exe);
        for (name, value) in crate::common::daemon_env(home.parent().unwrap(), false) {
            std::env::set_var(name, value);
        }
        std::env::set_var("SANDHILL_SOCKET", state.join("sandhilld.sock"));
        std::env::set_var("SANDHILL_STATE_DIR", state);
        std::env::remove_var("SANDHILL_DAEMON_BUILDS");
        std::env::set_var("SANDHILL_GLASS", "1");
        std::env::set_var("SANDHILL_APPEARANCE", "light");
        for name in [
            "CONDA_PREFIX",
            "CONDA_EXE",
            "CONDA_DEFAULT_ENV",
            "CONDA_SHLVL",
            "MAMBA_EXE",
            "MAMBA_ROOT_PREFIX",
        ] {
            std::env::remove_var(name);
        }
    }
}

/// The project's running session, when `accept` matches it.
fn session(
    socket: &Path,
    project: &str,
    accept: impl Fn(&SessionInfo) -> bool,
) -> Option<SessionInfo> {
    call::<Vec<SessionInfo>>(socket, Call::ListSessions)
        .into_iter()
        .find(|s| {
            s.status == SessionStatus::Running && s.project.as_deref() == Some(project) && accept(s)
        })
}

/// The latest visible kernel run, excluding quiet setup and variable reads.
pub fn latest_run(socket: &Path, session: &SessionInfo) -> Option<SessionRun> {
    call::<SessionRuns>(
        socket,
        Call::SessionRuns {
            session: session.id.clone(),
            limit: Some(1),
        },
    )
    .runs
    .pop()
}

/// Polls every 50 ms, for up to two minutes, for a matching session.
pub fn wait_session(
    app: &mut Headless,
    socket: &Path,
    project: &str,
    what: &str,
    accept: impl Fn(&SessionInfo) -> bool,
) -> SessionInfo {
    let start = Instant::now();
    loop {
        if let Some(found) = session(socket, project, &accept) {
            return found;
        }
        assert!(
            start.elapsed() < Duration::from_secs(120),
            "no session {what} within two minutes\n{:?}",
            app.screen().texts()
        );
        app.next_change(Duration::from_millis(50)).unwrap();
    }
}

/// Reads the samples, starts the Quality check, kills the kernel while
/// the step's code runs, checks the words, and runs the step again.
pub fn stop_and_run_again(app: &mut Headless, socket: &Path, project: &str, language: &str) {
    let texts = |app: &Headless| format!("{:?}", app.screen().texts());
    for words in [
        "text:Every sample has raw counts.",
        "text:Ready to continue",
    ] {
        app.wait_for_within(words, Duration::from_secs(300))
            .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
    }
    // R also puts the sample table in the session after reading the matrices.
    // An idle session between those two runs still has work on the way.
    wait_session(app, socket, project, "idle after reading", |s| {
        s.pending_runs == 0
            && (language != "R"
                || latest_run(socket, s).is_some_and(|run| {
                    run.finished_ms.is_some() && run.code.starts_with("samples <-")
                }))
    });
    app.press("id:guided-continue").unwrap();
    app.wait_for_within("id:guided-run", Duration::from_secs(30))
        .unwrap();
    app.press("id:guided-run").unwrap();

    // Wait for the Quality check itself, after its quiet setup.
    let running = wait_session(app, socket, project, "running the step", |s| {
        s.pending_runs > 0
            && latest_run(socket, s)
                .is_some_and(|run| run.finished_ms.is_none() && run.code.contains("sc_quality"))
    });
    let pid = running.pid.expect("the kernel's process").to_string();
    let killed = Command::new("kill").args(["-9", &pid]).status().unwrap();
    assert!(killed.success(), "kill -9 {pid}");

    let footer = format!("text:{language} stopped, so this step didn't finish.");
    let page = format!(
        "text:{language} stopped before this step finished. Nothing already saved was \
         changed. Run the step again to start {language} and finish it."
    );
    for words in [&footer, &page] {
        app.wait_for_within(words, Duration::from_secs(60))
            .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
    }
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|text| text.contains("daemon error")),
        "{}",
        texts(app)
    );

    // Run again: a new kernel in the same project finishes the step, and
    // Your samples keeps what it read.
    app.press("id:guided-run").unwrap();
    app.wait_for_within("text:Ready to continue", Duration::from_secs(300))
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
    // Read through a separate connection as soon as the Guide says it is ready.
    let analysis: GuidedAnalysis = call(
        socket,
        Call::GuidedRead {
            project: project.into(),
        },
    );
    for id in [GuidedStepId::Samples, GuidedStepId::Quality] {
        let step = analysis.steps.iter().find(|s| s.id == id).unwrap();
        assert_eq!(step.status, GuidedStatus::Done, "{id:?}");
    }
    let again = wait_session(app, socket, project, "after Run", |_| true);
    assert_ne!(again.id, running.id);
}

/// Signals the test's own R: `-STOP` holds it still, `-CONT` lets it go on,
/// `-KILL` ends it, and it is gone afterwards.
pub fn signal_r(root: &Path, signal: &str) {
    signal_those(root, "IRkernel::main()", signal);
}

/// The same for each of the test's own programs with `words` in its command.
pub fn signal_those(root: &Path, words: &str, signal: &str) {
    let root = root.canonicalize().unwrap().to_string_lossy().into_owned();
    // One that has ended, but that nobody has asked after yet, has no words.
    let those = || -> Vec<String> {
        let listed = Command::new("/bin/ps")
            .args(["-ww", "-axo", "pid=,command="])
            .output()
            .unwrap();
        String::from_utf8_lossy(&listed.stdout)
            .lines()
            .filter(|line| line.contains(&root) && line.contains(words))
            .filter_map(|line| line.split_whitespace().next().map(str::to_string))
            .collect()
    };
    let found = those();
    assert!(!found.is_empty(), "nothing of the test's runs {words}");
    let sent = Command::new("/bin/kill")
        .arg(signal)
        .args(&found)
        .status()
        .unwrap();
    assert!(sent.success());
    let start = std::time::Instant::now();
    while signal == "-KILL" && !those().is_empty() {
        let waited = start.elapsed().as_secs();
        assert!(waited < 30, "{words} is still there after {signal}");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
