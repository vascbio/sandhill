//! An agent's approved card while its steps run (`quick::approved`,
//! `docs/design/done/guide-background-plan.md`, section 7): which run or job
//! each step is, which window may start the next one, and the answer to the
//! agent, which this alone gives.

use anyhow::ensure;
use sandhill_proto::{GUIDE_APPROVED, GuideAuthor, GuideHolds, GuidedStepId, StepRun, StepRunHow};

use super::places::strayed;
use super::step_runs::NO_WINDOW;
use super::*;
use crate::quick::approved::{
    Approved, By, CLOSED, Chosen, Job, SESSION_ENDED, STOPPED, Tell, finished,
};
use crate::quick::asked::Asked;
use crate::quick::step_run::MOVED;
use crate::quick::{guided, step_result};
use crate::terminal::late;

/// How often a job is looked at.
const LOOK: std::time::Duration = std::time::Duration::from_millis(300);
/// How much of its log a failed job's answer has.
const LINES: usize = 6;

/// A step with an agent's name has one way to begin: Juanjose's Run on its
/// card in the window (2026-12-11, Q1324).
const NOT_APPROVED: &str =
    "Nobody pressed Run on this request’s card in the Guide, so the step didn’t start.";

/// The same on an agent's own connection, which may begin nothing whoever it
/// says it is (Juanjose, 2026-12-25). It may be an agent that has none of
/// Sandhill's tools, and a step that they don't offer.
const AGENTS_OWN: &str = "An agent can’t press Run or start a Guide step itself, so nothing \
                          started. Ask with the guide_run tool: the step starts when the analyst \
                          presses Run on its card. Without that tool, ask the analyst to run the \
                          step in the Guide.";

/// Clean Up took the history that the cards are part of.
const CLEANED: &str = "The analyst cleared Sandhill’s history on this device with Clean Up, and \
                       this request with it. Nothing more of it runs.";

pub(super) const TAKEN: &str = "The Guide already has a run or a Run card waiting.";

/// The agent that a step begins for, and the connection that begins it.
pub(super) type For<'a> = (&'a GuideAuthor, u64);

#[derive(Default)]
pub(crate) struct Approvals {
    /// By project. One lock, so that what follows from a change is told in
    /// the order in which it happened.
    pub(super) cards: tokio::sync::Mutex<Cards>,
    /// This daemon has let go of them: the next one goes on from the disk.
    pub(super) left: AtomicBool,
    /// A step may begin without a window (`server/alone.rs`).
    pub(super) goes_on: Arc<tokio::sync::Notify>,
}

/// A project has one of each at most: an agent asks for more once the
/// approved card has run out.
#[derive(Default)]
pub(super) struct Cards {
    pub approved: HashMap<String, Held>,
    /// Those that wait for the analyst (`server/asked.rs`).
    pub asked: HashMap<String, Asked>,
}

pub(super) struct Held {
    pub card: Approved,
    /// The connection of the window that may start the next step, or
    /// started the one that runs; [`NO_WINDOW`] when it is this daemon.
    pub window: Option<u64>,
}

impl Held {
    /// Whether `step` may begin now.
    fn lets(&self, step: GuidedStepId, (author, connection): For<'_>) -> bool {
        self.window == Some(connection)
            && self.card.next() == Some(step)
            && self.card.author() == author
    }
}

impl Approvals {
    pub fn leave(&self) {
        self.left.store(true, Ordering::Release);
    }
}

impl Drop for Approvals {
    fn drop(&mut self) {
        // Whoever waits for a step to begin ends with this daemon.
        self.goes_on.notify_one();
    }
}

impl Daemon {
    /// Their files are gone (Clean Up). Their agents are told, where the
    /// conversation is still there.
    pub(crate) async fn clear_cards(&self) {
        self.clear_asked(CLEANED).await;
        self.end_what_waits(CLEANED).await;
        self.forget_not_begun(|_, _| true);
    }

    /// Nothing more of the approved cards begins, for `why`. A step that
    /// runs has its own end.
    pub(super) async fn end_what_waits(&self, why: &str) {
        let projects: Vec<String> = {
            let cards = self.approvals.cards.lock().await;
            cards.approved.keys().cloned().collect()
        };
        for project in projects {
            self.change_approved(&project, |held| {
                if held.card.next().is_some() {
                    held.card.ended(Err(why.into()));
                }
            })
            .await;
        }
    }

    async fn approved_state(&self, project: &str) -> Option<sandhill_proto::GuideApproved> {
        let cards = self.approvals.cards.lock().await;
        cards.approved.get(project).map(|held| held.card.state())
    }

