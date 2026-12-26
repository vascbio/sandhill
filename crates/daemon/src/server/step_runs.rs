//! Carries a Guide's step to its end (Juanjose, 2026-12-23, Q1801 A,
//! `docs/design/done/guide-background-plan.md`): sends its requests to the
//! project's R or Python, waits as long as it takes, and has the result
//! written (`crate::quick::step_run`). Windows follow; none is needed. A
//! daemon that starts again finds the run files and goes on.

use std::time::Duration;

use anyhow::ensure;
use sandhill_proto::{
    EVENT_RUN_FINISHED, EVENT_SESSION_ENDED, Event, GuidedInputsStatus, QuickRequest, STEP_RUN,
    STEP_RUN_NEWS, StepRun, StepRunHow, StepRunNews, StepRunStart, StepRunStarted,
};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::watch;

use super::guide_request::{Checked, HeldGeneTable, Ready, hold_gene_table, keep_gene_table, send};
use super::places::strayed;
use super::step_stop::{STOPPED, StepStop};
use super::*;
use crate::lifecycle::ProcessIdentity;
use crate::quick::answer::{Said, in_words};
use crate::quick::approved::By;
use crate::quick::guided;
use crate::quick::number::{self, There};
use crate::quick::staged::{self, NEWER, Stage};
use crate::quick::step_run::{
    Kernel, MOVED, Newer, Next, REPLACED, RunFile, Seen, TWO_AT_ONCE, reads_input,
};
use crate::timings::Stages;

/// How often a waiting run looks for itself, should an event be missed.
const LOOK: Duration = Duration::from_secs(2);
/// How long a session whose request ended without an answer has to be found
/// dead: its process is looked at every two seconds.
const FOUND_DEAD: Duration = Duration::from_millis(2500);

/// The connection a carried run belongs to: no window's.
pub(super) const NO_WINDOW: u64 = 0;

/// The runs that one window has asked for and that aren't there yet.
///
/// Requests are answered side by side, and a project closed, or a window
/// gone, right after Run would overtake the run's start and have it
/// refused, though the window has just said that the step goes on.
#[derive(Clone, Default)]
pub(super) struct Starts(Arc<watch::Sender<usize>>);

/// Where a request stands among its window's starts.
pub(super) enum Order {
    Start(Starting),
    AfterStarts(Starts),
    Any,
}

pub(super) struct Starting(Starts);

impl Starts {
    /// Asked in the order in which the requests came.
    pub fn order(&self, call: &Call) -> Order {
        match call {
            Call::StartStepRun { .. }
            | Call::ApproveGuideRun { .. }
            | Call::ApprovedChoices { .. }
            | Call::TakeApprovedStep { .. }
            | Call::ApprovedStepEnded { .. }
            | Call::CheckImages { .. }
            | Call::FindImageCells { .. }
            | Call::CompareImageGroups { .. } => {
                self.0.send_modify(|starts| *starts += 1);
                Order::Start(Starting(self.clone()))
            }
            Call::CloseProject { .. } => Order::AfterStarts(self.clone()),
            _ => Order::Any,
        }
    }

    /// Every start has been answered.
    pub async fn made(&self) {
        // The sender is `self`'s own, so it can't be gone.
        let _ = self.0.subscribe().wait_for(|starts| *starts == 0).await;
    }
}

impl Order {
    /// Waits for the request's turn, before it takes any lock. What this
    /// gives is kept until the request has been answered.
    pub async fn turn(self) -> Option<Starting> {
        match self {
            Self::Start(starting) => Some(starting),
            Self::AfterStarts(starts) => {
                starts.made().await;
                None
            }
            Self::Any => None,
        }
    }
}

impl Drop for Starting {
    fn drop(&mut self) {
        self.0.0.send_modify(|starts| *starts -= 1);
    }
}

#[derive(Default)]
pub(crate) struct StepRuns {
    /// By project: the run going on, or the last one until it was seen.
    runs: Mutex<HashMap<String, Arc<Carried>>>,
    /// Those that a newer Sandhill began, which are left as they are.
    newer: Mutex<Vec<Newer>>,
    tasks: Mutex<Vec<tokio::task::AbortHandle>>,
}

