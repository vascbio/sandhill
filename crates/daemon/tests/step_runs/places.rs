//! Which analysis a run belongs to (Juanjose, 2026-12-23,
//! `docs/design/done/guide-background-plan.md`): one folder is one analysis by
//! whichever path it was opened, a folder renamed or replaced isn't, and a
//! result that isn't kept says so. All of it is the daemon's own doing: one R
//! and Python.

use std::path::Path;

use sandhill_daemon::quick::{guided, step_result};
use sandhill_proto::{Call, GuidedStepId, ProjectInfo, SessionInfo, StepRunHow};
use serde_json::{Value, json};

use super::{
    Agent, FIRST, Rs, STEP, TABLE, World, analysis, how, left_of, takes, until, worlds_with,
};

impl World {
    /// The project by a link to the folder it is in, as `~/data` leads to a
    /// server's data disk.
    fn linked(&self) -> String {
        let link = self.path("Link");
        std::os::unix::fs::symlink(&self.root, &link).unwrap();
        let name = Path::new(&self.project).file_name().unwrap();
        link.join(name).to_string_lossy().into_owned()
    }

    /// The project's folder becomes `name`, as in Finder; where it was.
    pub(super) fn becomes(&mut self, name: &str) -> String {
        let new = self.path(name).to_string_lossy().into_owned();
        std::fs::rename(&self.project, &new).unwrap();
        std::mem::replace(&mut self.project, new)
    }

    pub(super) async fn trusts(&self) {
        let path = self.project.clone();
        let trust = Call::TrustFolder { path };
        self.client().await.call::<Value>(trust).await.unwrap();
    }

    /// Waits until R or Python with this process has ended.
    async fn ends(&self, pid: u32) {
        let pid = i32::try_from(pid).unwrap();
        // SAFETY: signal 0 only asks whether the process is there.
        until("the end of R", || unsafe { libc::kill(pid, 0) } != 0).await;
    }

    fn table(&self) -> Option<String> {
        std::fs::read_to_string(Path::new(&self.project).join(TABLE)).ok()
    }

    /// History's words for the runs whose results aren't in the project.
    fn unsaved(&self) -> Vec<String> {
        self.unsaved_of(STEP)
    }