    pub(super) async fn approved_guide_run(&self, project: &str) -> Result<Value> {
        let project = projects::normalize(project)?;
        self.settle_place(&project).await;
        Ok(serde_json::to_value(self.approved_state(&project).await)?)
    }

    pub(super) async fn take_approved_step(
        &self,
        project: &str,
        approved: &str,
        step: GuidedStepId,
        connection: u64,
    ) -> Result<Value> {
        let project = projects::normalize(project)?;
        self.settle_place(&project).await;
        let mut cards = self.approvals.cards.lock().await;
        let theirs = self.windows.decides(connection, &project);
        let held = cards.approved.get_mut(&project).filter(|held| {
            theirs
                && held.card.id == approved
                && held.card.next() == Some(step)
                && held.window.is_none_or(|window| window == connection)
        });
        let taken = held.is_some();
        if let Some(held) = held {
            held.window = Some(connection);
        }
        Ok(json!(taken))
    }

    /// The analyst has made other choices for the steps left, in the window
    /// on `connection`. The project's other windows put them on their pages:
    /// whoever starts the next step does it with the last ones.
    pub(super) async fn approved_choices(
        &self,
        project: &str,
        approved: &str,
        (chosen, holds): (Chosen, GuideHolds),
        connection: u64,
    ) -> Result<Value> {
        let project = projects::normalize(project)?;
        let theirs = self.windows.decides(connection, &project);
        let mut number = None;
        self.change_approved(&project, |held| {
            if theirs && held.card.id == approved && !held.card.ran_out() {
                number = Some(held.card.choose(chosen, holds));
            }
        })
        .await;
        Ok(json!(number))
    }

    /// The window on `connection` says that the next step can't begin, or
    /// isn't to: it took it, or no window has.
    pub(super) async fn approved_step_over(
        &self,
        project: &str,
        approved: &str,
        step: GuidedStepId,
        why: Option<String>,
        connection: u64,
    ) -> Result<Value> {
        let project = projects::normalize(project)?;
        let how = match why {
            Some(why) => Err(why),
            None => self.step_result(&project, step).await,
        };
        let theirs = self.windows.decides(connection, &project);
        self.change_approved(&project, |held| {
            let next = held.card.by().is_none() && held.card.next() == Some(step);
            let free = held.window.is_none_or(|window| window == connection);
            if theirs && next && free && held.card.id == approved && how.is_err() {
                held.card.ended(how);
            }
        })
        .await;
        Ok(Value::Null)
    }

    /// The cards of analyses that aren't at their paths any more, now that
    /// the one at `project` is turned to (`places::strayed`).
    pub(super) async fn settle_cards(&self, project: &str, now: Option<&str>) {
        let strayed: Vec<_> = {
            let cards = self.approvals.cards.lock().await;
            let why = |(at, held): (&String, &Held)| {
                if held.card.ran_out() {
                    return None;
                }
                let why = strayed(at, held.card.number.as_deref(), project, now)?;
                Some((at.clone(), why))
            };
            cards.approved.iter().filter_map(why).collect()
        };
        for (at, why) in strayed {
            let what = gone_from(why);
            self.change_approved(&at, |held| {
                held.card.ended(Err(format!(
                    "{what}. A step that was still running has no result, and nothing more of \
                     this request runs."
                )));
            })
            .await;
        }
        self.settle_asked(project, now).await;
    }

    /// Refuses Run on a card and the start of a step on an agent's own
    /// connection, in its name or in nobody's, which would pass for the
    /// analyst's: every call that a step's Run sends, or what goes on with
    /// a step that stopped. A Guide's own code is one also when the request
    /// names no step; in Explore a Table it stays as free as the Console.
    pub(super) fn not_an_agents(&self, call: &Call, connection: u64) -> Result<()> {
        if !self.windows.is_agents(connection) {
            return Ok(());
        }
        let guide = |project: &str| {
            projects::normalize(project).is_ok_and(|root| {
                Path::new(&root)
                    .join(sandhill_proto::GUIDED_RECORD)
                    .exists()
            })
        };
        let starts = match call {
            Call::QuickRun {
                guided_step,
                project,
                ..
            } => guided_step.is_some() || guide(project),
            _ => Self::begins_or_approves(call),
        };
        ensure!(!starts, AGENTS_OWN);
        Ok(())
    }

