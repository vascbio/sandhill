//! What closing a project does to its R and Python, with real kernels
//! (Juanjose, 2026-12-23, Q1802 B, `docs/design/done/guide-background-plan.md`,
//! phase 1): only the one a Guide or an explored table started for itself
//! ends, once no window has the project open and nobody but Sandhill used
//! it. And Stop All, which stops a long step first. The rule itself is a
//! property test in `src/server/guide_sessions.rs`;
//! `app/tests/guide_closing.rs` closes and quits the app. Missing kernels
//! skip with a message.

use crate::common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::daemon::TestDaemon;
use sandhill_proto::client::Client;
use sandhill_proto::{
    Call, EVENT_RUN_FINISHED, Focus, GuidedStepId, KernelspecInfo, QuickRequest, QuickResult,
    RunStarted, SessionInfo, SessionRuns, SessionStatus,
};
use serde_json::Value;

const SOON: Duration = Duration::from_secs(15);

struct World {
    daemon: TestDaemon,
    project: String,
    dir: common::TempDir,
}

impl World {
    async fn new() -> Self {
        let dir = common::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (state, project) = (root.join("state"), root.join("LNCaP"));
        std::fs::create_dir_all(&state).unwrap();
        std::fs::create_dir_all(&project).unwrap();
        let world = Self {
            daemon: TestDaemon::start(&state).await,
            project: project.to_string_lossy().into_owned(),
            dir,
        };
        let path = world.project.clone();
        let client = world.daemon.client().await;
        client
            .call::<Value>(Call::TrustFolder { path })
            .await
            .unwrap();
        world
    }

    /// A window that has the project open.
    async fn window(&self) -> Client {
        let client = self.daemon.client().await;
        client
            .call::<Value>(Call::SetFocus {
                project: self.project.clone(),
                focus: Focus::default(),
            })
            .await
            .unwrap();
        client
    }

    async fn own(&self, window: &Client, kernel: &str) -> SessionInfo {
        window.call(self.guide(kernel)).await.unwrap()
    }

    fn guide(&self, kernel: &str) -> Call {
        Call::GuideSession {
            project: self.project.clone(),
            kernel: kernel.into(),
        }
    }

    /// A notebook's, or one from a Sandhill that marked none.
    async fn plain(&self, window: &Client, kernel: &str) -> String {
        let started: SessionInfo = window
            .call(Call::StartSession {
                kernel: kernel.into(),
                cwd: Some(self.project.clone()),
                project: Some(self.project.clone()),
            })
            .await
            .unwrap();
        assert!(!started.guide);
        started.id
    }

    async fn close(&self, window: &Client) -> Vec<String> {
        let project = self.project.clone();
        window.call(Call::CloseProject { project }).await.unwrap()
    }

    async fn running(&self) -> Vec<SessionInfo> {
        let client = self.daemon.client().await;
        let all: Vec<SessionInfo> = client.call(Call::ListSessions).await.unwrap();
        all.into_iter()
            .filter(|s| s.status == SessionStatus::Running)
            .collect()
    }

    /// A counts table, and an R that reads tables slowly while a file is
    /// there: the hold that `slowly` puts.
    fn tables(&self) -> PathBuf {
        let hold = self.dir.path().canonicalize().unwrap().join("hold");
        let project = Path::new(&self.project);
        std::fs::write(
            project.join(".Rprofile"),
            format!(
                "library(methods); invisible(suppressMessages(trace('scan', \
                 bquote(while (file.exists(.({:?}))) Sys.sleep(0.1)), print = FALSE, \
                 where = baseenv())))\n",
                hold.to_string_lossy()
            ),
        )
        .unwrap();
        let rows: String = (1..=20)
            .map(|i| format!("ENSG{i:011},{},{},{},{}\n", i * 3, i * 4, i * 9, i * 8))
            .collect();
        std::fs::write(project.join("counts.csv"), format!("gene,a,b,c,d\n{rows}")).unwrap();
        hold
    }

    fn load(&self, session: &str, step: Option<GuidedStepId>) -> Call {
        Call::QuickRun {
            session: session.into(),
            project: self.project.clone(),
            request: QuickRequest::Load {
                file: "counts.csv".into(),
                sheet: None,
                name: "counts".into(),
            },
            guided_step: step,
        }
    }
}

async fn start(client: &Client, session: &str, code: &str) -> RunStarted {
    client
        .call(Call::Execute {
            session: session.into(),
            code: code.into(),
            cell: None,
            quiet: false,
            by: None,
            quarto_text: None,
            chunk_lines: None,
        })
        .await
        .unwrap()
}

