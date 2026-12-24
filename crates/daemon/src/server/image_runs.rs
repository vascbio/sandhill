//! Immunofluorescence's steps as those who follow the device's runs hear of
//! them (phase 5 of `docs/design/done/guide-background-plan.md`). They are jobs
//! of their own, which go on without a window and write their results
//! themselves: only what is said of them is kept here, while this daemon
//! runs.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sandhill_proto::{
    GuidedKind, GuidedStepId, StepRunEnded, StepRunHow, StepRunKind, StepRunNews, TerminalExit,
    TerminalInfo,
};

use super::Daemon;
use crate::quick::images::Work;
use crate::quick::step_run::{Told, told_by_the_record};
use crate::server::blocking;

/// How often a running job is looked at.
const LOOK: Duration = Duration::from_millis(500);

/// By project: the job going on, or the last one until its project opens.
#[derive(Default)]
pub(crate) struct ImageRuns(Mutex<HashMap<String, ImageRun>>);

#[derive(Clone)]
struct ImageRun {
    project: String,
    terminal: String,
    step: GuidedStepId,
    started_ms: i64,
    /// The analyst has pressed Stop.
    stopped: bool,
    end: Option<(TerminalExit, Option<Told>)>,
}

impl ImageRun {
    fn news(&self) -> StepRunNews {
        let since = |ms: i64| (crate::journal::now_ms() - ms).max(0) as u64;
        StepRunNews {
            project: self.project.clone(),
            run: self.terminal.clone(),
            session: None,
            guide: GuidedKind::Immunofluorescence,
            language: None,
            step: Some(self.step),
            kind: StepRunKind::Step,
            started_ms: self.started_ms,
            // As their pages say while they run.
            words: match self.step {
                GuidedStepId::ImageQuality => "Checking the images…",
                GuidedStepId::FindCells => "Finding cells…",
                _ => "Comparing the groups…",
            }
            .into(),
            elapsed_ms: since(self.started_ms),
            end: self.end.as_ref().map(|(exit, told)| StepRunEnded {
                how: self.how(exit),
                took_ms: (exit.ended_ms - self.started_ms).max(0) as u64,
                ago_ms: since(exit.ended_ms),
                left: told.as_ref().map(|told| told.left),
                why: told.as_ref().and_then(|told| told.why.clone()),
                unwritten: None,
            }),
            gone: false,
        }
    }

    fn how(&self, exit: &TerminalExit) -> StepRunHow {
        match exit.code {
            Some(0) => StepRunHow::Finished,
            _ if self.stopped => StepRunHow::Stopped,
            _ => StepRunHow::Failed,
        }
    }
}

impl Daemon {
    /// A job of `step` has started in `project`.
    pub(super) fn image_run_begins(
        self: &Arc<Self>,
        project: &str,
        step: GuidedStepId,
        job: &TerminalInfo,
    ) {
        let run = ImageRun {
            project: project.to_owned(),
            terminal: job.id.clone(),
            step,
            started_ms: job.started_ms,
            stopped: false,
            end: None,
        };
        let news = run.news();
        let mut runs = self.image_runs.0.lock().unwrap();
        runs.insert(project.to_owned(), run);
        drop(runs);
        self.send_news(&news);
        self.follow_image_run(project.to_owned(), job.id.clone());
    }

    /// The jobs that an earlier daemon left running.
    pub(super) fn resume_image_runs(self: &Arc<Self>) {
        for job in self.terminals.list() {
            if let Some(step) = Work::run_titled(&job.title).filter(|_| job.running)
                && let Some(project) = &job.project
            {
                self.image_run_begins(project, step, &job);
            }
        }
    }

    pub(super) fn image_run_news(&self) -> Vec<StepRunNews> {
        let runs = self.image_runs.0.lock().unwrap();
        runs.values().map(ImageRun::news).collect()
    }

    /// Whether a job of a step runs in `project`.
    pub(super) fn image_run_going(&self, project: &str) -> bool {
        let runs = self.image_runs.0.lock().unwrap();
        runs.get(project).is_some_and(|run| run.end.is_none())
    }

    /// The analyst stops this job, if it is a step's.
    pub(crate) fn image_run_stops(&self, terminal: &str) {
        let mut runs = self.image_runs.0.lock().unwrap();
        if let Some(run) = runs.values_mut().find(|run| run.terminal == terminal) {
            run.stopped = true;
        }
    }

    /// A window has `project` open, whose page shows how its job ended.
    pub(super) fn image_run_seen(&self, project: &str) {
        let mut runs = self.image_runs.0.lock().unwrap();
        let ended = runs.get(project).is_some_and(|run| run.end.is_some());
        let run = ended.then(|| runs.remove(project)).flatten();
        drop(runs);
        if let Some(run) = run {
            let news = run.news();
            self.send_news(&StepRunNews { gone: true, ..news });
        }
    }

    fn follow_image_run(self: &Arc<Self>, project: String, terminal: String) {
        // Not kept alive by it: a daemon that has ended follows nothing.
        let daemon = Arc::downgrade(self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(LOOK).await;
                let Some(daemon) = daemon.upgrade() else {
                    return;
                };
                match daemon.terminals.info(&terminal) {
                    Ok(info) if info.running => {}
                    Ok(TerminalInfo {
                        exit: Some(exit), ..
                    }) => return daemon.image_run_ended(&project, &terminal, exit).await,
                    // Removed from the list, or gone with no word of how.
                    _ => return daemon.image_run_lost(&project, &terminal),
                }
            }
        });
    }

    async fn image_run_ended(&self, project: &str, terminal: &str, exit: TerminalExit) {
        let ours = |run: &&mut ImageRun| run.terminal == terminal;
        let run = {
            let runs = self.image_runs.0.lock().unwrap();
            runs.get(project)
                .filter(|run| run.terminal == terminal)
                .cloned()
        };
        let Some(run) = run else {
            return;
        };
        let (root, step) = (project.to_owned(), run.step);
        let finished = run.how(&exit) == StepRunHow::Finished;
        let told = blocking(move || Ok(told_by_the_record(&root, step, finished))).await;
        let news = {
            let mut runs = self.image_runs.0.lock().unwrap();
            let Some(run) = runs.get_mut(project).filter(ours) else {
                return;
            };
            run.end = Some((exit, told.ok().flatten()));
            run.news()
        };
        self.send_news(&news);
        if self.windows.open(project) {
            self.image_run_seen(project);
        }
    }

    fn image_run_lost(&self, project: &str, terminal: &str) {
        let mut runs = self.image_runs.0.lock().unwrap();
        let ours = runs
            .get(project)
            .is_some_and(|run| run.terminal == terminal);
        let run = ours.then(|| runs.remove(project)).flatten();
        drop(runs);
        if let Some(run) = run {
            let news = run.news();
            self.send_news(&StepRunNews { gone: true, ..news });
        }
    }
}