    fn begins_or_approves(call: &Call) -> bool {
        matches!(
            call,
            Call::ApproveGuideRun { .. }
                | Call::StartStepRun { .. }
                | Call::CheckImages { .. }
                | Call::FindImageCells { .. }
                | Call::TryOtherImageFields { .. }
                | Call::MeasureImageAreas { .. }
                | Call::CompareImageGroups { .. }
                | Call::ReportImageCells { .. }
                | Call::ReportImagePaper { .. }
                | Call::GuidedReport { .. }
                | Call::StartReads { .. }
                | Call::ContinueReads { .. }
                | Call::ResolveReadsCheck { .. }
                | Call::StartReadsCompare { .. }
                | Call::StartPipeline { .. }
                | Call::ContinuePipeline { .. }
                | Call::ContinuePipelineWithoutGroupTracks { .. }
                | Call::ContinuePipelineWithFragmentLength { .. }
                | Call::FindPeaksBySampleSize { .. }
        )
    }

    /// Refuses a start with an agent's name that no approved card lets
    /// through: before anything of it is made ready.
    pub(super) async fn approved_for(
        &self,
        project: &str,
        step: Option<GuidedStepId>,
        agent: Option<For<'_>>,
    ) -> Result<()> {
        if let Some(agent) = agent {
            let cards = self.approvals.cards.lock().await;
            let held = cards.approved.get(project).zip(step);
            let lets = held.is_some_and(|(held, step)| held.lets(step, agent));
            ensure!(lets, NOT_APPROVED);
        }
        Ok(())
    }

    /// `step` is about to begin as `by`. For an agent it is the approved
    /// card's next one, taken on that connection; anything else is refused,
    /// and then nothing begins. Without one the analyst runs it by hand, and
    /// what still waited doesn't follow it: the Guide isn't what the card
    /// was approved for any more.
    pub(super) async fn approved_step_begins(
        &self,
        project: &str,
        step: GuidedStepId,
        agent: Option<For<'_>>,
        by: By,
    ) -> Result<()> {
        let mut begins = agent.is_none();
        self.change_approved(project, |held| match agent {
            Some(agent) if held.lets(step, agent) => {
                held.card.begins(by);
                begins = true;
            }
            None if held.card.next().is_some() => held.card.ended(Err(format!(
                "The analyst ran {} by hand before this request went on, so its other steps \
                 were left out.",
                held.card.name(step)
            ))),
            _ => {}
        })
        .await;
        ensure!(begins, NOT_APPROVED);
        self.forget_not_begun(|at, told| at == project && told.step == step);
        Ok(())
    }

    /// It didn't begin after all.
    pub(super) async fn approved_step_put_back(&self, project: &str, by: &By) {
        self.change_approved(project, |held| {
            if held.card.by() == Some(by) {
                held.card.put_back();
            }
        })
        .await;
    }

    async fn approved_step_ended(
        &self,
        project: &str,
        ours: impl Fn(&By) -> bool,
        how: std::result::Result<Value, String>,
    ) {
        self.change_approved(project, |held| {
            if held.card.by().is_some_and(ours) {
                held.card.ended(how);
            }
        })
        .await;
    }

    /// The run that the daemon carried has ended, or can't be written down
    /// now.
    pub(super) async fn approved_run_ended(&self, project: &str, run: &StepRun) {
        let (Some(step), Some(end)) = (run.step, &run.end) else {
            return;
        };
        let name = {
            let cards = self.approvals.cards.lock().await;
            cards.approved.get(project).map(|held| held.card.name(step))
        };
        let Some(name) = name else {
            return;
        };
        let how = match (&end.unwritten, end.how) {
            (Some(why), _) => Err(format!(
                "{name} ended, but its result isn't saved yet: {why} Sandhill tries again when \
                 the project is opened."
            )),
            (None, StepRunHow::Finished) => self.step_result(project, step).await,
            (None, StepRunHow::Stopped) => Err(STOPPED.into()),
            (None, StepRunHow::Failed) => {
                let error = end.error.clone();
                Err(error.unwrap_or_else(|| "The step did not finish.".into()))
            }
            (None, StepRunHow::KernelEnded | StepRunHow::Unfinished) => Err(SESSION_ENDED.into()),
        };
        let ours = |by: &By| matches!(by, By::Run(id) if *id == run.id);
        self.approved_step_ended(project, ours, how).await;
    }

    /// What the record says of a step that has just run.
    async fn step_result(
        &self,
        project: &str,
        step: GuidedStepId,
    ) -> std::result::Result<Value, String> {
        let root = PathBuf::from(project);
        let analysis = blocking(move || guided::read(&root)).await;
        let analysis = analysis.map_err(|err| format!("{err:#}"))?;
        step_result::ended(&analysis, step)?;
        finished(&analysis, step).ok_or_else(|| "The step is gone.".into())
    }