/// One kernel of each language, and code that sleeps for three seconds.
async fn kernels() -> Vec<(String, &'static str)> {
    let found = common::list_kernels().await;
    let mut kernels = Vec::new();
    let mut languages = Vec::new();
    for (language, code) in [
        ("r", "Sys.sleep(3); cat('slept')"),
        ("python", "import time; time.sleep(3); print('slept')"),
    ] {
        let speaks = |kernel: &&KernelspecInfo| kernel.language.eq_ignore_ascii_case(language);
        if let Some(kernel) = found.iter().find(speaks) {
            kernels.push((kernel.name.clone(), code));
            languages.push(language);
        }
    }
    common::went_without(&["r", "python"], &languages);
    kernels
}

#[tokio::test]
async fn closing_ends_only_the_guides_own_unused_kernel() {
    for (kernel, sleep) in kernels().await {
        eprintln!("testing {kernel}");
        let world = World::new().await;
        let window = world.window().await;
        // Started twice at once, it is one; the notebook's is another.
        let (own, again) = tokio::join!(world.own(&window, &kernel), world.own(&window, &kernel));
        assert_eq!(own.id, again.id);
        assert!(own.guide && !own.used);
        let mut notebook = world.window().await;
        let theirs = world.plain(&notebook, &kernel).await;
        notebook.subscribe(&theirs, None).await.unwrap();
        let cell = start(&notebook, &theirs, sleep).await;

        // Sandhill's own lines are no use, nor are its quiet lookups.
        let mut runner = world.daemon.client().await;
        common::daemon::run(&mut runner, &own.id, "1 + 1", None, Some("Sandhill")).await;
        let _: Value = runner
            .call(Call::ListVariables {
                session: own.id.clone(),
                path: Vec::new(),
            })
            .await
            .unwrap();
        let used = |found: &[SessionInfo]| found.iter().find(|s| s.id == own.id).unwrap().used;
        assert!(!used(&world.running().await));

        // The other window has the project open: nothing ends.
        assert!(world.close(&window).await.is_empty());
        assert_eq!(world.running().await.len(), 2);
        // The last one closes: the Guide's ends, the cell goes on.
        assert_eq!(world.close(&notebook).await, std::slice::from_ref(&own.id));
        let left = world.running().await;
        assert_eq!(left.len(), 1);
        assert_eq!((&left[0].id, left[0].pending_runs), (&theirs, 1));
        let status = loop {
            let event = tokio::time::timeout(SOON, notebook.next_event())
                .await
                .expect("the cell never ended")
                .unwrap();
            if event.run.as_ref() == Some(&cell.run) && event.msg_type == EVENT_RUN_FINISHED {
                break event.content["status"].clone();
            }
        };
        assert_eq!(status, "ok");

        // What a closed window still asks for starts nothing.
        let late = window.call::<Value>(world.guide(&kernel)).await;
        assert_eq!(
            late.unwrap_err().to_string(),
            "daemon error: The project was closed."
        );
        assert_eq!(world.running().await.len(), 1);
    }
}

#[tokio::test]
async fn a_kernel_in_use_stays_and_the_guide_takes_it_back() {
    for (kernel, sleep) in kernels().await {
        eprintln!("testing {kernel}");
        for by in [None, Some("Claude")] {
            let world = World::new().await;
            let window = world.window().await;
            let own = world.own(&window, &kernel).await;
            let mut runner = world.daemon.client().await;
            common::daemon::run(&mut runner, &own.id, "mine = 1", None, by).await;
            assert!(world.close(&window).await.is_empty(), "{by:?}");
            // Sandhill crashed, or its connection was lost: it stays too.
            let window = world.window().await;
            assert_eq!(world.own(&window, &kernel).await.id, own.id);
            drop(window);
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert_eq!(world.running().await.len(), 1);
        }

        // One that no Guide started is neither taken nor ended.
        let world = World::new().await;
        let window = world.window().await;
        let theirs = world.plain(&window, &kernel).await;
        let own = world.own(&window, &kernel).await;
        assert_ne!(own.id, theirs);
        // One whose own run goes on after a crash is left alone.
        let orphan = world.daemon.client().await;
        let _: RunStarted = orphan
            .call(Call::Execute {
                session: own.id.clone(),
                code: sleep.into(),
                cell: None,
                quiet: false,
                by: Some("Sandhill".into()),
                quarto_text: None,
                chunk_lines: None,
            })
            .await
            .unwrap();
        assert!(world.close(&window).await.is_empty());
        assert_eq!(world.running().await.len(), 2);
    }
}