struct Carried {
    dir: PathBuf,
    file: Mutex<RunFile>,
    /// Why it can't go on now: its result, or how far it has got, can't be
    /// written. It is tried again when the project is opened and when the
    /// daemon starts.
    stuck: Mutex<Option<String>>,
    /// This daemon has let go of it: the next one goes on from the file, or
    /// nobody does.
    left: AtomicBool,
}

impl Carried {
    fn new(dir: PathBuf, file: RunFile) -> Arc<Self> {
        Arc::new(Self {
            dir,
            file: Mutex::new(file),
            stuck: Mutex::default(),
            left: AtomicBool::new(false),
        })
    }

    /// Changes the run and writes it down before anything follows from it.
    fn change<T>(&self, change: impl FnOnce(&mut RunFile) -> T) -> Result<T> {
        let mut file = self.file.lock().unwrap();
        ensure!(
            !self.left.load(Ordering::Acquire),
            "This daemon is leaving."
        );
        let made = change(&mut file);
        file.save(&self.dir)
            .context("Sandhill couldn't write down how far the step has got.")?;
        Ok(made)
    }

    fn state(&self) -> StepRun {
        let file = self.file.lock().unwrap();
        file.state(crate::journal::now_ms(), self.stuck.lock().unwrap().clone())
    }

    fn news(&self) -> StepRunNews {
        let file = self.file.lock().unwrap();
        file.news(crate::journal::now_ms(), self.stuck.lock().unwrap().clone())
    }

    /// It runs, or its result is being written.
    fn goes_on(&self) -> bool {
        !self.settled() && self.stuck.lock().unwrap().is_none()
    }

    /// Its end is decided, and its result in the project if it has one.
    fn settled(&self) -> bool {
        let file = self.file.lock().unwrap();
        file.end.as_ref().is_some_and(|end| end.kept)
    }

    fn forget(&self) {
        // Of one whose result couldn't be written, too.
        if let Some(stage) = self.file.lock().unwrap().stage() {
            stage.discard();
        }
        if let Err(err) = std::fs::remove_dir_all(&self.dir) {
            tracing::warn!("cannot remove {}: {err}", self.dir.display());
        }
    }
}

impl StepRuns {
    fn of(&self, project: &str) -> Option<Arc<Carried>> {
        self.runs.lock().unwrap().get(project).cloned()
    }

    fn take(&self, project: &str) -> Option<Arc<Carried>> {
        self.runs.lock().unwrap().remove(project)
    }

    /// Whether a run goes on, or its result still has a project to go to.
    pub fn unsettled(&self) -> bool {
        let runs = self.runs.lock().unwrap();
        let newer = self.newer.lock().unwrap();
        runs.iter()
            .filter(|(_, run)| !run.settled())
            .map(|(project, _)| project)
            .chain(newer.iter().map(|run| &run.project))
            .any(|project| Path::new(project).is_dir())
    }

    /// Whether `id` is a newer Sandhill's run.
    pub fn is_newer(&self, id: &str) -> bool {
        self.newer.lock().unwrap().iter().any(|run| run.id == id)
    }

    /// Lets go of every run where it is, as when the daemon exits.
    pub fn leave(&self) {
        for run in self.runs.lock().unwrap().values() {
            let _file = run.file.lock().unwrap();
            run.left.store(true, Ordering::Release);
        }
        for task in self.tasks.lock().unwrap().drain(..) {
            task.abort();
        }
    }
}

impl Daemon {
    pub(super) async fn start_step_run(
        self: &Arc<Self>,
        project: String,
        start: StepRunStart,
        connection: u64,
        out: &mpsc::UnboundedSender<ServerMessage>,
    ) -> Result<Value> {
        let project = projects::normalize(&project)?;
        self.trusted(vec![PathBuf::from(&project)], "run a step")
            .await?;
        self.settle_place(&project).await;
        // Closing the project waits for this start, or refuses it.
        let turn = self.guide_sessions.turn(&project);
        let _turn = turn.lock().await;
        self.may_start(&project, &start, connection).await?;
        ensure!(self.windows.opened(connection, out, &project), STOPPED);
        let started = self.starts_step_run(project, start, connection).await?;
        Ok(serde_json::to_value(started)?)
    }

    /// Refuses a start with an agent's name that no approved card lets
    /// through on `connection`.
    async fn may_start(&self, project: &str, start: &StepRunStart, connection: u64) -> Result<()> {
        // A card is about steps, not about what is done with their results.
        let of_a_card = start.step.filter(|_| start.work.kind().is_step());
        let agent = start.author.as_ref().map(|author| (author, connection));
        self.approved_for(project, of_a_card, agent).await
    }