    /// How many runs the step's History has.
    pub(super) async fn step_runs_in(&self, project: &str, step: GuidedStepId) -> usize {
        let root = PathBuf::from(project);
        let analysis = blocking(move || guided::read(&root)).await;
        let steps = analysis.map(|analysis| analysis.steps).unwrap_or_default();
        let step = steps.iter().find(|s| s.id == step);
        step.map_or(0, |step| step.history.len())
    }

    /// The approved step's job has started, or was going when this daemon
    /// did: its end is waited for.
    pub(super) async fn approved_job_started(
        self: &Arc<Self>,
        project: &str,
        terminal: String,
        log: PathBuf,
    ) {
        self.change_approved(project, |held| {
            if let Some(job) = held.card.job().filter(|job| job.terminal.is_none()) {
                job.terminal = Some(terminal.clone());
                job.log = log;
            }
        })
        .await;
        self.follow_approved_job(project.to_owned(), terminal);
    }

    fn follow_approved_job(self: &Arc<Self>, project: String, terminal: String) {
        // Not kept alive by it: a daemon that has ended follows nothing.
        let daemon = Arc::downgrade(self);
        tokio::spawn(async move {
            loop {
                let Some(daemon) = daemon.upgrade() else {
                    return;
                };
                if daemon.approvals.left.load(Ordering::Acquire) {
                    return;
                }
                let info = daemon.terminals.info(&terminal);
                if !info.as_ref().is_ok_and(|info| info.running) {
                    // Removed from the list once it had ended: then the
                    // step's History alone says how.
                    let well = info
                        .ok()
                        .map(|info| info.exit.is_some_and(|exit| exit.code == Some(0)));
                    return daemon.approved_job_ended(&project, &terminal, well).await;
                }
                drop(daemon);
                tokio::time::sleep(LOOK).await;
            }
        });
    }

    async fn approved_job_ended(&self, project: &str, terminal: &str, well: Option<bool>) {
        let (step, job) = {
            let mut cards = self.approvals.cards.lock().await;
            let Some(held) = cards.approved.get_mut(project) else {
                return;
            };
            let step = held.card.state().runs;
            let job = held.card.job().filter(|job| is(job, terminal));
            let (Some(step), Some(job)) = (step, job) else {
                return;
            };
            (step, job.clone())
        };
        let well = match well {
            Some(well) => well,
            None => self.step_runs_in(project, step).await > job.before,
        };
        let how = if well {
            self.step_result(project, step).await
        } else if job.stopped {
            Err(STOPPED.into())
        } else {
            let text = blocking(move || Ok(std::fs::read(&job.log)?)).await;
            let text = last_lines(&String::from_utf8_lossy(&text.unwrap_or_default()));
            Err(if text.is_empty() {
                "The step ended without a result.".into()
            } else {
                text
            })
        };
        let ours = |by: &By| matches!(by, By::Job(job) if is(job, terminal));
        self.approved_step_ended(project, ours, how).await;
    }

    /// The analyst stops this job, if it is an approved step's.
    pub(crate) async fn approved_job_stops(&self, terminal: &str) {
        let project = {
            let mut cards = self.approvals.cards.lock().await;
            cards.approved.iter_mut().find_map(|(project, held)| {
                let job = held.card.job()?;
                is(job, terminal).then(|| project.clone())
            })
        };
        if let Some(project) = project {
            self.change_approved(&project, |held| {
                if let Some(job) = held.card.job().filter(|job| is(job, terminal)) {
                    job.stopped = true;
                }
            })
            .await;
        }
    }

    /// The window on `connection` has closed `project`, or every project:
    /// the step that it was to start can be another window's.
    pub(super) async fn approvals_released(&self, connection: u64, project: Option<&str>) {
        let projects: Vec<String> = {
            let cards = self.approvals.cards.lock().await;
            let mine = |(name, held): &(&String, &Held)| {
                project.is_none_or(|project| project == name.as_str())
                    && (held.window == Some(connection) || held.window.is_none())
            };
            cards
                .approved
                .iter()
                .filter(mine)
                .map(|(name, _)| name.clone())
                .collect()
        };
        for project in projects {
            self.change_approved(&project, |held| {
                if held.window == Some(connection) {
                    held.window = None;
                }
            })
            .await;
        }
        self.asked_released(project).await;
    }

