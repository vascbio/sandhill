//! Those who follow a device's runs hear of each project's, open or not
//! (phase 5 of `docs/design/done/guide-background-plan.md`): Recent, the
//! notifications and the device menu.

use sandhill_proto::{GUIDE_CARD_NEWS, STEP_RUN_NEWS, StepRunLeft, StepRunNews};

use super::*;

/// A connection that has no project open.
struct Follower {
    _client: Client,
    told: UnboundedReceiver<AppRequest>,
}

impl World {
    async fn follower(&self) -> (Follower, Vec<StepRunNews>) {
        let mut client = self.client().await;
        let told = client.take_requests().unwrap();
        let runs = client.call(Call::FollowStepRuns).await.unwrap();
        let follower = Follower {
            _client: client,
            told,
        };
        (follower, runs)
    }

    async fn seen(&self, client: &Client, run: &str) {
        let (project, run) = (self.project.clone(), run.to_owned());
        let seen = Call::SeenStepRun { project, run };
        client.call::<Value>(seen).await.unwrap();
    }
}

impl Follower {
    async fn next(&mut self) -> StepRunNews {
        loop {
            let told = tokio::time::timeout(SOON, self.told.recv()).await;
            let told = told.expect("there is news").expect("the daemon is there");
            if told.method != GUIDE_CARD_NEWS {
                assert_eq!(told.method, STEP_RUN_NEWS);
                return serde_json::from_value(told.params).unwrap();
            }
        }
    }

    async fn until(&mut self, it: impl Fn(&StepRunNews) -> bool) -> StepRunNews {
        loop {
            let news = self.next().await;
            if it(&news) {
                return news;
            }
        }
    }
}

fn left(news: &StepRunNews) -> (StepRunHow, StepRunLeft) {
    let end = news.end.as_ref().unwrap();
    assert_eq!((&end.why, &end.unwritten), (&None, &None));
    (end.how, end.left.unwrap())
}

/// The project closed while its step runs: whoever follows hears how it
/// ends and when its R or Python is gone, and doesn't keep the project open
/// by it. Who comes later finds the end until a window has shown it, and a
/// daemon that starts again tells the rest.
#[tokio::test]
async fn a_closed_projects_run_is_told_to_those_who_follow() {
    for mut world in worlds().await {
        let window = world.first().await;
        let (mut follower, before) = world.follower().await;
        assert!(before.is_empty());
        world.hold();
        let run = world.run_until_asked(&window).await;
        let news = follower.next().await;
        assert_eq!((&news.project, &news.run), (&world.project, &run.id));
        assert_eq!(
            (news.guide, news.language, news.step),
            (GuidedKind::SingleCell, Some(world.language), Some(STEP))
        );
        assert_eq!(news.session.as_ref(), Some(&run.session));
        assert!(news.words.starts_with("Finding marker genes") && news.end.is_none());
        assert!(world.close(window).await.is_empty());
        world.kill().await;
        world.restart();
        let (mut follower, runs) = world.follower().await;
        assert_eq!(runs.len(), 1);
        assert!(runs[0].run == run.id && runs[0].end.is_none());

        world.release();
        let end = follower.until(|news| news.end.is_some()).await;
        assert_eq!(left(&end), (StepRunHow::Finished, StepRunLeft::Result));
        // The last word comes once its session has ended.
        assert_eq!(follower.until(|news| news.end.is_some()).await.run, run.id);
        let client = world.client().await;
        let all: Vec<SessionInfo> = client.call(Call::ListSessions).await.unwrap();
        assert!(all.iter().all(|s| s.status == SessionStatus::Ended));

        let (mut later, runs) = world.follower().await;
        assert_eq!(left(&runs[0]), (StepRunHow::Finished, StepRunLeft::Result));
        world.opened_after().await;
        world.seen(&client, &run.id).await;
        for follower in [&mut follower, &mut later] {
            assert!(follower.until(|news| news.gone).await.run == run.id);
        }
        assert!(world.follower().await.1.is_empty());
    }
}