/// Another daemon takes the kernels over, as each new version of Sandhill
/// starts one: it still knows whose they are and who used them.
#[tokio::test]
async fn a_new_daemon_knows_the_guides_kernel_and_its_use() {
    for (kernel, _) in kernels().await {
        eprintln!("testing {kernel}");
        for by in [Some("Sandhill"), None] {
            let mut world = World::new().await;
            let window = world.window().await;
            let own = world.own(&window, &kernel).await;
            let mut runner = world.daemon.client().await;
            common::daemon::run(&mut runner, &own.id, "kept = 1", None, by).await;
            drop((window, runner));

            let state = world.daemon.socket().parent().unwrap().to_path_buf();
            world.daemon.leave_kernels();
            world.daemon = TestDaemon::start(&state).await;
            let window = world.window().await;
            let again = world.own(&window, &kernel).await;
            assert_eq!((&again.id, again.guide), (&own.id, true));
            assert_eq!(again.used, by.is_none());
            let ended = world.close(&window).await;
            assert_eq!(ended.is_empty(), by.is_none(), "{by:?}: {ended:?}");
            assert_eq!(world.running().await.len(), ended.len() ^ 1);
        }
    }
}

/// Closing while its own R still starts waits for it and ends it; one that
/// is ending isn't taken by the project opened again at once.
#[tokio::test]
async fn closing_and_opening_at_once_never_mixes_two_kernels() {
    let Some((kernel, _)) = kernels().await.into_iter().next() else {
        return;
    };
    let world = World::new().await;
    let window = world.window().await;
    let (own, ended) = tokio::join!(world.own(&window, &kernel), async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        world.close(&window).await
    });
    assert_eq!(ended, [own.id]);
    assert!(world.running().await.is_empty());

    let window = world.window().await;
    let first = world.own(&window, &kernel).await;
    let next = world.window().await;
    let (ended, second) = tokio::join!(world.close(&window), world.own(&next, &kernel));
    // Whichever came first: one R, and never one that is on its way out.
    match ended.as_slice() {
        [] => assert_eq!(second.id, first.id),
        [ended] => assert!(*ended == first.id && second.id != first.id),
        more => panic!("{more:?}"),
    }
    let left = world.running().await;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].id, second.id);
}

/// A step's request, one of an explored table's, or none yet in R: closed,
/// each ends in seconds and leaves nothing behind.
#[tokio::test]
async fn closing_stops_what_its_window_ran() {
    if !common::daemon::have_kernel("ir").await {
        return;
    }
    for step in [Some(GuidedStepId::Quality), None] {
        let world = World::new().await;
        let hold = world.tables();
        let window = world.window().await;
        let own = world.own(&window, "ir").await;
        let load = |step| window.call::<QuickResult>(world.load(&own.id, step));
        load(None).await.unwrap();
        std::fs::write(&hold, "").unwrap();
        let started = Instant::now();
        let (answer, ended) = tokio::join!(load(step), async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            world.close(&window).await
        });
        let said = answer.unwrap_err().to_string();
        assert_eq!(said, "daemon error: This step was stopped.");
        assert_eq!(ended, std::slice::from_ref(&own.id));
        assert!(started.elapsed() < SOON, "{:?}", started.elapsed());
        assert!(load(step).await.is_err(), "sent after closing");
        let steps = Path::new(&world.project).join("steps.R");
        let steps = std::fs::read_to_string(steps).unwrap_or_default();
        assert_eq!(steps.matches("counts.csv").count(), 1, "{steps}");
    }
}

/// Stop All, from a window that didn't start the step: it ends in seconds
/// also when R lets the first interrupts pass, and Stop is heard meanwhile.
#[tokio::test]
async fn stop_all_stops_a_long_step_first() {
    if !common::daemon::have_kernel("ir").await {
        return;
    }
    let world = World::new().await;
    let hold = world.tables();
    let window = world.window().await;
    let own = world.own(&window, "ir").await;
    let load = |step| window.call::<QuickResult>(world.load(&own.id, step));
    load(None).await.unwrap();
    std::fs::write(&hold, "").unwrap();
    let other = world.daemon.client().await;
    let (answer, stopped) = tokio::join!(load(Some(GuidedStepId::Quality)), async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let runs: SessionRuns = other
            .call(Call::SessionRuns {
                session: own.id.clone(),
                limit: None,
            })
            .await
            .unwrap();
        assert!(runs.runs.last().unwrap().finished_ms.is_none());
        let started = Instant::now();
        let stopped: Value = other
            .call(Call::StopResources { force: false })
            .await
            .unwrap();
        assert!(started.elapsed() < SOON, "{:?}", started.elapsed());
        stopped
    });
    assert_eq!(
        answer.unwrap_err().to_string(),
        "daemon error: This step was stopped."
    );
    assert_eq!(stopped["stopped"], true, "{stopped}");
    assert!(world.running().await.is_empty());
}
