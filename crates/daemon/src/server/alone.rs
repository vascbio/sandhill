//! The steps of an approved card that begin without a window
//! (`docs/design/done/guide-background-plan.md`, section 7). Run on the card
//! approved them, and settled what each asks for (`GuideStepPlan`): with the
//! project closed the daemon starts them, as a window would, in the same R
//! or Python. A step with no plan waits for a window, and so does one whose
//! choices in the record are others by then, and no window said so.

use anyhow::ensure;
use sandhill_proto::{GuideStepPlan, GuideStepWork, GuidedStepId, SessionInfo, StepRunStart};

use super::step_runs::NO_WINDOW;
use super::*;
use crate::quick::approved::STOPPED;
use crate::quick::asked;
use crate::quick::images::Work;
use crate::quick::step_kept::two_parts;

/// The project, the card's id and what its next step asks for.
type Next = (String, String, GuideStepPlan);

impl Daemon {
    /// From here on this daemon begins what goes on alone, as it comes.
    pub(super) fn steps_go_on(self: &Arc<Self>) {
        // Not kept alive by it: a daemon that has ended starts nothing.
        let daemon = Arc::downgrade(self);
        let goes_on = self.approvals.goes_on.clone();
        tokio::spawn(async move {
            loop {
                goes_on.notified().await;
                let Some(daemon) = daemon.upgrade() else {
                    return;
                };
                for next in daemon.taken_alone().await {
                    let daemon = daemon.clone();
                    tokio::spawn(async move { daemon.step_alone(next).await });
                }
            }
        });
    }

    /// The steps that begin now, which no window can take from here on.
    async fn taken_alone(&self) -> Vec<Next> {
        let mut cards = self.approvals.cards.lock().await;
        if self.approvals.left.load(Ordering::Acquire) {
            return Vec::new();
        }
        let next = cards.approved.iter_mut().filter_map(|(project, held)| {
            if held.window.is_some() || self.windows.open(project) {
                return None;
            }
            let plan = held.card.plan()?;
            held.window = Some(NO_WINDOW);
            Some((project.clone(), held.card.id.clone(), plan))
        });
        next.collect()
    }

    /// Whether the project's approved card goes on without a window now.
    pub(super) async fn goes_alone(&self, project: &str) -> bool {
        let cards = self.approvals.cards.lock().await;
        let held = cards.approved.get(project);
        held.is_some_and(|held| held.card.plan().is_some())
    }

    /// The analyst stopped everything: nothing begins by itself after it.
    pub(crate) async fn stop_what_goes_alone(&self) {
        let projects: Vec<String> = {
            let cards = self.approvals.cards.lock().await;
            let goes = cards
                .approved
                .iter()
                .filter(|(_, held)| held.card.plan().is_some());
            goes.map(|(project, _)| project.clone()).collect()
        };
        for project in projects {
            self.change_approved(&project, |held| {
                if held.card.plan().is_some() {
                    held.card.ended(Err(STOPPED.into()));
                }
            })
            .await;
        }
    }

    async fn step_alone(self: &Arc<Self>, (project, card, plan): Next) {
        // Like a window's call to start it: not while everything is stopped
        // or this daemon ends. The next daemon finds the card as it is.
        let _gate = self.lifecycle_gate.read().await;
        if self.maintenance.load(Ordering::Acquire) || self.stopping.load(Ordering::Acquire) {
            return;
        }
        let step = plan.step;
        let begun = self.begin_alone(&project, &card, plan).await;
        if matches!(begun, Ok(true)) {
            return;
        }
        self.change_approved(&project, |held| {
            let ours = held.card.id == card && held.window == Some(NO_WINDOW);
            if !ours || held.card.next() != Some(step) {
                return;
            }
            match begun {
                Err(why) => held.card.ended(Err(format!("{why:#}"))),
                Ok(_) => {
                    held.card.waits_for_a_window();
                    held.window = None;
                }
            }
        })
        .await;
        // The step before it left its R or Python to this one.
        if let Err(err) = self.end_unused(&project, &HashSet::new()).await {
            tracing::warn!("cannot end the sessions of {project}: {err:#}");
        }
    }

    /// Whether the step has begun; `false` when it needs a window after all.
    async fn begin_alone(
        self: &Arc<Self>,
        project: &str,
        card: &str,
        plan: GuideStepPlan,
    ) -> Result<bool> {
        self.trusted(vec![PathBuf::from(project)], "run a step")
            .await?;
        self.settle_place(project).await;
        let root = PathBuf::from(project);
        let (analysis, now) = blocking(move || asked::holds(&root)).await?;
        let (author, changes, other_choices) = {
            let cards = self.approvals.cards.lock().await;
            let held = cards.approved.get(project);
            let held = held.filter(|held| held.card.id == card);
            let card = &held.context("The card is over.")?.card;
            (
                card.author().clone(),
                card.changes_of(plan.step),
                // Find the cells reads the images as the step before it left
                // them, which counts as a change of theirs.
                card.other_choices(&now)
                    && (card.is_first(plan.step) || plan.step != GuidedStepId::FindCells),
            )
        };
        if let Some(problem) = analysis.agent_problem(plan.step) {
            bail!(problem);
        }
        if other_choices {
            return Ok(false);
        }
        match plan.work {
            GuideStepWork::FindCells {
                settings,
                allow_scheduler_node,
            } => {
                let revision = analysis.imaging.map_or(0, |images| images.revision);
                let work = Work::Find(revision, *settings, false, false);
                let agent = Some((author, NO_WINDOW));
                self.image_work(project, work, allow_scheduler_node, agent)
                    .await?;
            }
            GuideStepWork::Run { kernel, run } => {
                let card = two_parts(analysis.kind, plan.step);
                let run = StepRunStart {
                    step: Some(plan.step),
                    author: Some(author),
                    changes,
                    ..*run
                };
                let name = analysis.language.label();
                self.run_alone(project, kernel, run, card, name).await?;
            }
        }
        Ok(true)
    }

    /// Starts `run` in the R or Python that the step before it ran in, or in
    /// `kernel`, as a window would start it.
    async fn run_alone(
        self: &Arc<Self>,
        project: &str,
        kernel: Option<String>,
        mut run: StepRunStart,
        with_card: bool,
        name: &str,
    ) -> Result<()> {
        let turn = self.guide_sessions.turn(project);
        let _turn = turn.lock().await;
        let known = self.session_info(&run.session).ok();
        let kernel = known.map(|session| session.kernel).or(kernel);
        let kernel =
            kernel.with_context(|| format!("Sandhill found no {name} to run this step in."))?;
        let session = self.guides_own(project, kernel).await;
        let session = session.with_context(|| format!("{name} didn’t start"))?;
        let session: SessionInfo = serde_json::from_value(session)?;
        run.session = session.id;
        run.card = None;
        if with_card {
            // With the tables of the steps before it.
            let root = PathBuf::from(project);
            let card = blocking(move || crate::quick::folder::card(&root)).await?;
            run.card = Some(Box::new(card));
        }
        let started = self
            .starts_step_run(project.to_owned(), run, NO_WINDOW)
            .await?;
        ensure!(
            started.run.is_some(),
            "The Guide needs its input files before it can run."
        );
        Ok(())
    }
}