    fn unsaved_of(&self, step: GuidedStepId) -> Vec<String> {
        let history = self.record_of(step).history;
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
    for mut world in worlds_with(Rs::One).await {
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
    for world in worlds_with(Rs::One).await {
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
    for mut world in worlds_with(Rs::One).await {
        let window = world.first().await;
        world.hold();
        let run = world.run_until_asked(&window).await;
        world.kill().await;
        let runs = world.path("state/step-runs");
        let file = runs.join(&run.id).join("run.json");
        let mut later: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        later["id"] = json!("later");
        // Nor did it know the analysis by a number.
        later.as_object_mut().unwrap().remove("number");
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

/// The folder renamed while the step runs with the project closed: at its
/// new name the analysis says that the result is lost, once, and its old
/// results are there; its R or Python has ended.
#[tokio::test]
async fn a_renamed_analysis_says_that_the_result_is_lost() {
    for end_first in [false, true] {
        for mut world in worlds_with(Rs::One).await {
            let mut window = world.first().await;
            world.run(&window).await;
            assert_eq!(how(&window.ended().await), StepRunHow::Finished);
            let kept = world.table();
            assert!(kept.is_some());
            world.hold();
            world.run_until_asked(&window).await;
            let r = world.pid().await;
            world.close(window).await;
            world.becomes("PBMC, donor 1");
            if end_first {
                // Over, and the daemon has started again, before anybody
                // looks.
                world.release();
                world.ends(r).await;
                world.kill().await;
                world.restart();
            }
            world.trusts().await;
            let client = world.client().await;
            let path = world.project.clone();
            let open = Call::OpenProject { path };
            client.call::<ProjectInfo>(open).await.unwrap();
            // The page reads the record next.
            let said = world.unsaved();
            assert_eq!(said.len(), 1);
            assert!(said[0].contains("renamed or moved"), "{said:?}");
            let told = world.current(&client).await.expect("the page is told");
            assert_eq!(how(&told), StepRunHow::Failed);
            assert!(
                told.end
                    .unwrap()
                    .error
                    .unwrap()
                    .contains("renamed or moved")
            );
            if !end_first {
                world.ends(r).await;
                world.release();
            }
            assert_eq!(world.table(), kept);
            let step = world.record();
            assert_eq!(step.status, sandhill_proto::GuidedStatus::Done);
            assert_eq!(step.history.len(), 2);
            assert!(!world.staged().exists());
            // And it runs here.
            let mut window = world.first().await;
            world.run(&window).await;
            assert_eq!(how(&window.ended().await), StepRunHow::Finished);
            assert_eq!(world.unsaved().len(), 1);
        }
    }
}

/// Renamed and back before anybody opened it by the other name: what R or
/// Python had made by then is put in place after all, though it has ended.
#[tokio::test]
async fn a_folder_that_gets_its_name_back_gets_the_result() {
    for mut world in worlds_with(Rs::One).await {
        let window = world.first().await;
        world.hold();
        let run = world.run_until_asked(&window).await;
        let r = world.pid().await;
        world.close(window).await;
        // The step ends while no daemon is there to hear it.
        world.kill().await;
        world.release();
        let answers = world.path("state/step-runs").join(&run.id);
        until("the answer", || {
            let mut files = std::fs::read_dir(&answers).into_iter().flatten().flatten();
            files.any(|file| {
                let name = file.file_name().to_string_lossy().into_owned();
                name.starts_with("answer-") && name.ends_with(".json")
            })
        })
        .await;
        let old = world.becomes("elsewhere");
        world.restart();
        world.ends(r).await;
        std::fs::rename(&world.project, &old).unwrap();
        world.project = old;
        assert_eq!(how(&world.opened_after().await), StepRunHow::Finished);
        world.has(&[false]);
        assert_eq!(world.unsaved(), Vec::<String>::new());
    }
}

/// The analysis deleted while its step runs, and one made anew under its
/// name: the old one's result and R or Python don't come to it.
#[tokio::test]
async fn a_new_analysis_under_the_old_name_gets_nothing_of_it() {
    for opened_at_once in [false, true] {
        for mut world in worlds_with(Rs::One).await {
            let window = world.first().await;
            let old = window.session.clone();
            world.hold();
            world.run_until_asked(&window).await;
            let r = world.pid().await;
            world.close(window).await;
            let name = world.becomes("in the Trash");
            assert_eq!(analysis(&world.root, world.language), name);
            world.project = name;
            let new = std::fs::read_to_string(world.path("PBMC/.sandhill/analysis.json")).unwrap();
            if !opened_at_once {
                // Nobody has turned to it, and the step's end finds it.
                world.ends(r).await;
            }
            let client = world.client().await;
            assert!(world.current(&client).await.is_none());
            world.ends(r).await;
            world.release();
            let mut window = world.first().await;
            assert_ne!(window.session, old);
            assert!(world.current(&client).await.is_none());
            let now = std::fs::read_to_string(world.path("PBMC/.sandhill/analysis.json")).unwrap();
            assert_eq!(now, new);
            assert_eq!(world.table(), None);
            world.run(&window).await;
            assert_eq!(how(&window.ended().await), StepRunHow::Finished);
            world.has(&[false]);
        }
    }
}

/// A copy of the project (Finder's Duplicate) made while the step runs is
/// an analysis of its own: the result goes to the one that ran it.
#[tokio::test]
async fn a_copy_of_the_project_is_another() {
    for mut world in worlds_with(Rs::One).await {
        let mut window = world.first().await;
        world.hold();
        let run = world.run_until_asked(&window).await;
        let copy = world.path("PBMC copy").to_string_lossy().into_owned();
        let copied = std::process::Command::new("/bin/cp")
            .args(["-R", &world.project, &copy])
            .status();
        assert!(copied.unwrap().success());
        let first = std::mem::replace(&mut world.project, copy);
        world.trusts().await;
        let other = world.window().await;
        assert_ne!(other.session, window.session);
        assert!(world.current(&other.client).await.is_none());
        world.release();
        let ended = window.ended().await;
        assert_eq!((how(&ended), ended.id), (StepRunHow::Finished, run.id));
        world.has(&[]);
        assert_eq!(world.table(), None);
        world.project = first;
        world.has(&[false]);
    }
}

/// An agent's card, "Clusters, then Marker genes", goes with its analysis:
/// the agent is told, and the one that has the folder now is offered
/// nothing.
#[tokio::test]
async fn a_card_goes_with_its_analysis() {
    for renamed in [false, true] {
        for mut world in worlds_with(Rs::One).await {
            let window = world.first().await;
            let agent = Agent::new(&world).await;
            let card = agent.approve(&world, &window).await.unwrap();
            assert!(takes(&world, &window, &card).await);
            world.hold();
            agent.starts(&world, &window).await;
            until("the request", || world.asked() == 1).await;
            world.close(window).await;
            let name = world.becomes("PBMC, donor 1");
            if !renamed {
                analysis(&world.root, world.language);
                world.project = name;
            }
            world.trusts().await;
            let client = world.client().await;
            assert!(left_of(&world, &client).await.is_none());
            until("the agent's answer", || {
                agent
                    .told()
                    .last()
                    .is_some_and(|told| told["status"] == "stopped")
            })
            .await;
            let told = agent.told();
            let why = told.last().unwrap()["problem"].as_str().unwrap().to_owned();
            let what = if renamed {
                "renamed or moved"
            } else {
                "was deleted"
            };
            assert!(why.contains(what), "{why}");
            world.release();
            assert_eq!(world.unsaved_of(FIRST).len(), usize::from(renamed));
        }
    }
}