    /// Starts the run. Its caller has the project's turn, and has seen that
    /// the project is trusted; `connection` is a window that has it open, or
    /// [`NO_WINDOW`] for a step of an approved card.
    pub(super) async fn starts_step_run(
        self: &Arc<Self>,
        project: String,
        start: StepRunStart,
        connection: u64,
    ) -> Result<StepRunStarted> {
        self.may_start(&project, &start, connection).await?;
        let (step, author) = (start.step, start.author.clone());
        let agent = author.as_ref().map(|author| (author, connection));
        self.no_newer_run(&project)?;
        let earlier = self.step_runs.of(&project);
        if let Some(earlier) = &earlier {
            let waited = self.retry(earlier).await;
            ensure!(
                !earlier.goes_on(),
                "A step is running in this analysis. Wait for it, or stop it first."
            );
            let unwritten = earlier.stuck.lock().unwrap().clone();
            let file = earlier.file.lock().unwrap();
            if waited
                && !file.asked_again(&start)
                && let Some(why) = file.first_this(unwritten.as_deref())
            {
                bail!(why);
            }
        }
        let session = self.session_info(&start.session)?;
        ensure!(
            session.project.as_deref() == Some(&project)
                && self.takes_runs(&session.id).await.is_ok()
                && self.of_this_analysis(&session.id, &project),
            "This analysis's {} isn't running.",
            session.language
        );
        let root = PathBuf::from(&project);
        let (mut file, inputs) = blocking(move || {
            staged::known(&root)?;
            let analysis = guided::read(&root)?;
            let read = start.requests.iter().any(|r| reads_input(&analysis, r));
            let inputs: Option<GuidedInputsStatus> =
                read.then(|| guided::inputs_status(&root)).transpose()?;
            let project = root.to_string_lossy().into_owned();
            let file = RunFile::new(project, start, crate::journal::now_ms())?;
            Ok((file, inputs))
        })
        .await?;
        file.stages(|id| self.stage_name(id));
        // Then its R or Python ends with it.
        file.closed = !self.windows.open(&project);
        if inputs.as_ref().is_some_and(|i| !i.missing.is_empty()) {
            return Ok(StepRunStarted { run: None, inputs });
        }
        let run = Carried::new(self.state.step_runs_dir().join(&file.id), file);
        let by = By::Run(run.file.lock().unwrap().id.clone());
        if let Some(step) = step {
            self.approved_step_begins(&project, step, agent, by.clone())
                .await?;
        }
        if let Err(err) = run.change(|_| ()) {
            run.forget();
            self.approved_step_put_back(&project, &by).await;
            return Err(err);
        }
        if let Some(earlier) = earlier {
            earlier.forget();
        }
        self.step_runs
            .runs
            .lock()
            .unwrap()
            .insert(project, run.clone());
        let state = run.state();
        self.tell_step_run(&run);
        self.carry(run);
        Ok(StepRunStarted {
            run: Some(state),
            inputs,
        })
    }

    /// The run files go (Clean Up).
    pub(crate) fn clear_step_runs(&self) {
        // Of projects that aren't there any more.
        self.step_runs.newer.lock().unwrap().clear();
        let runs: Vec<_> = {
            let mut runs = self.step_runs.runs.lock().unwrap();
            runs.drain().map(|(_, run)| run).collect()
        };
        for run in runs {
            self.tell_gone(&run);
            run.forget();
        }
    }

    /// `later` is there, a later run of the same analysis. One whose result
    /// isn't in the project yet says so in History, and its R or Python
    /// ends.
    fn give_way(self: &Arc<Self>, run: &Carried, later: &Carried) {
        if !run.settled() {
            let file = run.file.lock().unwrap().clone();
            if let Err(err) = file.gives_way(TWO_AT_ONCE) {
                tracing::warn!("{}: {err:#}", file.project);
            }
            if later.file.lock().unwrap().start.session != file.start.session {
                self.end_left_over(&file.start.session);
            }
        }
        run.forget();
    }

