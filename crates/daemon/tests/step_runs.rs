//! A Guide's step that the daemon carries, with real R and Python kernels
//! and a daemon that is killed (Juanjose, 2026-12-23, Q1801 A,
//! `docs/design/done/guide-background-plan.md`, phase 2). The step itself is a
//! stand-in put into the Guide's code in the session: it waits while a file
//! is there, and writes a small table. What a run leaves in the project,
//! wherever it is cut off, is a property test in `src/quick/step_run.rs`;
//! `app/tests/step_runs.rs` runs real steps through the window. Missing
//! kernels skip with a message. `step_runs/tables.rs` has the steps of
//! several requests, which are real here too (phase 3).

mod agents_own;
mod alone;
mod asked;
mod figures;
mod followed;
mod places;
mod tables;

use crate::common;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use common::steps;
use sandhill_daemon::kernel;
use sandhill_daemon::quick::{folder, guided, step_result};
use sandhill_proto::client::{Client, ClientError};
use sandhill_proto::{
    AppRequest, Call, GUIDE_APPROVED, GuideApproved, GuideAsked, GuideAuthor, GuidedAnalysis,
    GuidedKind, GuidedLanguage, GuidedStatus, GuidedStep, GuidedStepId, KernelspecInfo,
    QuickRequest, STEP_RUN, SessionInfo, SessionStatus, StepRun, StepRunHow, StepRunStart,
    StepRunStarted,
};
use serde_json::{Value, json};
use tokio::process::Child;
use tokio::sync::mpsc::UnboundedReceiver;

const DAEMON: &str = env!("CARGO_BIN_EXE_sandhilld");
const SOON: Duration = Duration::from_secs(120);
const STEP: GuidedStepId = GuidedStepId::Markers;
/// The step before it, which an agent's card has first.
const FIRST: GuidedStepId = GuidedStepId::Clusters;
const TABLE: &str = "results/sc_markers.csv";
/// What an agent hears that tries to begin a step itself.
const AGENTS_OWN: &str = "An agent can’t press Run or start a Guide step itself";

struct World {
    language: GuidedLanguage,
    kernel: String,
    project: String,
    root: PathBuf,
    child: Child,
    _dir: common::TempDir,
}

/// A window that has the project open.
struct Window {
    client: Client,
    told: UnboundedReceiver<AppRequest>,
    session: String,
}

/// Which of the kernels that run R a test takes.
#[derive(Clone, Copy, PartialEq)]
enum Rs {
    /// IRkernel and Ark: for what R itself does at a Stop, an error or its
    /// end, which each kernel does in its own way.
    Each,
    /// One of them: for what the daemon does, whichever R it is.
    One,
}

/// Leaves one R among the kernels: this one, or the first if it isn't there.
fn one_r(kernels: &mut Vec<KernelspecInfo>, engine: &str) {
    let r = |k: &&KernelspecInfo| k.language.eq_ignore_ascii_case("r");
    let one = kernels
        .iter()
        .filter(r)
        .min_by_key(|k| k.engine.as_deref() != Some(engine))
        .map(|k| k.name.clone());
    kernels.retain(|k| !r(&k) || Some(&k.name) == one.as_ref());
}

/// One world for each of the test's kernels: IRkernel and Ark both run R.
async fn worlds() -> Vec<World> {
    worlds_with(Rs::Each).await
}

async fn worlds_with(rs: Rs) -> Vec<World> {
    let mut worlds = Vec::new();
    let mut kernels = common::list_kernels().await;
    if rs == Rs::One {
        one_r(&mut kernels, "Ark");
    }
    for language in [GuidedLanguage::R, GuidedLanguage::Python] {
        let speaks = |k: &&KernelspecInfo| k.language.eq_ignore_ascii_case(language.label());
        for kernel in kernels.iter().filter(speaks) {
            worlds.push(World::new(language, &kernel.name).await);
        }
    }
    let found: Vec<&str> = worlds.iter().map(|w| w.language.label()).collect();
    common::went_without(&["R", "Python"], &found);
    worlds
}

impl World {
    async fn new(language: GuidedLanguage, kernel: &str) -> Self {
        Self::with(language, kernel, |root| analysis(root, language)).await
    }

    async fn with(
        language: GuidedLanguage,
        kernel: &str,
        analysis: impl FnOnce(&Path) -> String,
    ) -> Self {
        eprintln!("testing {kernel}");
        let dir = common::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let spec = common::find_kernel(kernel, None).await.unwrap().kernelspec;
        let kernels = root.join("home/jupyter/kernels").join(kernel);
        std::fs::create_dir_all(&kernels).unwrap();
        std::fs::create_dir_all(root.join("state")).unwrap();
        let spec = serde_json::to_vec(&spec).unwrap();
        std::fs::write(kernels.join("kernel.json"), spec).unwrap();
        let project = analysis(&root);
        let world = Self {
            language,
            kernel: kernel.to_owned(),
            project,
            child: daemon(&root),
            root,
            _dir: dir,
        };
        let path = world.project.clone();
        let client = world.client().await;
        client
            .call::<Value>(Call::TrustFolder { path })
            .await
            .unwrap();
        world
    }

    async fn client(&self) -> Client {
        let socket = self.root.join("state/sandhilld.sock");
        common::subprocess::connect_when_ready(&socket, Duration::from_millis(20))
            .await
            .expect("test daemon didn't start")
    }

    /// Ends the daemon without a word, wherever it is.
    async fn kill(&mut self) {
        self.child.start_kill().unwrap();
        self.child.wait().await.unwrap();
    }