/// A changed choice puts the step out of date before it runs, and Stop
/// gives its older results back, with the steps after it and the report
/// (Juanjose, 2026-12-24, Q1812). It doesn't when an earlier step ran again
/// meanwhile.
#[tokio::test]
async fn stop_gives_back_what_a_changed_choice_took() {
    use GuidedStatus::{Done, OutOfDate, Warning};
    const REPORT: GuidedStepId = GuidedStepId::Report;
    for world in worlds().await {
        let root = Path::new(&world.project);
        let edit = |edit: &dyn Fn(&mut GuidedAnalysis)| {
            let mut analysis = guided::read(root).unwrap();
            edit(&mut analysis);
            guided::save(root, analysis).unwrap();
        };
        let statuses = || {
            let analysis = guided::read(root).unwrap();
            [STEP, GuidedStepId::Compare, REPORT]
                .map(|id| step_result::step(&analysis, id).unwrap().status)
        };
        let mut window = world.first().await;
        world.run(&window).await;
        assert_eq!(how(&window.ended().await), StepRunHow::Finished);
        edit(&|analysis| {
            for (id, status) in [(GuidedStepId::Compare, Warning), (REPORT, Done)] {
                step_result::step_mut(analysis, id).unwrap().status = status;
            }
        });
        let table = std::fs::read(root.join(TABLE)).unwrap();
        let made = world.record();

        world.hold();
        let (mut follower, _) = world.follower().await;
        for (ran_again, after, leaves) in [
            (false, [Done, Warning, Done], StepRunLeft::Earlier),
            (true, [OutOfDate; 3], StepRunLeft::Nothing),
        ] {
            edit(&|analysis| step_result::outdate_choices(analysis, STEP));
            assert_eq!(statuses(), [OutOfDate; 3]);
            let run = world.run_until_asked(&window).await;
            if ran_again {
                edit(&|analysis| step_result::outdate_after(analysis, GuidedStepId::Quality));
            }
            world.stop(&window.client, &run).await;
            assert_eq!(how(&window.ended().await), StepRunHow::Stopped);
            let news = follower.until(|news| news.end.is_some() && news.run == run.id);
            assert_eq!(left(&news.await), (StepRunHow::Stopped, leaves));
            assert_eq!(statuses(), after);
            assert_eq!(std::fs::read(root.join(TABLE)).unwrap(), table);
        }
        let now = world.record();
        assert_eq!((now.facts, now.requests), (made.facts, made.requests));
        assert_eq!(now.history.len(), made.history.len() + 2);
        world.release();
    }
}

/// A window shows each end at once, and starts the next: every one of them
/// is told, with what it left.
#[tokio::test]
async fn every_end_is_told_with_what_it_left() {
    for world in worlds().await {
        let mut window = world.first().await;
        let (mut follower, _) = world.follower().await;
        // The step's older result is out of date until the second run.
        for (run, how, leaves) in [
            (0, StepRunHow::Stopped, StepRunLeft::Nothing),
            (1, StepRunHow::Finished, StepRunLeft::Result),
            (2, StepRunHow::Stopped, StepRunLeft::Earlier),
            (3, StepRunHow::Failed, StepRunLeft::Earlier),
            (4, StepRunHow::KernelEnded, StepRunLeft::Earlier),
        ] {
            if how == StepRunHow::Failed {
                std::fs::write(world.path("fail"), "").unwrap();
            }
            if how != StepRunHow::Finished {
                world.hold();
            }
            let id = if how == StepRunHow::Finished {
                world.run(&window).await.id
            } else {
                world.run_until_asked(&window).await.id
            };
            match how {
                StepRunHow::Stopped => {
                    let stopping = world.current(&window.client).await.unwrap();
                    world.stop(&window.client, &stopping).await;
                }
                StepRunHow::KernelEnded => signal("-KILL", world.pid().await),
                StepRunHow::Failed => world.release(),
                _ => {}
            }
            assert_eq!(window.ended().await.id, id);
            world.seen(&window.client, &id).await;
            let end = follower.until(|news| news.end.is_some()).await;
            assert_eq!((end.run, end.gone), (id.clone(), false), "{run}");
            assert_eq!(
                end.end.map(|end| (end.how, end.left)),
                Some((how, Some(leaves))),
                "{run}"
            );
            assert!(follower.until(|news| news.gone).await.run == id);
            for file in ["hold", "fail"] {
                let _ = std::fs::remove_file(world.path(file));
            }
        }
    }
}