    /// The runs of analyses that aren't at their paths any more, now that
    /// the one at `project` is turned to (`places::strayed`).
    pub(super) fn settle_runs(&self, project: &str, now: Option<&str>) {
        let runs: Vec<_> = {
            let runs = self.step_runs.runs.lock().unwrap();
            runs.iter()
                .map(|(at, run)| (at.clone(), run.clone()))
                .collect()
        };
        for (at, run) in runs {
            let mut file = run.file.lock().unwrap().clone();
            let Some(why) = strayed(&at, file.number.as_deref(), project, now) else {
                continue;
            };
            let settled = run.settled();
            run.left.store(true, Ordering::Release);
            {
                let mut runs = self.step_runs.runs.lock().unwrap();
                if runs.get(&at).is_some_and(|there| Arc::ptr_eq(there, &run)) {
                    runs.remove(&at);
                }
            }
            tracing::warn!("a step of {at} has no result: {why}");
            self.end_left_over(&file.start.session);
            self.tell_gone(&run);
            run.forget();
            if why != MOVED || !file.asked_for() {
                continue;
            }
            // Told where the analysis is now, once.
            file.project = project.to_owned();
            if let Some(stage) = file.stage() {
                stage.discard();
            }
            if !settled {
                if let Err(err) = file.gives_way(why) {
                    tracing::warn!("{project}: {err:#}");
                }
                file.strayed(why, crate::journal::now_ms());
            }
            let told = Carried::new(run.dir.clone(), file);
            if let Err(err) = told.change(|_| ()) {
                tracing::warn!("{err:#}");
            }
            {
                let mut runs = self.step_runs.runs.lock().unwrap();
                runs.entry(project.to_owned()).or_insert(told.clone());
            }
            self.tell_followers(&told);
        }
    }