    fn restart(&mut self) {
        self.child = daemon(&self.root);
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    /// From here on the daemon waits before each change as it puts files in
    /// their places.
    fn hold_in_place(&self) {
        std::fs::create_dir(self.path(HELD).parent().unwrap()).unwrap();
    }

    /// Lets it make one change at a time until `there`, and no further,
    /// however busy the Mac is.
    async fn held_in_place(&self, what: &str, there: impl Fn() -> bool) {
        let held = self.path(HELD);
        until(what, || {
            let waits = held.exists();
            if waits && !there() {
                std::fs::remove_file(&held).unwrap();
                return false;
            }
            waits
        })
        .await;
    }

    /// Nothing is held any more.
    fn let_in_place(&self) {
        std::fs::remove_dir_all(self.path(HELD).parent().unwrap()).unwrap();
    }

    fn hold(&self) {
        std::fs::write(self.path("hold"), "").unwrap();
    }

    fn release(&self) {
        std::fs::remove_file(self.path("hold")).unwrap();
    }

    /// How many requests reached R or Python.
    fn asked(&self) -> usize {
        let calls = std::fs::read_to_string(self.path("calls"));
        calls.unwrap_or_default().lines().count()
    }

    async fn window(&self) -> Window {
        let mut client = self.client().await;
        let told = client.take_requests().unwrap();
        let session: SessionInfo = client
            .call(Call::GuideSession {
                project: self.project.clone(),
                kernel: self.kernel.clone(),
            })
            .await
            .unwrap();
        Window {
            client,
            told,
            session: session.id,
        }
    }

    /// The first window, with the stand-in for the step in its session.
    async fn first(&self) -> Window {
        // There is no real matrix to read.
        let read = QuickRequest::ScRead {
            samples: vec![sandhill_proto::ScSample {
                name: "ctrl".into(),
                path: "data/ctrl/filtered_feature_bc_matrix".into(),
                condition: None,
            }],
        };
        self.window_with(read, &self.stand_in()).await
    }

    /// A window whose session has the Guide's code, which `request` puts
    /// there, and then `code`.
    async fn window_with(&self, request: QuickRequest, code: &str) -> Window {
        let mut window = self.window().await;
        // A session that is starting refuses it as busy.
        loop {
            self.idle(&window).await;
            let defines = Call::QuickRun {
                session: window.session.clone(),
                project: self.project.clone(),
                request: request.clone(),
                guided_step: None,
            };
            let ended = window.client.call::<Value>(defines).await;
            if !ended.is_err_and(|why| why.to_string().contains("busy running code")) {
                break;
            }
        }
        // It ends in an error, after this daemon's short limit on a busy
        // Mac, and IRkernel drops what waits behind an error.
        self.idle(&window).await;
        let session = window.session.clone();
        let ran =
            common::daemon::run(&mut window.client, &session, code, None, Some("Sandhill")).await;
        assert_eq!(ran, "ok");
        window
    }

    /// Waits until nothing runs in the window's session.
    async fn idle(&self, window: &Window) {
        let started = Instant::now();
        loop {
            let all: Vec<SessionInfo> = window.client.call(Call::ListSessions).await.unwrap();
            let session = all.iter().find(|session| session.id == window.session);
            if session.unwrap().pending_runs == 0 {
                return;
            }
            assert!(started.elapsed() < Duration::from_secs(60));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn stand_in(&self) -> String {
        let quoted = |name: &str| json!(self.path(name)).to_string();
        let (calls, hold, fail) = (quoted("calls"), quoted("hold"), quoted("fail"));
        let (stubborn, dies) = (quoted("stubborn"), quoted("dies"));
        match self.language {
            GuidedLanguage::R => format!(
                r#"local({{
  e <- environment(get("sandhill_quick", environment(.sandhill_quick)))
  e$run_request <- function(request, ...) {{
    cat(request$action, "\n", file = {calls}, append = TRUE)
    while (file.exists({hold})) {{
      suspendInterrupts(while (file.exists({stubborn})) Sys.sleep(0.05))
      Sys.sleep(0.05)
    }}
    if (file.exists({fail})) stop("no genes")
    dies <- file.exists({dies})
    # Where the step's files are until all of them are there: Clusters has
    # one, its cells.
    folder <- if (is.null(request$directory)) dirname(request$output) else request$directory
    writeLines(c("cluster,gene", if (dies) "1,MS4A1" else "1,CD3E"),
               file.path(folder, "sc_markers.csv"))
    if (dies) tools::pskill(Sys.getpid(), 9L)
    list(facts = list(checks = I(list(list(outcome = "pass", text = "One cluster.")))),
         table = list(name = "sc_markers", rows = 1, columns = I(list())),
         sentence = "One cluster has marker genes.")
  }}
}})"#
            ),
            GuidedLanguage::Python => format!(
                r#"def _stand_in(request, context, figures, source=None):
    import os, time
    with open({calls}, "a") as calls:
        calls.write(request["action"] + "\n")
    while os.path.exists({hold}):
        try:
            time.sleep(0.05)
        except KeyboardInterrupt:
            if not os.path.exists({stubborn}):
                raise
    if os.path.exists({fail}):
        raise ValueError("no genes")
    with open(os.path.join(os.path.dirname(figures["directory"]), "sc_markers.csv"), "w") as table:
        table.write("cluster,gene\n" + ("1,MS4A1\n" if os.path.exists({dies}) else "1,CD3E\n"))
    if os.path.exists({dies}):
        os.kill(os.getpid(), 9)
    return {{"facts": {{"checks": [{{"outcome": "pass", "text": "One cluster."}}], "outputs": ["{TABLE}"]}},
            "table": {{"name": "sc_markers", "rows": 1, "columns": []}},
            "sentence": "One cluster has marker genes."}}
_sandhill_quick_py.__globals__["run_guide"] = _stand_in
"#
            ),
        }
    }

    fn start(&self, window: &Window) -> StepRunStart {
        let request = match self.language {
            GuidedLanguage::R => QuickRequest::ScMarkers {
                input: "results/sc_clustered.rds".into(),
                table: "sc_markers".into(),
            },
            GuidedLanguage::Python => QuickRequest::ScMarkersPython {
                input: sandhill_proto::SC_PYTHON_CLUSTERED.into(),
            },
        };
        StepRunStart {
            session: window.session.clone(),
            step: Some(STEP),
            words: "Finding marker genes…".into(),
            requests: vec![request],
            author: None,
            ..Default::default()
        }
    }

    async fn try_run(&self, window: &Window) -> Result<StepRunStarted, ClientError> {
        let run = Box::new(self.start(window));
        let project = self.project.clone();
        window
            .client
            .call(Call::StartStepRun { project, run })
            .await
    }

    async fn run(&self, window: &Window) -> StepRun {
        let run = self.try_run(window).await.unwrap().run.unwrap();
        assert!(run.end.is_none() && !run.stopping);
        run
    }

