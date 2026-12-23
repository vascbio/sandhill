//! Which analysis a run belongs to (Juanjose, 2026-12-23,
//! `docs/design/guide-background-plan.md`): one folder is one analysis by
//! whichever path it was opened, and a result that isn't kept says so.

use std::path::Path;

use sandhill_daemon::quick::{guided, step_result};
use sandhill_proto::{Call, ProjectInfo, SessionInfo, StepRunHow};
use serde_json::{Value, json};

use super::{STEP, World, how, worlds};

impl World {
    /// The project by a link to the folder it is in, as `~/data` leads to a
    /// server's data disk.
    fn linked(&self) -> String {
        let link = self.path("Link");
        std::os::unix::fs::symlink(&self.root, &link).unwrap();
        let name = Path::new(&self.project).file_name().unwrap();
        link.join(name).to_string_lossy().into_owned()
    }

    /// History's words for the runs whose results aren't in the project.
    fn unsaved(&self) -> Vec<String> {
        let history = self.record().history;
        history
            .into_iter()
            .filter_map(|line| line.unsaved)
            .collect()
    }
}

/// Opened by a link while its step runs: the same analysis, run and R, and
/// no second run at once.
#[tokio::test]
async fn an_analysis_opened_by_two_paths_is_one() {
    for mut world in worlds().await {
        let mut window = world.first().await;
        world.hold();
        let run = world.run_until_asked(&window).await;
        let linked = world.linked();
        let second = world.client().await;
        let open = Call::OpenProject {
            path: linked.clone(),
        };
        let opened: ProjectInfo = second.call(open).await.unwrap();
        assert_eq!(opened.path, world.project);
        assert!(opened.trusted);
        let recent: Vec<ProjectInfo> = second.call(Call::ListRecentProjects).await.unwrap();
        assert_eq!(recent.len(), 1, "{recent:?}");

        let direct = std::mem::replace(&mut world.project, linked);
        assert_eq!(world.current(&second).await.unwrap().id, run.id);
        let other = world.window().await;
        assert_eq!(other.session, window.session, "one R for both");
        let refused = world.try_run(&other).await.unwrap_err().to_string();
        assert!(refused.contains("A step is running"), "{refused}");
        world.release();
        assert_eq!(how(&window.ended().await), StepRunHow::Finished);
        assert_eq!(world.asked(), 1);
        world.has(&[false]);

        // Closed in the one, it is open in the other still.
        world.project = direct;
        assert!(world.close(window).await.is_empty());
        let all: Vec<SessionInfo> = second.call(Call::ListSessions).await.unwrap();
        assert!(
            all.iter()
                .any(|s| s.id == other.session && s.ended_ms.is_none())
        );
    }
}

/// The step has run again meanwhile, under an older Sandhill or on another
/// device: that result stays, and this run's says on the page and in
/// History that it isn't kept.
#[tokio::test]
async fn a_result_that_gives_way_says_so() {
    for world in worlds().await {
        let mut window = world.first().await;
        world.hold();
        world.run_until_asked(&window).await;
        let root = Path::new(&world.project);
        let mut analysis = guided::read(root).unwrap();
        let line = step_result::Line {
            at_ms: 1_700_000_000_000,
            took_ms: 5,
            ..Default::default()
        };
        step_result::ran(&mut analysis, STEP, line);
        step_result::step_mut(&mut analysis, STEP).unwrap().sentence =
            Some("The newer one.".into());
        guided::save(root, analysis).unwrap();
        world.release();
        let ended = window.ended().await;
        assert_eq!(how(&ended), StepRunHow::Failed);
        let why = ended.end.unwrap().error.unwrap();
        assert!(
            why.contains("result of this run was not saved: the step had run again"),
            "{why}"
        );
        let step = world.record();
        assert_eq!(step.sentence.as_deref(), Some("The newer one."));
        assert_eq!(step.history.len(), 2);
        assert_eq!(world.unsaved().len(), 1);
        assert!(!world.staged().exists());
    }
}

/// An older daemon had let two runs go on at once, by two paths: the later
/// one counts, and the other says in History that it doesn't.
#[tokio::test]
async fn two_runs_that_an_older_daemon_left_become_one() {
    for mut world in worlds().await {
        let window = world.first().await;
        world.hold();
        let run = world.run_until_asked(&window).await;
        world.kill().await;
        let runs = world.path("state/step-runs");
        let file = runs.join(&run.id).join("run.json");
        let mut later: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        later["id"] = json!("later");
        later["project"] = json!(world.linked());
        later["started_ms"] = json!(later["started_ms"].as_i64().unwrap() + 1);
        std::fs::create_dir(runs.join("later")).unwrap();
        std::fs::write(runs.join("later/run.json"), later.to_string()).unwrap();
        world.release();
        world.restart();
        assert_eq!(world.opened_after().await.id, "later");
        assert!(!runs.join(&run.id).exists());
        let said = world.unsaved();
        assert_eq!(said.len(), 1);
        assert!(said[0].contains("open by two paths"), "{said:?}");
    }
}