    /// The runs that an earlier daemon left, once the sessions are back.
    pub(super) fn resume_step_runs(self: &Arc<Self>) {
        let Ok(entries) = std::fs::read_dir(self.state.step_runs_dir()) else {
            return;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                // An approved card (`approvals`).
                continue;
            }
            if let Some(mut run) = Newer::read(&dir) {
                run.project = projects::known(&run.project);
                tracing::warn!("a newer Sandhill's run in {} stays", run.project);
                let stage = Stage::new(Path::new(&run.project), &self.stage_name(&run.id));
                stage.in_use(true);
                self.step_runs.newer.lock().unwrap().push(run);
                continue;
            }
            let mut file = match RunFile::read(&dir) {
                Ok(file) => file,
                Err(err) => {
                    tracing::warn!("cannot go on with the run in {}: {err:#}", dir.display());
                    continue;
                }
            };
            file.project = projects::known(&file.project);
            let project = file.project.clone();
            if let Some(stage) = file.stage() {
                stage.in_use(true);
            }
            let run = Carried::new(dir, file);
            let mut runs = self.step_runs.runs.lock().unwrap();
            // Ended between a new run's file and the old one's removal.
            if let Some(other) = runs.get(&project) {
                let newer = |run: &Carried| run.file.lock().unwrap().started_ms;
                if newer(other) > newer(&run) {
                    self.give_way(&run, other);
                    continue;
                }
                self.give_way(other, &run);
            }
            runs.insert(project, run);
        }
        let runs: Vec<_> = self
            .step_runs
            .runs
            .lock()
            .unwrap()
            .values()
            .filter(|run| !run.settled() || run.file.lock().unwrap().closed)
            .cloned()
            .collect();
        for run in runs {
            self.carry(run);
        }
    }

    fn carry(self: &Arc<Self>, run: Arc<Carried>) {
        let session = run.file.lock().unwrap().start.session.clone();
        // Heard from now on, before whoever asked for the run knows of it.
        let stop = self.step_stops.start(&session, NO_WINDOW, true);
        let daemon = self.clone();
        let task = tokio::spawn(async move {
            let awake = crate::jobs::stay_awake();
            let carried = daemon.carry_on(&run, &stop).await;
            drop((stop, awake));
            if run.left.load(Ordering::Acquire) {
                return;
            }
            if let Err(err) = carried {
                tracing::error!("a step's run can't be written down: {err:#}");
                *run.stuck.lock().unwrap() = Some(format!("{err:#}"));
            }
            daemon.step_run_ended(&run).await;
        });
        let mut tasks = self.step_runs.tasks.lock().unwrap();
        tasks.retain(|task| !task.is_finished());
        tasks.push(task.abort_handle());
    }

    /// Goes on until the run has ended and its result is in the project, or
    /// can't be put there now.
    async fn carry_on(&self, run: &Arc<Carried>, stop: &StepStop) -> Result<()> {
        let (project, session) = {
            let file = run.file.lock().unwrap();
            (file.project.clone(), file.start.session.clone())
        };
        let root = PathBuf::from(&project);
        // From before the first look, so that nothing falls in between.
        let mut events = self.listen(&session);
        let mut interrupted = false;
        let mut looked_again = false;
        // What the windows know of how far it is.
        let mut told = run.file.lock().unwrap().progress();
        // The lock on the release's gene table, while R makes it.
        let mut gene_table = self.hold_gene_table(run, &root).await;
        // Where the request's time goes, as for one that a window waits for.
        let mut stages: Option<Stages> = None;
        let now = crate::journal::now_ms;
        loop {
            if stop.check().is_err() && !run.file.lock().unwrap().stop {
                let stopping = run.change(|file| {
                    file.stop = true;
                    file.end.is_none()
                })?;
                if stopping {
                    self.tell_step_run(run);
                }
            }
            let progress = run.file.lock().unwrap().progress();
            if progress != told {
                // Told as it ends, too.
                if run.file.lock().unwrap().end.is_none() {
                    self.tell_step_run(run);
                }
                told = progress;
            }
            let (sent, seen) = self.look(run, &session)?;
            let next = run.file.lock().unwrap().next(seen);
            if !matches!(next, Next::Nothing) && self.replaced(run).await? {
                return Ok(());
            }
            match next {
                Next::Wait => {
                    let stopping = run.file.lock().unwrap().stop;
                    if stopping && !interrupted {
                        interrupted = true;
                        if let (Some(sent), Ok(handle)) = (&sent, self.live(&session))
                            && let Err(err) = handle.stop_run(sent).await
                        {
                            tracing::warn!("cannot stop {sent}: {err:#}");
                        }
                    }
                    tokio::select! {
                        () = heard(&mut events, sent.as_deref()) => {}
                        () = tokio::time::sleep(LOOK) => {}
                        () = stop.asked(), if !stopping => {}
                        // Stop All waits no longer: R itself is stopped.
                        () = stop.given_up() => {
                            run.change(|file| file.ended(StepRunHow::Stopped, now()))?;
                        }
                    }
                }
                // It may still be on its way to R or Python, from a daemon
                // that has just ended.
                Next::Send(_) if sent.is_some() && !looked_again => {
                    looked_again = true;
                    tokio::time::sleep(FOUND_DEAD).await;
                }
                Next::Send(request) => {
                    let token = uuid::Uuid::new_v4().simple().to_string();
                    let (answer, stage) = run.change(|file| {
                        file.sends(token.clone());
                        (file.answer_file(&run.dir), file.stage())
                    })?;
                    let step = run.file.lock().unwrap().step();
                    let name = crate::quick::run::timing_name(&request);
                    let stages = stages.insert(self.timings.start(name));
                    let sending = async {
                        let checked = self
                            .check_request(
                                stop,
                                stages,
                                &session,
                                &root,
                                &request,
                                step,
                                &token,
                                answer.as_deref(),
                                stage.as_ref(),
                            )
                            .await?;
                        match checked {
                            Checked::Answered(result) => Ok(Some(*result)),
                            Checked::Ready(checked) => {
                                let Ready {
                                    code,
                                    gene_table: held,
                                    ..
                                } = *checked;
                                gene_table = held;
                                send(&*self.live(&session)?, &request, code).await?;
                                Ok(None)
                            }
                        }
                    };
                    let sending = tokio::select! {
                        sending = sending => sending,
                        () = stop.given_up() => Err(anyhow!(STOPPED)),
                    };
                    match sending {
                        Ok(None) => {}
                        Ok(Some(result)) => {
                            run.change(|file| file.answered(result, now()))??;
                        }
                        // The next round says that it was stopped.
                        Err(_) if stop.check().is_err() => {
                            run.change(|file| file.token = None)?;
                        }
                        // The next round says that R or Python has ended.
                        Err(_) if self.found_dead(run, &session).await? => {
                            run.change(|file| file.token = None)?;
                        }
                        Err(err) => {
                            let problem = in_words(format!("{err:#}"));
                            run.change(|file| file.refused(problem, false, now()))??;
                        }
                    }
                }
                Next::Take(said, at_ms) => {
                    if let Some(stages) = &mut stages {
                        stages.mark("ran");
                    }
                    let result = run.change(|file| file.take(said, at_ms))??;
                    let held = gene_table.take();
                    if let Some(result) = result
                        && let Err(err) = keep_gene_table(&root, held, &result).await
                    {
                        // It is made again when it is needed next.
                        tracing::warn!("cannot keep the gene table: {err:#}");
                    }
                    if let Some(stages) = &mut stages {
                        stages.mark("read back");
                    }
                }
                Next::End(StepRunHow::Unfinished) if !looked_again => {
                    looked_again = true;
                    tokio::time::sleep(FOUND_DEAD).await;
                }
                Next::End(StepRunHow::KernelEnded) => {
                    let record = self.session_record(&session)?;
                    let at = record.and_then(|s| s.ended_ms).unwrap_or_else(now);
                    run.change(|file| file.ended(StepRunHow::KernelEnded, at))?;
                }
                Next::End(how) => run.change(|file| file.ended(how, now()))?,
                Next::Record | Next::Write => {
                    let writing = run.clone();
                    let record = matches!(next, Next::Record);
                    let written = blocking(move || {
                        let mut file = writing.file.lock().unwrap().clone();
                        let written = if record { file.record() } else { file.write() };
                        Ok((file, written))
                    });
                    let (file, written) = written.await?;
                    // Stop and closing may have been noted meanwhile.
                    run.change(|now| now.keep_from(file))?;
                    if written.is_err() && self.replaced(run).await? {
                        return Ok(());
                    }
                    written?;
                    if let Some(stages) = stages.as_mut().filter(|_| record) {
                        stages.mark("recorded");
                    }
                }
                Next::Nothing => return Ok(()),
            }
        }
    }

    /// Whether R or Python has ended, which made a request fail as it was
    /// sent. Its process is gone before the session is found dead, and until
    /// then every figure that is left would count as failed.
    async fn found_dead(&self, run: &Carried, session: &str) -> Result<bool> {
        let started = std::time::Instant::now();
        loop {
            if self.look(run, session)?.1.kernel == Kernel::Gone {
                return Ok(true);
            }
            let pid = self.session_record(session)?.and_then(|s| s.pid);
            let process = pid.and_then(ProcessIdentity::read);
            if process.is_some_and(|p| p.alive()) || started.elapsed() > FOUND_DEAD {
                return Ok(false);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Whether another analysis has the run's folder by now: then the run is
    /// over, and its R or Python ends.
    async fn replaced(&self, run: &Arc<Carried>) -> Result<bool> {
        let looks = run.file.lock().unwrap().clone();
        let there = blocking(move || Ok(looks.there())).await?;
        if there != There::Another {
            return Ok(false);
        }
        let session = run.change(|file| {
            file.strayed(REPLACED, crate::journal::now_ms());
            file.start.session.clone()
        })?;
        self.end_left_over(&session);
        Ok(true)
    }

    /// The lock that a daemon which has ended held for the run's Nearby
    /// genes: R may be making the gene table still. Another analysis that
    /// waited for it may have it by now.
    async fn hold_gene_table(&self, run: &Carried, root: &Path) -> Option<HeldGeneTable> {
        {
            let file = run.file.lock().unwrap();
            let nearby = matches!(file.request(), Some(QuickRequest::AtacNearby { .. }));
            if file.token.is_none() || !nearby {
                return None;
            }
        }
        let project = root.to_owned();
        let held = blocking(move || hold_gene_table(&project, false)).await;
        held.map_err(|err| tracing::warn!("cannot hold the gene table: {err:#}"))
            .ok()
    }

    /// What there is to see of the request that the run is at, with the
    /// session's run it became.
    fn look(&self, run: &Carried, session: &str) -> Result<(Option<String>, Seen)> {
        let (token, answer) = {
            let file = run.file.lock().unwrap();
            (file.token.clone(), file.answer_file(&run.dir))
        };
        let record = self.session_record(session)?;
        let gone = !self.sessions.lock().unwrap().contains_key(session)
            || record
                .as_ref()
                .is_none_or(|s| s.status == SessionStatus::Ended);
        let name = record.as_ref().map_or("R", |s| s.language.as_str());
        let sent = match &token {
            Some(token) => self.journal.run_with(session, token)?,
            None => None,
        };
        let kernel = match &sent {
            _ if gone => Kernel::Gone,
            Some((_, None)) => Kernel::Busy,
            _ => Kernel::Free,
        };
        let said = match (&sent, &token) {
            (Some((id, at_ms)), Some(token)) if kernel != Kernel::Busy => self
                .said(id, token, name)
                .ok()
                .map(|said| (said, at_ms.unwrap_or_else(crate::journal::now_ms))),
            _ => None,
        };
        let begun = answer.as_deref().map(RunFile::begun_file);
        let begun = begun.is_some_and(|file| file.exists());
        // Written before R prints it, so it is there also when nobody
        // listened, and tells when R was done.
        let left = answer.filter(|_| kernel != Kernel::Busy).and_then(left_in);
        let said = match (said, left) {
            (Some((said, _)), Some((_, at_ms))) => Some((said, at_ms)),
            (said, left) => said.or(left),
        };
        let seen = Seen {
            kernel,
            sent: sent.is_some(),
            begun,
            said,
        };
        Ok((sent.map(|(id, _)| id), seen))
    }

    fn session_record(&self, session: &str) -> Result<Option<crate::journal::SessionRecord>> {
        let sessions = self.journal.sessions()?;
        Ok(sessions.into_iter().find(|s| s.id == session))
    }

    fn listen(&self, session: &str) -> Option<broadcast::Receiver<Event>> {
        let sessions = self.sessions.lock().unwrap();
        sessions.get(session).map(|handle| handle.subscribe())
    }

    fn tell_step_run(&self, run: &Carried) {
        let project = run.file.lock().unwrap().project.clone();
        if let Ok(state) = serde_json::to_value(run.state()) {
            self.windows.tell(&project, STEP_RUN, state);
        }
        self.tell_followers(run);
    }

    /// Those who follow the device's runs hear of this one as it is now,
    /// also when another has taken its place meanwhile.
    fn tell_followers(&self, run: &Carried) {
        self.send_news(&run.news());
    }

    fn tell_gone(&self, run: &Carried) {
        let news = run.news();
        self.send_news(&StepRunNews { gone: true, ..news });
    }

    pub(super) fn send_news(&self, news: &StepRunNews) {
        if let Ok(value) = serde_json::to_value(news) {
            let project = &news.project;
            self.windows.tell_followers(project, STEP_RUN_NEWS, value);
        }
    }

    pub(super) fn follow_step_runs(
        &self,
        connection: u64,
        out: &mpsc::UnboundedSender<ServerMessage>,
    ) -> Result<Value> {
        // First, so that nothing falls in between.
        self.windows.follow(connection, out);
        let runs: Vec<_> = {
            let runs = self.step_runs.runs.lock().unwrap();
            runs.values().cloned().collect()
        };
        let mut news: Vec<StepRunNews> = runs.iter().map(|run| run.news()).collect();
        news.extend(self.image_run_news());
        Ok(serde_json::to_value(news)?)
    }

    /// Tries again to write what couldn't be written, and gives it a moment.
    /// Whether there was anything.
    async fn retry(self: &Arc<Self>, run: &Arc<Carried>) -> bool {
        if run.stuck.lock().unwrap().take().is_none() {
            return false;
        }
        self.carry(run.clone());
        for _ in 0..100 {
            if !run.goes_on() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        true
    }

    async fn step_run_ended(&self, run: &Carried) {
        let file = run.file.lock().unwrap().clone();
        let (project, ended) = (&file.project, file.end.is_some());
        self.approved_run_ended(project, &run.state()).await;
        self.tell_step_run(run);
        // Its R or Python is of no use to a window either, and what it has
        // said is on the disk, should the folder come back.
        if !file.asks_more() && file.there() == There::Gone {
            self.end_left_over(&file.start.session);
        }
        if ended && file.closed {
            if let Err(err) = self.end_unused(project, &HashSet::new()).await {
                tracing::warn!("cannot end the sessions of {project}: {err:#}");
            }
            // Its R or Python isn't there any more.
            self.tell_followers(run);
        }
    }

    /// A run goes on there, or its result isn't in the project yet.
    pub(super) fn step_run_unsettled(&self, project: &str) -> bool {
        let run = self.step_runs.of(project);
        run.is_some_and(|run| !run.settled()) || self.no_newer_run(project).is_err()
    }

    /// Refuses what would go over a step that a newer Sandhill began in the
    /// analysis at `project`.
    pub(super) fn no_newer_run(&self, project: &str) -> Result<()> {
        let newer = self.step_runs.newer.lock().unwrap();
        if !newer.is_empty() {
            let now = number::read(Path::new(project)).ok().flatten();
            ensure!(
                !newer.iter().any(|run| run.is_of(project, now.as_deref())),
                NEWER
            );
        }
        Ok(())
    }

    pub(super) fn step_run_state(&self, project: &str) -> Option<StepRun> {
        self.step_runs.of(project).map(|run| run.state())
    }

    /// The window that opens a project joins its run here.
    pub(super) async fn current_step_run(
        self: &Arc<Self>,
        project: String,
        connection: u64,
        out: &mpsc::UnboundedSender<ServerMessage>,
    ) -> Result<Value> {
        let project = projects::normalize(&project)?;
        if self.windows.opened(connection, out, &project) {
            let root = PathBuf::from(&project);
            let number = blocking(move || Ok(number::of(&root))).await?;
            self.windows.reads(connection, &project, number);
            self.image_run_seen(&project);
        }
        self.settle_place(&project).await;
        self.no_newer_run(&project)?;
        let Some(run) = self.step_runs.of(&project) else {
            blocking(move || staged::known(Path::new(&project))).await?;
            return Ok(Value::Null);
        };
        if run.file.lock().unwrap().closed {
            run.change(|file| file.closed = false)?;
        }
        self.retry(&run).await;
        let mut state = run.state();
        state.requests = run.file.lock().unwrap().asked();
        Ok(serde_json::to_value(state)?)
    }

    pub(super) fn stop_step_run(&self, project: &str, id: &str) -> Result<Value> {
        let project = projects::normalize(project)?;
        let run = self.step_runs.of(&project);
        if let Some(run) = run.filter(|run| run.state().id == id && run.goes_on()) {
            // In the file first: a daemon that starts again knows it too.
            let session = run.change(|file| {
                file.stop = true;
                file.start.session.clone()
            });
            let known = run.file.lock().unwrap().start.session.clone();
            self.step_stops.ask(&known);
            session?;
            self.tell_step_run(&run);
        }
        Ok(Value::Null)
    }

    pub(super) fn seen_step_run(&self, project: &str, id: &str) -> Result<Value> {
        let project = projects::normalize(project)?;
        let run = self.step_runs.of(&project);
        if run.is_some_and(|run| run.state().id == id && run.settled())
            && let Some(run) = self.step_runs.take(&project)
        {
            self.tell_gone(&run);
            run.forget();
        }
        Ok(Value::Null)
    }

    /// Every window has closed `project`: its R or Python ends once the run
    /// that goes on there has.
    pub(super) fn step_run_closed(&self, project: &str) {
        if let Some(run) = self.step_runs.of(project)
            && let Err(err) = run.change(|file| file.closed = true)
        {
            tracing::warn!("{err:#}");
        }
    }
}

/// Waits for an event that may end the wait for `sent`; for good without a
/// session to listen to.
async fn heard(events: &mut Option<broadcast::Receiver<Event>>, sent: Option<&str>) {
    let Some(from) = events else {
        return std::future::pending().await;
    };
    loop {
        match from.recv().await {
            Ok(event) if event.msg_type == EVENT_SESSION_ENDED => return,
            Ok(event) if event.msg_type == EVENT_RUN_FINISHED && event.run.as_deref() == sent => {
                return;
            }
            Ok(_) => {}
            Err(RecvError::Lagged(_)) => return,
            Err(RecvError::Closed) => {
                *events = None;
                return;
            }
        }
    }
}

/// The answer in the file that R or Python left, and when it did.
fn left_in(file: PathBuf) -> Option<(Said, i64)> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Left {
        Reply(Value),
        Error(String),
    }
    let left = serde_json::from_slice(&std::fs::read(&file).ok()?).ok()?;
    let at = file.metadata().ok()?.modified().ok()?;
    let at = at.duration_since(std::time::UNIX_EPOCH).ok()?;
    let said = match left {
        Left::Reply(reply) => Said::Reply(reply),
        Left::Error(message) => Said::Error(message.trim().to_owned()),
    };
    Some((said, i64::try_from(at.as_millis()).ok()?))
}