    /// The same once R or Python is at it.
    async fn run_until_asked(&self, window: &Window) -> StepRun {
        let before = self.asked();
        let run = self.run(window).await;
        let started = Instant::now();
        while self.asked() == before {
            let now = self.current(&window.client).await.unwrap();
            assert!(now.end.is_none() && started.elapsed() < SOON, "{now:?}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        run
    }

    async fn current(&self, client: &Client) -> Option<StepRun> {
        let project = self.project.clone();
        client.call(Call::CurrentStepRun { project }).await.unwrap()
    }

    /// Opens the project again once its run has ended.
    async fn opened_after(&self) -> StepRun {
        let client = self.client().await;
        let started = Instant::now();
        loop {
            let run = self.current(&client).await.expect("the run is there");
            if run.end.is_some() {
                return run;
            }
            assert!(started.elapsed() < SOON, "still going: {run:?}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    async fn stop(&self, client: &Client, run: &StepRun) {
        let (project, run) = (self.project.clone(), run.id.clone());
        let stop = Call::StopStepRun { project, run };
        client.call::<Value>(stop).await.unwrap();
    }

    async fn close(&self, window: Window) -> Vec<String> {
        let project = self.project.clone();
        let close = Call::CloseProject { project };
        window.client.call(close).await.unwrap()
    }

    async fn pid(&self) -> u32 {
        let client = self.client().await;
        let all: Vec<SessionInfo> = client.call(Call::ListSessions).await.unwrap();
        let own = all.iter().find(|s| s.status == SessionStatus::Running);
        own.and_then(|s| s.pid).unwrap()
    }

    /// Where a run's files are until all of them are there.
    fn staged(&self) -> PathBuf {
        Path::new(&self.project).join(".sandhill/staged")
    }

    fn record(&self) -> GuidedStep {
        self.record_of(STEP)
    }

    fn record_of(&self, step: GuidedStepId) -> GuidedStep {
        let analysis = guided::read(Path::new(&self.project)).unwrap();
        step_result::step(&analysis, step).unwrap().clone()
    }

    /// The project has the step's runs, in this order (`true`: a stopped
    /// one), each once.
    fn has(&self, stopped: &[bool]) {
        let step = self.record();
        let lines: Vec<bool> = step
            .history
            .iter()
            .map(|l| l.stopped_ms.is_some())
            .collect();
        assert_eq!(lines, stopped);
        let done = stopped.iter().filter(|stopped| !**stopped).count();
        let script = std::fs::read_to_string(Path::new(&self.project).join("steps.R"));
        let calls = script.unwrap_or_default().matches("\"sc_markers\"").count();
        // Python's steps are run again from the record.
        let expected = if self.language == GuidedLanguage::R {
            done
        } else {
            0
        };
        assert_eq!(calls > 0, expected > 0);
        assert_eq!(calls % expected.max(1), 0);
        let card = folder::card(Path::new(&self.project)).unwrap();
        assert_eq!(card.tables.len(), done.min(1));
        // A stopped run leaves what was there (Q1807): at first an older
        // result that is out of date.
        let status = if done > 0 {
            GuidedStatus::Done
        } else {
            GuidedStatus::OutOfDate
        };
        if !stopped.is_empty() {
            assert_eq!(step.status, status);
        }
        if let Some(false) = stopped.last() {
            assert_eq!(
                step.sentence.as_deref(),
                Some("One cluster has marker genes.")
            );
            assert_eq!(step.outputs, [TABLE]);
        }
    }
}

#[cfg(target_os = "macos")]
impl World {
    /// Whether the daemon keeps the Mac from going to sleep.
    fn stays_awake(&self) -> bool {
        let daemon = self.child.id().unwrap().to_string();
        let found = std::process::Command::new("/usr/bin/pgrep")
            .args(["-P", &daemon, "caffeinate"])
            .stdout(Stdio::null())
            .status();
        found.unwrap().success()
    }
}

impl Window {
    /// How the run ended, as the daemon tells the window.
    async fn ended(&mut self) -> StepRun {
        let ended = async {
            loop {
                let told = self.told.recv().await.expect("the daemon is there");
                if told.method == STEP_RUN {
                    let run: StepRun = serde_json::from_value(told.params).unwrap();
                    if run.end.is_some() {
                        return run;
                    }
                }
            }
        };
        tokio::time::timeout(SOON, ended)
            .await
            .expect("the run ends")
    }
}

/// The file with which the daemon says that it waits before a change.
const HELD: &str = "in-place/held";

fn daemon(root: &Path) -> Child {
    let log = std::fs::File::options()
        .create(true)
        .append(true)
        .open(root.join("daemon.log"))
        .unwrap();
    let home = root.join("home");
    let path = std::env::var_os("PATH").unwrap();
    common::subprocess::isolated_daemon(DAEMON, &root.join("state"), &home)
        .envs(common::daemon_env(root, true))
        .env("JUPYTER_DATA_DIR", home.join("jupyter"))
        .env("IPYTHONDIR", home.join("ipython"))
        .env("PATH", path)
        .env("SANDHILL_TEST_REQUEST_LIMIT_MS", "4000")
        .env("SANDHILL_TEST_PUBLISH_HELD", root.join(HELD))
        .stdin(Stdio::null())
        .stderr(Stdio::from(log))
        .kill_on_drop(true)
        .spawn()
        .unwrap()
}

/// An analysis whose steps up to this one have run.
fn analysis(root: &Path, language: GuidedLanguage) -> String {
    let matrix = root.join("ctrl/filtered_feature_bc_matrix");
    std::fs::create_dir_all(&matrix).unwrap();
    for file in ["barcodes.tsv", "features.tsv", "matrix.mtx"] {
        std::fs::write(matrix.join(file), "no real matrix\n").unwrap();
    }
    let project = guided::create(
        GuidedKind::SingleCell,
        language,
        &root.to_string_lossy(),
        "PBMC",
        &[matrix.to_string_lossy().into_owned()],
        None,
    )
    .unwrap();
    std::fs::create_dir_all(project.join("results")).unwrap();
    for file in [
        "results/sc_filtered.rds",
        "results/sc_clustered.rds",
        sandhill_proto::SC_PYTHON_NORMALISED,
        sandhill_proto::SC_PYTHON_CLUSTERED,
    ] {
        std::fs::write(project.join(file), "no real cells\n").unwrap();
    }
    let mut analysis = guided::read(&project).unwrap();
    for step in &mut analysis.steps {
        step.status = GuidedStatus::Done;
        if step.id == STEP {
            step.status = GuidedStatus::OutOfDate;
        }
    }
    guided::save(&project, analysis).unwrap();
    project.to_string_lossy().into_owned()
}

/// An agent whose card has [`FIRST`] and then [`STEP`]. It has given up
/// waiting for it: `app/tests/step_runs.rs` has one that waits.
struct Agent(steps::Agent);

impl std::ops::Deref for Agent {
    type Target = steps::Agent;

    fn deref(&self) -> &steps::Agent {
        &self.0
    }
}

impl Agent {
    async fn new(world: &World) -> Self {
        let client = world.client().await;
        Self(steps::Agent::new(&client, &world.project, "Codex", None).await)
    }

    async fn asks(&self) -> Result<GuideAsked, ClientError> {
        self.leaves_card(&[FIRST, STEP]).await
    }

    /// Asked for, and Run pressed in `window`.
    async fn approve(&self, world: &World, window: &Window) -> Result<GuideApproved, ClientError> {
        let card = self.asks().await?;
        let approved = steps::press_run(&window.client, &world.project, &card).await?;
        Ok(approved.expect("nothing changed"))
    }

    /// The card's first step, for this agent.
    fn start(&self, world: &World, window: &Window) -> Box<StepRunStart> {
        let request = match world.language {
            GuidedLanguage::R => QuickRequest::ScCluster {
                input: "results/sc_filtered.rds".into(),
                settings: Default::default(),
                output: "results/sc_clustered.rds".into(),
            },
            GuidedLanguage::Python => QuickRequest::ScClusterPython {
                input: sandhill_proto::SC_PYTHON_NORMALISED.into(),
                settings: Default::default(),
                output: sandhill_proto::SC_PYTHON_CLUSTERED.into(),
            },
        };
        Box::new(StepRunStart {
            step: Some(FIRST),
            words: "Finding the clusters…".into(),
            requests: vec![request],
            author: Some(self.author.clone()),
            ..world.start(window)
        })
    }

    /// The card's step begins in the window that has it.
    async fn starts(&self, world: &World, window: &Window) {
        let run = self.start(world, window);
        let project = world.project.clone();
        let start = Call::StartStepRun { project, run };
        let started: StepRunStarted = window.client.call(start).await.unwrap();
        assert!(started.run.is_some());
    }

    /// The first step ran once, for this agent.
    fn ran_once(&self, world: &World) {
        let step = world.record_of(FIRST);
        let [line] = &step.history[..] else {
            panic!("{:?}", step.history)
        };
        assert_eq!(line.author.as_ref(), Some(&self.author));
        assert_eq!((step.status, line.stopped_ms), (GuidedStatus::Done, None));
    }
}

async fn left_of(world: &World, client: &Client) -> Option<GuideApproved> {
    let project = world.project.clone();
    client
        .call(Call::ApprovedGuideRun { project })
        .await
        .unwrap()
}

async fn takes(world: &World, window: &Window, card: &GuideApproved) -> bool {
    window
        .client
        .call(Call::TakeApprovedStep {
            project: world.project.clone(),
            approved: card.id.clone(),
            step: card.next().unwrap(),
        })
        .await
        .unwrap()
}

async fn until(what: &str, mut there: impl FnMut() -> bool) {
    let started = Instant::now();
    while !there() {
        assert!(started.elapsed() < SOON, "{what} never came");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn how(run: &StepRun) -> StepRunHow {
    eprintln!("ended: {:?}", run.end);
    run.end.as_ref().unwrap().how
}

/// The project closed in the middle: the step finishes, R or Python ends
/// after it, and whoever opens the project next is told once.
#[tokio::test]
async fn a_step_goes_on_when_its_project_is_closed() {
    for world in worlds().await {
        let window = world.first().await;
        world.hold();
        let mut start = world.start(&window);
        let author = GuideAuthor {
            agent: "Claude Code".into(),
            conversation: "one".into(),
            model: Some("Opus 5.6".into()),
        };
        let agent = steps::approved(&window.client, &world.project, STEP, &author).await;
        let author = agent.author.clone();
        start.author = Some(author.clone());
        let before = world.asked();
        let started: StepRunStarted = window
            .client
            .call(Call::StartStepRun {
                project: world.project.clone(),
                run: Box::new(start),
            })
            .await
            .unwrap();
        until("the request", || world.asked() > before).await;
        let session = window.session.clone();
        assert!(world.close(window).await.is_empty(), "nothing ends yet");
        world.release();

        let client = world.client().await;
        let gone = async {
            loop {
                let all: Vec<SessionInfo> = client.call(Call::ListSessions).await.unwrap();
                let own = all.iter().find(|s| s.id == session).unwrap();
                if own.status == SessionStatus::Ended {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::time::timeout(SOON, gone)
            .await
            .expect("R ends after its step");
        world.has(&[false]);
        assert_eq!(world.record().history[0].author, Some(author));

        let run = world.opened_after().await;
        assert_eq!(how(&run), StepRunHow::Finished);
        assert_eq!(run.end.as_ref().unwrap().tables.len(), 1);
        assert_eq!(Some(&run.id), started.run.as_ref().map(|run| &run.id));
        let (project, run) = (world.project.clone(), run.id);
        let seen = Call::SeenStepRun { project, run };
        client.call::<Value>(seen).await.unwrap();
        assert_eq!(world.current(&client).await, None);
        let left = std::fs::read_dir(world.path("state/step-runs")).unwrap();
        assert_eq!(left.count(), 0);
    }
}

/// Run, and the project closed or the window gone in the same moment: the
/// window has said that the step goes on, so it does.
#[tokio::test]
async fn a_step_begun_as_its_window_closes_goes_on() {
    for world in worlds().await {
        // Another window has the project open, so R stays.
        let window = world.first().await;
        let mut last = None;
        for n in 0..40 {
            let client = world.client().await;
            let started = client.call::<StepRunStarted>(Call::StartStepRun {
                project: world.project.clone(),
                run: Box::new(world.start(&window)),
            });
            if n % 2 == 0 {
                let project = world.project.clone();
                let closed = client.call::<Value>(Call::CloseProject { project });
                let (started, closed) = tokio::join!(started, closed);
                closed.unwrap();
                let run = started.unwrap_or_else(|err| panic!("start {n}: {err}")).run;
                assert!(run.is_some());
            } else {
                // Sent, and its answer never read.
                let sent = tokio::time::timeout(Duration::from_millis(1), started).await;
                drop((sent, client));
                let before = Instant::now();
                while world.current(&window.client).await.map(|run| run.id) == last {
                    assert!(before.elapsed() < SOON, "start {n} was lost");
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
            let run = world.opened_after().await;
            assert_eq!(how(&run), StepRunHow::Finished);
            assert_ne!(Some(&run.id), last.as_ref());
            last = Some(run.id);
        }
        world.has(&[false; 40]);
        // None of the windows that went holds the project open.
        let session = window.session.clone();
        assert_eq!(world.close(window).await, [session]);
    }
}

/// The window puts the sample table into R as it starts: a step asked for
/// meanwhile waits for that, as it takes no time. It doesn't wait for the
/// analyst's own long code.
#[tokio::test]
async fn a_step_waits_for_short_work_in_its_session() {
    for world in worlds().await {
        let mut window = world.first().await;
        let sleeps = |seconds: u32| match world.language {
            GuidedLanguage::R => format!("Sys.sleep({seconds})"),
            GuidedLanguage::Python => format!("import time; time.sleep({seconds})"),
        };
        let session = window.session.clone();
        let execute = |code: String| Call::Execute {
            session: session.clone(),
            code,
            cell: None,
            quiet: false,
            by: Some("Sandhill".into()),
            quarto_text: None,
            chunk_lines: None,
        };
        let short: Value = window.client.call(execute(sleeps(1))).await.unwrap();
        assert!(short["run"].is_string());
        world.run(&window).await;
        assert_eq!(how(&window.ended().await), StepRunHow::Finished);
        world.has(&[false]);

        // So does a step that the window sends itself, as no window starts
        // one before the sample sheet is read. What it asks beside a step
        // is refused at once.
        let start = world.start(&window);
        for step in [start.step, None] {
            let _: Value = window.client.call(execute(sleeps(1))).await.unwrap();
            let asked = window.client.call::<Value>(Call::QuickRun {
                session: start.session.clone(),
                project: world.project.clone(),
                request: start.requests[0].clone(),
                guided_step: step,
            });
            match (step, asked.await) {
                (Some(_), answer) => assert!(answer.is_ok(), "{answer:?}"),
                (None, answer) => {
                    let why = answer.unwrap_err().to_string();
                    assert!(why.contains("busy running code"), "{why}");
                }
            }
        }
        world.run(&window).await;
        assert_eq!(how(&window.ended().await), StepRunHow::Finished);
        world.has(&[false, false]);

        let long = execute(sleeps(30));
        window.client.call::<Value>(long).await.unwrap();
        world.run(&window).await;
        let run = window.ended().await;
        assert_eq!(how(&run), StepRunHow::Failed);
        let why = run.end.unwrap().error.unwrap();
        assert!(why.contains("busy running code"), "{why}");
        world.has(&[false, false]);
    }
}

/// R and Python stay with what they hold however long the daemon is gone.
/// Ark on Linux looks every five seconds whether what started it is still
/// there, and would end.
#[tokio::test]
async fn r_and_python_stay_while_no_daemon_runs() {
    let mut left = Vec::new();
    for mut world in worlds().await {
        let mut window = world.window().await;
        let kept = world.path("kept");
        let write = format!("{:?}", kept.to_string_lossy());
        let (set, tell) = match world.language {
            GuidedLanguage::R => (
                "kept <- 41",
                format!("writeLines(paste(kept + 1), {write})"),
            ),
            GuidedLanguage::Python => (
                "kept = 41",
                format!("with open({write}, 'w') as f: f.write(str(kept + 1))"),
            ),
        };
        let session = window.session.clone();
        // To its end: a run is taken before it has left the daemon, and
        // would end with it.
        let ran = common::daemon::run(&mut window.client, &session, set, None, None).await;
        assert_eq!(ran, "ok", "{}", world.kernel);
        world.kill().await;
        left.push((world, session, tell, kept));
    }
    tokio::time::sleep(Duration::from_secs(12)).await;
    for (mut world, session, tell, kept) in left {
        world.restart();
        let mut client = world.client().await;
        eprintln!("asking {} what it holds", world.kernel);
        let ran = common::daemon::run(&mut client, &session, &tell, None, None).await;
        assert_eq!(ran, "ok", "{} no longer has it", world.kernel);
        let kept = std::fs::read_to_string(&kept).unwrap();
        assert_eq!(kept.trim(), "42", "{}", world.kernel);
    }
}

/// A kernel stuck in code that takes no interrupt ends when it is forced
/// to, and so does the shell that keeps Ark on Linux: under the daemon that
/// started it, and on Linux under the next one, which only took it over (a
/// Mac never kills by a saved number).
#[tokio::test]
async fn a_stuck_kernel_ends_when_forced() {
    for mut world in worlds().await {
        for (taken_over, all) in [(false, false), (false, true), (true, false), (true, true)] {
            if taken_over && !cfg!(target_os = "linux") {
                continue;
            }
            let window = world.window().await;
            let session = window.session.clone();
            world.idle(&window).await;
            let sessions = window.client.list_sessions().await.unwrap();
            let pid = sessions.iter().find(|s| s.id == session).unwrap().pid;
            let pid = pid.unwrap();
            let daemon = world.child.id().unwrap();
            let keeper = parent(pid).filter(|parent| ![1, daemon].contains(parent));

            let stuck = world.path("stuck");
            let file = json!(stuck).to_string();
            let code = match world.language {
                GuidedLanguage::R => {
                    format!("suspendInterrupts({{ file.create({file}); repeat Sys.sleep(1) }})")
                }
                GuidedLanguage::Python => format!(
                    "import time\nopen({file}, 'w').close()\nwhile True:\n    try:\n        \
                     time.sleep(1)\n    except KeyboardInterrupt:\n        pass"
                ),
            };
            window
                .client
                .execute_quietly(&session, &code)
                .await
                .unwrap();
            until("the stuck code", || stuck.exists()).await;
            std::fs::remove_file(&stuck).unwrap();
            if taken_over {
                world.kill().await;
                world.restart();
            }
            let client = world.client().await;
            assert!(kernel::pid_alive(pid));
            if all {
                let stop = Call::StopResources { force: true };
                let stopped: Value = client.call(stop).await.unwrap();
                assert_eq!(stopped["stopped"], true, "{stopped}");
            } else {
                let force = Call::ForceStop { session };
                client.call::<Value>(force).await.unwrap();
            }
            let ended = || {
                let mut left = keeper.iter().chain([&pid]);
                !left.any(|pid| kernel::pid_alive(*pid))
            };
            until("the kernel and its keeper to end", ended).await;
            if all {
                // It starts nothing more until the next one.
                world.kill().await;
                world.restart();
            }
        }
    }
}

/// The process that started `pid` and is still there, or 1.
fn parent(pid: u32) -> Option<u32> {
    let ps = std::process::Command::new("ps")
        .args(["-o", "ppid=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    String::from_utf8(ps.stdout).unwrap().trim().parse().ok()
}

/// The daemon killed before the request is sent, while R is at it, after
/// its answer and while the result is written: the next one ends the run
/// the same, and asks R once.
#[tokio::test]
async fn a_step_outlives_its_daemon() {
    for mut world in worlds().await {
        let window = world.first().await;
        let mut done = Vec::new();

        world.run(&window).await;
        world.kill().await;
        world.restart();
        assert_eq!(how(&world.opened_after().await), StepRunHow::Finished);
        done.push(false);
        world.has(&done);
        assert_eq!(world.asked(), 1);

        let window = world.window().await;
        world.hold();
        world.run_until_asked(&window).await;
        world.kill().await;
        world.restart();
        // Opened while it runs: the window joins it.
        let mut window = world.window().await;
        let joined = world.current(&window.client).await.unwrap();
        assert!(joined.end.is_none() && joined.words == "Finding marker genes…");
        world.release();
        assert_eq!(how(&window.ended().await), StepRunHow::Finished);
        done.push(false);
        world.has(&done);

        // What a failure says with nothing in its way.
        std::fs::write(world.path("fail"), "").unwrap();
        world.run(&window).await;
        let failed = window.ended().await.end.unwrap().error.unwrap();
        assert!(failed.contains("no genes"), "{failed}");
        std::fs::remove_file(world.path("fail")).unwrap();

        for fails in [false, true] {
            world.hold();
            world.run_until_asked(&window).await;
            world.kill().await;
            if fails {
                std::fs::write(world.path("fail"), "").unwrap();
            }
            world.release();
            let runs = world.path("state/step-runs");
            until("the answer", || answered(&runs)).await;
            world.restart();
            let run = world.opened_after().await;
            if fails {
                assert_eq!(how(&run), StepRunHow::Failed);
                assert_eq!(run.end.unwrap().error.as_deref(), Some(&*failed));
                std::fs::remove_file(world.path("fail")).unwrap();
            } else {
                assert_eq!(how(&run), StepRunHow::Finished);
                done.push(false);
            }
            world.has(&done);
            window = world.window().await;
        }

        // Its record is locked while the daemon wants to write into it.
        let asked = world.asked();
        let lock = world.record_lock();
        world.run_until_asked(&window).await;
        let runs = world.path("state/step-runs");
        until("the answer", || answered(&runs)).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        world.kill().await;
        drop(lock);
        world.restart();
        assert_eq!(how(&world.opened_after().await), StepRunHow::Finished);
        done.push(false);
        world.has(&done);
        assert_eq!(world.asked(), asked + 1);
    }
}

/// Whether R or Python has left an answer beside a run file.
fn answered(runs: &Path) -> bool {
    let folders = std::fs::read_dir(runs).into_iter().flatten().flatten();
    folders
        .filter_map(|folder| std::fs::read_dir(folder.path()).ok())
        .flat_map(|files| files.flatten())
        .any(|file| {
            let name = file.file_name().to_string_lossy().into_owned();
            name.starts_with("answer-") && name.ends_with(".json")
        })
}

impl World {
    fn record_lock(&self) -> std::fs::File {
        let lock = Path::new(&self.project).join(".sandhill/.analysis-record.lock");
        let lock = std::fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(lock)
            .unwrap();
        lock.lock().unwrap();
        lock
    }
}

/// Another build's app replaces the daemon at once, though a step is on.
#[tokio::test]
async fn an_update_does_not_wait_for_a_step() {
    for mut world in worlds().await {
        let window = world.first().await;
        world.hold();
        world.run_until_asked(&window).await;
        let started = Instant::now();
        let build = "another".into();
        let replaced: Value = window
            .client
            .call(Call::PrepareAttach { build })
            .await
            .unwrap();
        assert_eq!(replaced["restart"], true);
        let ended = tokio::time::timeout(SOON, world.child.wait()).await;
        assert!(ended.unwrap().unwrap().success());
        assert!(started.elapsed() < Duration::from_secs(3));
        world.restart();
        world.release();
        assert_eq!(how(&world.opened_after().await), StepRunHow::Finished);
        world.has(&[false]);
    }
}

/// Stop before the request is sent, while it runs, from another window,
/// from the Console, just before the daemon is killed, and after the end.
#[tokio::test]
async fn a_stopped_step_stays_stopped() {
    for mut world in worlds().await {
        let mut window = world.first().await;
        world.hold();
        let run = world.run(&window).await;
        world.stop(&window.client, &run).await;
        assert_eq!(how(&window.ended().await), StepRunHow::Stopped);
        let mut stopped = vec![true];
        world.has(&stopped);

        let mut other = world.window().await;
        let run = world.run_until_asked(&window).await;
        assert_eq!(world.current(&other.client).await.unwrap().id, run.id);
        world.stop(&other.client, &run).await;
        for window in [&mut window, &mut other] {
            let ended = window.ended().await;
            assert_eq!((how(&ended), &ended.id), (StepRunHow::Stopped, &run.id));
        }
        stopped.push(true);
        world.has(&stopped);

        world.run_until_asked(&window).await;
        window.client.interrupt(&window.session).await.unwrap();
        assert_eq!(how(&window.ended().await), StepRunHow::Stopped);
        stopped.push(true);
        world.has(&stopped);

        // The next daemon goes on with the Stop, not with the step.
        let stubborn = world.path("stubborn");
        std::fs::write(&stubborn, "").unwrap();
        let run = world.run_until_asked(&window).await;
        world.stop(&window.client, &run).await;
        world.kill().await;
        world.restart();
        let client = world.client().await;
        assert!(world.current(&client).await.unwrap().stopping);
        std::fs::remove_file(&stubborn).unwrap();
        assert_eq!(how(&world.opened_after().await), StepRunHow::Stopped);
        stopped.push(true);
        world.has(&stopped);

        // One that has ended stays as it is.
        world.release();
        let mut window = world.window().await;
        let run = world.run(&window).await;
        assert_eq!(how(&window.ended().await), StepRunHow::Finished);
        world.stop(&window.client, &run).await;
        let after = world.current(&window.client).await.unwrap();
        assert_eq!(how(&after), StepRunHow::Finished);
        stopped.push(false);
        world.has(&stopped);
    }
}

fn signal(signal: &str, pid: u32) {
    let sent = std::process::Command::new("/bin/kill")
        .args([signal, &pid.to_string()])
        .status();
    assert!(sent.unwrap().success());
}

/// R or Python killed in the middle, with the daemon there and without it:
/// the project stays as it was, and says so until somebody has seen it.
#[tokio::test]
async fn a_step_whose_kernel_ends_says_so() {
    for mut world in worlds().await {
        let before = world.record();
        for away in [false, true] {
            let mut window = world.first().await;
            world.hold();
            world.run_until_asked(&window).await;
            let pid = world.pid().await;
            if away {
                world.kill().await;
            }
            signal("-KILL", pid);
            let run = if away {
                world.restart();
                world.opened_after().await
            } else {
                window.ended().await
            };
            assert_eq!(how(&run), StepRunHow::KernelEnded);
            assert_eq!(world.record(), before);
            world.release();
        }
    }
}

/// R or Python that ended a moment before Run, which the daemon looks for
/// only now and then: the step doesn't begin, so that the window can start
/// the kernel again and run it there, and the session is over at once.
#[tokio::test]
async fn a_step_isnt_begun_in_a_kernel_that_has_just_ended() {
    for world in worlds().await {
        let before = world.record();
        let window = world.first().await;
        signal("-KILL", world.pid().await);
        // Its connection closes as it goes.
        tokio::time::sleep(Duration::from_millis(100)).await;
        let refused = world.try_run(&window).await.unwrap_err().to_string();
        assert!(refused.contains("isn't running."), "{refused}");
        assert!(world.current(&window.client).await.is_none());
        let sessions: Vec<SessionInfo> = window.client.call(Call::ListSessions).await.unwrap();
        let own = sessions.iter().find(|s| s.id == window.session).unwrap();
        assert_eq!((own.status, own.pending_runs), (SessionStatus::Ended, 0));
        assert_eq!(world.record(), before);
    }
}

/// R or Python killed right after it saved: the project keeps the whole
/// result of the run before, and nothing of this one is left beside it.
#[tokio::test]
async fn a_kernel_killed_after_it_saved_changes_nothing() {
    for world in worlds().await {
        let mut window = world.first().await;
        world.run(&window).await;
        assert_eq!(how(&window.ended().await), StepRunHow::Finished);
        let table = Path::new(&world.project).join(TABLE);
        let (record, saved) = (world.record(), std::fs::read(&table).unwrap());
        std::fs::write(world.path("dies"), "").unwrap();
        world.run(&window).await;
        assert_eq!(how(&window.ended().await), StepRunHow::KernelEnded);
        assert_eq!(std::fs::read(&table).unwrap(), saved);
        assert_eq!(world.record(), record);
        assert!(!world.staged().exists());
    }
}

/// One run at a time in a project; the refused one leaves nothing behind.
/// And nothing starts from a window that has closed the project, in another
/// project's session, or without the inputs.
#[tokio::test]
async fn what_can_not_start_is_refused() {
    for world in worlds().await {
        let mut window = world.first().await;
        let other = world.window().await;
        world.hold();
        let run = world.run_until_asked(&window).await;
        for refused in [&window, &other] {
            let error = world.try_run(refused).await.unwrap_err().to_string();
            assert!(
                error.contains("A step is running in this analysis."),
                "{error}"
            );
        }
        assert_eq!(world.current(&other.client).await.unwrap().id, run.id);
        world.release();
        assert_eq!(how(&window.ended().await), StepRunHow::Finished);

        let mut start = world.start(&window);
        start.session = "not-there".into();
        let project = world.project.clone();
        let run = Box::new(start);
        let refused = window
            .client
            .call::<Value>(Call::StartStepRun { project, run })
            .await;
        assert!(refused.is_err());

        let mut start = world.start(&window);
        start.step = None;
        start.requests = vec![QuickRequest::ScRead {
            samples: Vec::new(),
        }];
        std::fs::rename(world.path("ctrl"), world.path("moved")).unwrap();
        let project = world.project.clone();
        let run = Box::new(start);
        let missing: StepRunStarted = window
            .client
            .call(Call::StartStepRun { project, run })
            .await
            .unwrap();
        assert!(missing.run.is_none());
        assert!(!missing.inputs.unwrap().missing.is_empty());

        // Its window has closed the project.
        let project = world.project.clone();
        let close = Call::CloseProject {
            project: project.clone(),
        };
        other.client.call::<Value>(close).await.unwrap();
        let run = Box::new(world.start(&other));
        let late = Call::StartStepRun { project, run };
        let late = other.client.call::<Value>(late).await;
        assert!(late.unwrap_err().to_string().contains("stopped"));
        world.has(&[false]);
        assert_eq!(world.asked(), 1);
    }
}

/// A window that hasn't heard of the run saves the whole record as it knew
/// it: the run stays.
#[tokio::test]
async fn an_older_copy_of_the_record_does_not_undo_a_run() {
    for world in worlds().await {
        let mut window = world.first().await;
        let project = world.project.clone();
        let old: GuidedAnalysis = window
            .client
            .call(Call::GuidedRead {
                project: project.clone(),
            })
            .await
            .unwrap();
        world.run(&window).await;
        assert_eq!(how(&window.ended().await), StepRunHow::Finished);
        let save = Call::GuidedSave {
            project,
            analysis: Box::new(old),
        };
        window.client.call::<Value>(save).await.unwrap();
        world.has(&[false]);
    }
}

/// What a window waits for has a limit, here of four seconds; a step that
/// the daemon carries has none.
#[tokio::test]
async fn a_step_takes_as_long_as_it_takes() {
    for world in worlds().await {
        let mut window = world.first().await;
        world.hold();
        world.run_until_asked(&window).await;
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert!(world.current(&window.client).await.unwrap().end.is_none());
        #[cfg(target_os = "macos")]
        assert!(world.stays_awake());
        world.release();
        let run = window.ended().await;
        #[cfg(target_os = "macos")]
        until("sleep", || !world.stays_awake()).await;
        assert_eq!(how(&run), StepRunHow::Finished);
        assert!(run.end.unwrap().took_ms > 5000);

        world.hold();
        let request = world.start(&window).requests.remove(0);
        let waited = window
            .client
            .call::<Value>(Call::QuickRun {
                session: window.session.clone(),
                project: world.project.clone(),
                request,
                guided_step: Some(STEP),
            })
            .await;
        assert!(waited.unwrap_err().to_string().contains("too long"));
        world.release();
    }
}

/// Stop All ends the step instead of waiting for it.
#[tokio::test]
async fn stop_all_stops_a_step() {
    for world in worlds().await {
        let window = world.first().await;
        world.hold();
        world.run_until_asked(&window).await;
        let started = Instant::now();
        let force = false;
        let stopped: Value = window
            .client
            .call(Call::StopResources { force })
            .await
            .unwrap();
        assert_eq!(stopped["stopped"], true, "{stopped}");
        assert!(started.elapsed() < Duration::from_secs(20));
        world.has(&[true]);
    }
}

/// A result that can't be put into the project waits beside the run file,
/// over a restart too; Clean Up leaves it, and opening the project tries
/// again. So does a run whose own file can't be written.
#[tokio::test]
async fn a_result_that_can_not_be_written_waits() {
    use std::os::unix::fs::PermissionsExt;
    let allow = |folder: &Path, mode: u32| {
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    for mut world in worlds().await {
        let mut window = world.first().await;
        let record = Path::new(&world.project).join(".sandhill");
        world.hold();
        world.run_until_asked(&window).await;
        allow(&record, 0o500);
        world.release();
        let run = window.ended().await;
        let end = run.end.as_ref().unwrap();
        assert_eq!(end.how, StepRunHow::Finished);
        assert!(end.unwritten.is_some(), "{end:?}");

        // Seen or not, it isn't forgotten.
        let project = world.project.clone();
        let seen = Call::SeenStepRun {
            project,
            run: run.id.clone(),
        };
        window.client.call::<Value>(seen).await.unwrap();
        world.close(window).await;
        world.kill().await;
        world.restart();
        let client = world.client().await;
        let still = world.opened_after().await;
        assert!(still.end.unwrap().unwritten.is_some());
        let stop = Call::StopResources { force: true };
        client.call::<Value>(stop).await.unwrap();
        let clean = Call::CleanStorage {
            categories: vec!["history".into()],
        };
        let refused = client.call::<Value>(clean).await.unwrap_err().to_string();
        assert!(refused.contains("not saved in its project"), "{refused}");

        allow(&record, 0o700);
        world.kill().await;
        world.restart();
        let run = world.opened_after().await;
        let end = run.end.unwrap();
        assert_eq!((end.how, end.unwritten), (StepRunHow::Finished, None));
        world.has(&[false]);

        let mut window = world.first().await;
        world.hold();
        let run = world.run_until_asked(&window).await;
        let folder = world.path("state/step-runs").join(&run.id);
        allow(&folder, 0o500);
        world.release();
        let run = window.ended().await;
        assert!(run.end.unwrap().unwritten.is_some());
        allow(&folder, 0o700);
        let run = world.current(&window.client).await.unwrap();
        assert_eq!(run.end.unwrap().unwritten, None);
        world.has(&[false, false]);
    }
}

/// The project closed, and the daemon killed, while an agent's approved
/// step runs: the agent is told how it ended and what still waits, once;
/// the next step is there for the window that opens the project, and has
/// an answer of its own.
#[tokio::test]
async fn an_approved_card_outlives_its_window_and_its_daemon() {
    for mut world in worlds().await {
        let window = world.first().await;
        let agent = Agent::new(&world).await;
        world.hold();
        let card = agent.approve(&world, &window).await.unwrap();
        assert_eq!(card.next(), Some(FIRST));
        let again = agent.approve(&world, &window).await.unwrap_err();
        assert!(again.to_string().contains("already has a run"), "{again}");
        agent.starts(&world, &window).await;
        let card = left_of(&world, &window.client).await.unwrap();
        assert_eq!((card.runs, &card.waits[..]), (Some(FIRST), &[STEP][..]));
        world.close(window).await;
        world.kill().await;
        world.restart();
        world.client().await;
        assert!(agent.told().is_empty(), "the step still runs");
        world.release();
        until("the agent's answer", || !agent.told().is_empty()).await;
        world.kill().await;
        world.restart();

        let window = world.window().await;
        let [told] = &agent.told()[..] else {
            panic!("{:?}", agent.told())
        };
        assert_eq!(told["status"], "waiting", "{told}");
        assert_eq!(told["steps"][0]["step"], json!(FIRST));
        assert_eq!(told["steps"][0]["summary"], "One cluster has marker genes.");
        assert_eq!(told["waiting"], json!([STEP]));
        agent.ran_once(&world);
        assert_eq!(world.asked(), 1, "the step ran once");

        let card = left_of(&world, &window.client).await.unwrap();
        assert_eq!(card.next(), Some(STEP));
        assert!(takes(&world, &window, &card).await);
        let failed = Call::ApprovedStepEnded {
            project: world.project.clone(),
            approved: card.id,
            step: STEP,
            why: Some("Marker genes needs two clusters.".into()),
        };
        window.client.call::<Value>(failed).await.unwrap();
        let told = agent.told();
        assert_eq!(told.len(), 2, "{told:?}");
        assert_eq!(told[1]["status"], "stopped");
        assert_eq!(told[1]["steps"], json!([]));
        let why = told[1]["problem"].as_str().unwrap();
        assert!(why.contains("two clusters"), "{why}");
        assert!(left_of(&world, &window.client).await.is_none());
    }
}

/// The card's step is a newer Sandhill's: the agent hears nothing of it
/// from an older one, as if its step had never begun, and the card goes on
/// where the run does.
#[tokio::test]
async fn an_approved_step_of_a_newer_sandhill_waits_for_it() {
    for mut world in worlds().await {
        let window = world.first().await;
        let agent = Agent::new(&world).await;
        world.hold();
        agent.approve(&world, &window).await.unwrap();
        agent.starts(&world, &window).await;
        until("the request", || world.asked() == 1).await;
        world.close(window).await;
        world.kill().await;
        let files = |folder: &Path| {
            let files = std::fs::read_dir(folder).unwrap().flatten();
            // Killed as it saves, a daemon can leave half a file there.
            let whole = |path: &PathBuf| path.extension().is_none_or(|kind| kind != "tmp");
            let files = files.map(|file| file.path()).filter(whole);
            files.partition::<Vec<_>, _>(|path| path.is_dir())
        };
        let (runs, cards) = files(&world.path("state/step-runs"));
        let ([run], [card]) = (&runs[..], &cards[..]) else {
            panic!("{runs:?} {cards:?}");
        };
        let run = run.join("run.json");
        let (ours, approved) = (std::fs::read(&run).unwrap(), std::fs::read(card).unwrap());
        let mut newer: Value = serde_json::from_slice(&ours).unwrap();
        newer["version"] = json!(newer["version"].as_i64().unwrap() + 1);
        std::fs::write(&run, newer.to_string()).unwrap();

        world.restart();
        let client = world.client().await;
        assert!(left_of(&world, &client).await.is_none());
        assert_eq!(std::fs::read(card).unwrap(), approved);
        assert!(agent.told().is_empty(), "{:?}", agent.told());

        world.kill().await;
        std::fs::write(&run, ours).unwrap();
        world.restart();
        world.client().await;
        world.release();
        until("the agent's answer", || !agent.told().is_empty()).await;
        assert_eq!(agent.told()[0]["status"], "waiting");
        agent.ran_once(&world);
    }
}

/// A card that a daemon before phase 4 of the plan left while a window sent
/// its step's requests itself: that step ended with the daemon. Its agent is
/// told so, once, and what the card still had waiting is left out.
#[tokio::test]
async fn an_approved_step_that_an_older_window_ran_is_over() {
    for mut world in worlds().await {
        let window = world.first().await;
        let agent = Agent::new(&world).await;
        let card = agent.approve(&world, &window).await.unwrap();
        world.kill().await;
        let file = approved_file(&world.root, &card.id);
        let mut left: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        left["runs"] = json!({"step": FIRST, "by": "window"});
        left["waits"] = json!([STEP]);
        std::fs::write(&file, serde_json::to_vec(&left).unwrap()).unwrap();
        world.restart();
        let client = world.client().await;
        until("the agent's answer", || !agent.told().is_empty()).await;
        let [told] = &agent.told()[..] else {
            panic!("{:?}", agent.told())
        };
        assert_eq!(told["status"], "stopped", "{told}");
        assert_eq!(told["steps"], json!([]));
        let why = told["problem"].as_str().unwrap();
        assert!(why.contains("closed before the step ended"), "{why}");
        assert!(left_of(&world, &client).await.is_none());
        assert!(world.record_of(FIRST).history.is_empty());
    }
}

/// What a window keeps of its analysis isn't written into another one that
/// has its folder now.
#[tokio::test]
async fn a_windows_choices_stay_with_their_analysis() {
    use sandhill_proto::QuickColourScheme::{self, ColourBlind, Sandhill};
    let worlds = worlds().await;
    let Some(world) = worlds.first() else {
        return;
    };
    let root = Path::new(&world.project);
    let opens = async || {
        let client = world.client().await;
        world.current(&client).await;
        client
    };
    let saves = async |client: &Client, scheme: QuickColourScheme| {
        let mut analysis = guided::read(root).unwrap();
        analysis.figure_colours = Some(sandhill_proto::QuickColours::of(scheme));
        let save = Call::GuidedSave {
            project: world.project.clone(),
            analysis: Box::new(analysis),
        };
        client.call::<Value>(save).await
    };
    let scheme = || guided::read(root).unwrap().figure_colours.map(|c| c.scheme);
    let first = opens().await;
    saves(&first, ColourBlind).await.unwrap();

    let record = sandhill_proto::GUIDED_RECORD;
    let kept = std::fs::read(root.join(record)).unwrap();
    std::fs::rename(root, world.path("moved")).unwrap();
    std::fs::create_dir_all(root.join(record).parent().unwrap()).unwrap();
    std::fs::write(root.join(record), &kept).unwrap();
    let second = opens().await;
    let refused = saves(&first, Sandhill).await.unwrap_err().to_string();
    assert!(refused.contains("another one has its folder"), "{refused}");
    assert_eq!(scheme(), Some(ColourBlind));
    saves(&second, Sandhill).await.unwrap();
    assert_eq!(scheme(), Some(Sandhill));

    // The groups, comparison and cutoffs on the card, and the answers on a
    // bench Guide's pages, which look at the folder first.
    let own = folder::card(root).unwrap();
    let mut card = own.clone();
    card.cutoffs = sandhill_proto::QuickCutoffs {
        padj: 0.001,
        lfc: 3.0,
    };
    let project = || world.project.clone();
    let choices = || {
        let card = card.clone();
        [
            Call::SaveQuickCard {
                project: project(),
                card,
            },
            Call::SaveQpcrTargets {
                project: project(),
                revision: 0,
                targets: Vec::new(),
            },
            Call::SaveBlotSamples {
                project: project(),
                revision: 0,
                samples: Default::default(),
            },
        ]
    };
    for save in choices() {
        let what = format!("{save:?}");
        let refused = first.call::<Value>(save).await.unwrap_err().to_string();
        let said = refused.contains("another one has its folder");
        assert!(said, "{what}: {refused}");
    }
    assert_eq!(folder::card(root).unwrap(), own);
    let [save, ..] = choices();
    second.call::<Value>(save).await.unwrap();
    assert_eq!(folder::card(root).unwrap().cutoffs, card.cutoffs);
}

/// Where a daemon with its folder under `root` keeps the card `id`.
fn approved_file(root: &Path, id: &str) -> PathBuf {
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push(entry.path());
            } else if name.contains(id) {
                return entry.path();
            }
        }
    }
    panic!("the card {id} isn't kept");
}

/// A step with an agent's name begins only as the next one of a card that
/// the analyst pressed Run on, in the window that has it (Q1324): whoever
/// asks the daemon for it otherwise gets no run, and what the card has left
/// stays as it was.
#[tokio::test]
async fn nothing_begins_in_an_agents_name_without_its_approved_card() {
    let worlds = worlds().await;
    let Some(world) = worlds.first() else {
        return;
    };
    let window = world.first().await;
    let other = world.window().await;
    let agent = Agent::new(world).await;
    let asks = |change: &dyn Fn(&mut StepRunStart)| {
        let mut run = agent.start(world, &window);
        change(&mut run);
        let project = world.project.clone();
        Call::StartStepRun { project, run }
    };
    let refused = async |on: &Window, call: Call| {
        let why = on.client.call::<StepRunStarted>(call).await.unwrap_err();
        assert!(why.to_string().contains("Nobody pressed Run"), "{why}");
        assert_eq!(world.current(&on.client).await, None);
        assert_eq!(world.asked(), 0, "R was asked for nothing");
    };
    refused(&window, asks(&|_| ())).await;

    let card = agent.approve(world, &window).await.unwrap();
    // Another window, another step, another agent, and a run that is no
    // step's own.
    refused(&other, asks(&|_| ())).await;
    refused(&window, asks(&|run| run.step = Some(STEP))).await;
    let another = |run: &mut StepRunStart| {
        let author = run.author.as_mut().unwrap();
        author.conversation = "another".into();
    };
    refused(&window, asks(&another)).await;
    let redraws = |run: &mut StepRunStart| {
        run.work = sandhill_proto::StepRunWork::Redraw { steps: vec![FIRST] };
    };
    refused(&window, asks(&redraws)).await;
    assert_eq!(left_of(world, &window.client).await, Some(card));
    assert!(agent.told().is_empty());

    let mut window = window;
    agent.starts(world, &window).await;
    window.ended().await;
    agent.ran_once(world);
    // The step that the card had is over: it doesn't run again.
    let again = window.client.call::<StepRunStarted>({
        let run = agent.start(world, &window);
        let project = world.project.clone();
        Call::StartStepRun { project, run }
    });
    let why = again.await.unwrap_err().to_string();
    assert!(why.contains("Nobody pressed Run"), "{why}");
    assert_eq!(world.asked(), 1);
    agent.ran_once(world);
}

/// Two windows with the project open: one of them starts the card's next
/// step, the other once that one has gone, and none after the analyst ran
/// a step by hand instead.
#[tokio::test]
async fn an_approved_step_is_one_windows_to_start() {
    let worlds = worlds().await;
    let Some(world) = worlds.first() else {
        return;
    };
    let one = world.first().await;
    let mut other = world.window().await;
    let agent = Agent::new(world).await;
    let card = agent.approve(world, &one).await.unwrap();
    assert!(!takes(world, &other, &card).await);
    assert!(takes(world, &one, &card).await);
    while other.told.try_recv().is_ok() {}
    world.close(one).await;
    let told = async {
        loop {
            let told = other.told.recv().await.unwrap();
            if told.method == GUIDE_APPROVED {
                return serde_json::from_value::<Option<GuideApproved>>(told.params).unwrap();
            }
        }
    };
    let offered = tokio::time::timeout(SOON, told).await.unwrap();
    assert_eq!(offered.as_ref(), Some(&card));
    assert!(agent.told().is_empty(), "a window can go on");

    world.run(&other).await;
    let [told] = &agent.told()[..] else {
        panic!("{:?}", agent.told())
    };
    assert_eq!(told["status"], "stopped");
    let why = told["problem"].as_str().unwrap();
    assert!(why.contains("by hand"), "{why}");
    assert!(left_of(world, &other.client).await.is_none());
    other.ended().await;
    world.has(&[false]);
    assert_eq!(agent.told().len(), 1);
}