    /// The cards that an earlier daemon left, once its runs are there.
    pub(super) async fn resume_approvals(self: &Arc<Self>) {
        self.resume_asked().await;
        for mut card in Approved::read_all(&self.state.step_runs_dir()) {
            if matches!(card.by(), Some(By::Run(id)) if self.step_runs.is_newer(id)) {
                // It goes on with its run, where that can be read.
                continue;
            }
            card.project = projects::known(&card.project);
            let project = card.project.clone();
            let by = card.by().cloned();
            {
                let mut cards = self.approvals.cards.lock().await;
                cards
                    .approved
                    .insert(project.clone(), Held { card, window: None });
            }
            match by {
                None => self.change_approved(&project, |_| ()).await,
                Some(By::Run(id)) => match self.step_run_state(&project) {
                    Some(run) if run.id == id => self.approved_run_ended(&project, &run).await,
                    // It was named here just before it was to begin.
                    _ => self.approved_step_put_back(&project, &By::Run(id)).await,
                },
                Some(By::Job(Job {
                    terminal: Some(terminal),
                    ..
                })) => self.follow_approved_job(project, terminal),
                Some(By::Window) => {
                    let ours = |by: &By| *by == By::Window;
                    self.approved_step_ended(&project, ours, Err(CLOSED.into()))
                        .await;
                }
                Some(By::Job(_)) => {
                    // It may have started: whether it did, nobody wrote down.
                    let why = "Sandhill’s background program ended as the step began. \
                               guide_state says what came of it.";
                    let ours = |by: &By| matches!(by, By::Job(job) if job.terminal.is_none());
                    self.approved_step_ended(&project, ours, Err(why.into()))
                        .await;
                }
            }
        }
    }

    /// Changes the project's card, writes it down, and does what follows:
    /// the agent is told, and the windows are.
    pub(super) async fn change_approved(&self, project: &str, change: impl FnOnce(&mut Held)) {
        let mut cards = self.approvals.cards.lock().await;
        if self.approvals.left.load(Ordering::Acquire) {
            return;
        }
        let Some(held) = cards.approved.get_mut(project) else {
            return;
        };
        let before = held.card.state();
        let window = held.window;
        change(held);
        let open = self.windows.open(project);
        // Any window can go on with it, or this daemon. A step that didn't
        // begin after all is still whose it was: they say why.
        let over = before.runs.is_some() && held.card.by().is_none();
        let over = over && held.card.next() != before.runs;
        if over || !open && held.window != Some(NO_WINDOW) {
            held.window = None;
        }
        if !open {
            held.card.unattended();
            if held.window.is_none() && held.card.plan().is_some() {
                self.approvals.goes_on.notify_one();
            }
        }
        let dir = self.state.step_runs_dir();
        let save = |card: &Approved| {
            if let Err(err) = card.save(&dir) {
                tracing::error!("an approved card can't be written down: {err:#}");
            }
        };
        save(&held.card);
        let conversation = held.card.author().conversation.clone();
        while let Some(tell) = held.card.tells.first().cloned() {
            if let Err(err) = self.tell_agent(&conversation, tell).await {
                // It goes with the card's next change, or the next daemon.
                tracing::error!("an agent's answer can't be kept: {err:#}");
                break;
            }
            held.card.tells.remove(0);
            save(&held.card);
        }
        let state = (!held.card.ran_out()).then(|| held.card.state());
        if held.card.over() {
            cards.approved.remove(project);
        }
        // A window that let go of the next step leaves it to the others.
        let offered = window.is_some()
            && cards
                .approved
                .get(project)
                .is_some_and(|held| held.window.is_none() && held.card.next().is_some());
        if (state.as_ref() != Some(&before) || offered)
            && let Ok(state) = serde_json::to_value(state)
        {
            self.windows.tell(project, GUIDE_APPROVED, state);
        }
        self.tell_outside(&cards, project);
    }

    pub(super) async fn tell_agent(&self, conversation: &str, tell: Tell) -> Result<()> {
        // A conversation deleted since has nobody to tell.
        let Ok(dir) = self.terminals.dir(conversation) else {
            return Ok(());
        };
        if let Some(request) = tell.request
            && self
                .answer_waiting(request, conversation, &dir, tell.result.clone())
                .await?
        {
            return Ok(());
        }
        blocking(move || late::keep_as(&dir, &tell.name, &tell.result)).await
    }
}

/// What an agent is told of an analysis that isn't at its path any more.
pub(super) fn gone_from(why: &str) -> &'static str {
    if why == MOVED {
        "The analysis’s folder was renamed or moved"
    } else {
        "The analysis was deleted, and another one has its folder now"
    }
}

fn is(job: &Job, terminal: &str) -> bool {
    job.terminal.as_deref() == Some(terminal)
}

fn last_lines(log: &str) -> String {
    let lines: Vec<&str> = log.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(LINES)..].join("\n")
}

#[cfg(test)]
mod tests;
