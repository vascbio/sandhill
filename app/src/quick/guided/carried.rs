//! A step that the background program carries to its end (Juanjose,
//! 2026-12-23, Q1801 A, `docs/design/guide-background-plan.md`). The window
//! hands the whole run over, follows it, and joins one that runs already
//! when the project opens. It writes nothing of the result: told that the
//! run has ended, it reads the record again.

use std::time::Duration;

use nsh_core::prelude::timer;
use sandhill_daemon::quick::approved::{SESSION_ENDED, STOPPED};
use sandhill_daemon::quick::{card, step_result};
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedStepId, QuickRequest, QuickTable, StepRun, StepRunEnd, StepRunHow,
    StepRunStart, StepRunStarted,
};
use serde_json::Value;

use super::ai_work;
use super::run::{Begin, finished_notice};
use super::running::{Stop, Work};
use super::stopped::{Halted, Stopped};
use crate::quick::{Quick, TableLoad, plain_error};
use crate::workbench::{Workbench, now_ms};

/// How soon a record that is being changed is read once more.
const READ_AGAIN: Duration = Duration::from_millis(50);
/// How soon a Stop pressed right after Run looks again whether the
/// background program has the run yet.
const NUMBER_AGAIN: Duration = Duration::from_millis(20);

/// What the window knows of the runs that the background program carries.
#[derive(Clone, Debug, Default)]
pub struct Runs {
    /// The one it follows, or followed last; `None` until the background
    /// program has answered a start.
    pub id: Option<String>,
    /// The last one that was told as ended, and whether its result was in
    /// the project: the answer to its start can come after its end.
    ended: Option<(String, bool)>,
    /// Told before the record was read, as the project opens.
    told: Option<StepRun>,
    /// R is busy with the run: the project's tables are read into it
    /// afterwards.
    load_owed: bool,
    /// What the Guide goes on with once the run has ended: its R or Python
    /// is still starting.
    pub after: Option<String>,
    /// How this one ended is still to be shown: the Guide isn't in front.
    unseen: Option<String>,
    /// Why the last one left no result. The project's tables are read after
    /// it, which leaves this on the page.
    failed: Option<String>,
}

impl Runs {
    /// Before the record is read again (the project opens, or its
    /// connection is back). What it followed until then it still knows.
    pub fn restart(&mut self) {
        *self = Self {
            id: self.id.take(),
            failed: self.failed.take(),
            ..Self::default()
        };
    }

    /// The run failed, and the tables are read after this: the project is
    /// opening, or they waited for the run.
    fn keeps(&mut self, error: &str, opened: bool) {
        self.failed = (opened || self.load_owed).then(|| error.to_string());
    }

    /// Whether `run` says nothing new of a run that has ended.
    fn settled(&self, run: &StepRun) -> bool {
        self.ended
            .as_ref()
            .is_some_and(|(id, written)| *id == run.id && (*written || run.end.is_none()))
    }

    /// Of two things told of the project's run, the later one.
    fn later(first: Option<StepRun>, second: Option<StepRun>) -> Option<StepRun> {
        match (first, second) {
            (Some(a), Some(b)) if a.id == b.id && a.end.is_some() && b.end.is_none() => Some(a),
            (a, b) => b.or(a),
        }
    }
}

/// A step that finished while the project was closed: said in the footer
/// until something else is done.
#[derive(Clone, Debug, PartialEq)]
pub struct Back {
    pub step: GuidedStepId,
    pub at_ms: i64,
}

impl Back {
    pub fn finished(&self) -> String {
        format!(
            "Finished {}, while this project was closed.",
            at(self.at_ms)
        )
    }
}

/// "at 22:14", with its day once that is over: "at 22:14 on Dec 21".
pub fn at(ms: i64) -> String {
    use chrono::TimeZone as _;
    let Some(at) = chrono::Local.timestamp_millis_opt(ms).single() else {
        return "earlier".into();
    };
    if at.date_naive() == chrono::Local::now().date_naive() {
        at.format("at %H:%M").to_string()
    } else {
        at.format("at %H:%M on %b %-d").to_string()
    }
}

/// A run was asked for or has begun: what the last one said goes.
pub(super) fn clear_words(q: &mut Quick) {
    q.halted = None;
    q.phase = None;
    q.stopped = None;
    q.progress = None;
    q.error = None;
    q.run_error = None;
    q.missing_packages.clear();
    q.problem = None;
    q.sentence = None;
    moved_on(q);
}

/// Something else is done in the Guide: how the last run ended goes.
pub(super) fn moved_on(q: &mut Quick) {
    q.back = None;
    q.runs.failed = None;
}

/// The Guide's R or Python is starting; a step that the project joined
/// says what goes on itself.
pub(crate) fn starts(q: &mut Quick, words: &str) {
    let joined = still_busy(q);
    q.runs.after = joined.is_some().then(|| words.to_string());
    q.busy = joined.or_else(|| Some(words.to_string()));
}

/// It has started, or can't: whether the Guide waited for it.
pub(crate) fn started(q: &mut Quick, words: &str) -> bool {
    let waited = q.runs.after.take().is_some();
    if q.busy.as_deref() == Some(words) {
        q.busy = None;
        return true;
    }
    waited
}

/// What the Guide is at once something else has ended: the step that the
/// background program still carries, or nothing.
pub(crate) fn still_busy(q: &Quick) -> Option<String> {
    let work = q.work.as_ref().filter(|work| work.carried)?;
    Some(work.words.clone())
}

/// Why the last run left no result, which the page goes on saying while
/// the project's tables are read and after.
pub(crate) fn why_failed(q: &Quick) -> Option<String> {
    q.runs.failed.clone()
}

/// The record as the step's page shows it when the project opens: with
/// what the run was asked for, though it goes on or failed.
pub fn as_asked(analysis: &GuidedAnalysis, run: Option<&StepRun>) -> GuidedAnalysis {
    let mut shown = analysis.clone();
    if let Some(run) = run.filter(|run| !run.requests.is_empty())
        && let Some(id) = run.step
        && let Some(step) = step_result::step_mut(&mut shown, id)
    {
        step.requests = run.requests.clone();
    }
    shown
}

/// Whose end is shown.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    /// This window followed the run.
    Followed,
    /// It ended before the project was opened.
    Opened,
    /// Its result couldn't be saved before, and now is: another run may
    /// have begun since.
    Late,
}

impl Workbench {
    /// Hands `requests` over as one run: the background program sends them
    /// to the Guide's R or Python and writes the result, whether the
    /// project stays open or not.
    pub fn guided_carry(
        &self,
        step: Option<GuidedStepId>,
        busy: &str,
        requests: Vec<QuickRequest>,
    ) {
        let begun = match self.guided_begin(step, busy, true) {
            Begin::Go(begun) => begun,
            Begin::Again => {
                let again = busy.to_string();
                return self
                    .guided_begin_again(step, move |wb| wb.guided_carry(step, &again, requests));
            }
            Begin::No => return,
        };
        let (author, changes) =
            step.map_or_else(Default::default, |id| ai_work::attribution(self, id));
        // After the record's own saves, and before the project's closing.
        let started = begun
            .daemon
            .call_in_order::<StepRunStarted>(Call::StartStepRun {
                project: begun.project.clone(),
                run: Box::new(StepRunStart {
                    session: begun.session.clone(),
                    step,
                    words: busy.into(),
                    requests,
                    author,
                    changes,
                }),
            });
        let wb = self.clone();
        self.task(async move {
            let started = started.await;
            if wb.project_path().as_deref() != Some(&begun.project) {
                return;
            }
            let refused = match started {
                Ok(StepRunStarted { run, inputs }) => {
                    if let Some(inputs) = inputs {
                        wb.guide.links.update(|l| l.update(Ok(inputs)));
                    }
                    match run {
                        Some(run) => return wb.guided_follow(run),
                        None => None,
                    }
                }
                Err(err) => Some(plain_error(&err)),
            };
            let ours = |wb: &Workbench| {
                wb.with_quick_untracked(|q| q.run_no == begun.run_no && still_busy(q).is_some())
                    == Some(true)
            };
            if !ours(&wb) {
                return;
            }
            if refused.is_some() && wb.guided_session_gone(&begun.session).await {
                if ours(&wb) {
                    wb.guided_stopped(Some(step.unwrap_or(GuidedStepId::Samples)));
                }
                return;
            }
            wb.update_quick(|q| {
                over(q);
                q.error = refused.clone();
            });
            if let Some(id) = step {
                let why = refused.as_deref();
                let why = why.unwrap_or("The Guide needs its input files before it can run.");
                ai_work::failed(&wb, id, why);
            }
        });
    }

    /// What the background program says of the project's run: it began, is
    /// being stopped, or has ended. It may say so more than once, and the
    /// end can come before the answer to the start.
    pub(crate) fn guided_follow(&self, run: StepRun) {
        let read = self.with_quick_untracked(|q| q.card_read && q.analysis.is_some());
        match read {
            Some(true) => self.guided_take(run, false),
            Some(false) => self.update_quick(|q| {
                q.runs.told = Runs::later(q.runs.told.take(), Some(run));
            }),
            None => {}
        }
    }

    /// The project opened, or its connection is back: joins its run, or
    /// says how that one ended.
    pub(crate) fn guided_join(&self, run: Option<StepRun>) {
        let mut told = None;
        self.update_quick(|q| told = q.runs.told.take());
        if let Some(run) = Runs::later(run, told) {
            self.guided_take(run, true);
        }
    }

    fn guided_take(&self, run: StepRun, opening: bool) {
        let Some((settled, was_unsaved, waiting, known)) = self.with_quick_untracked(|q| {
            (
                q.runs.settled(&run),
                q.runs.ended.as_ref().is_some_and(|(id, _)| *id == run.id),
                still_busy(q).is_some() && q.runs.id.is_none(),
                q.runs.id.as_ref() == Some(&run.id),
            )
        }) else {
            return;
        };
        if settled {
            return;
        }
        let Some(end) = run.end.clone() else {
            return self.guided_join_running(&run, opening);
        };
        let shown = if was_unsaved {
            Shown::Late
        } else if known || waiting || !opening {
            Shown::Followed
        } else {
            Shown::Opened
        };
        self.update_quick(|q| {
            q.runs.ended = Some((run.id.clone(), end.unwritten.is_none()));
            if shown != Shown::Late {
                q.runs.id = Some(run.id.clone());
            }
        });
        let at_ms = now_ms() - end.ago_ms as i64;
        let wb = self.clone();
        self.task(async move {
            if wb.guided_read_result(&run, &end).await {
                wb.guided_show_end(&run, end, at_ms, shown);
            }
        });
    }

    /// Follows a run that goes on: this window's own, or one it finds.
    fn guided_join_running(&self, run: &StepRun, opening: bool) {
        let place = run.step.unwrap_or(GuidedStepId::Samples);
        let mut joined = false;
        self.update_quick(|q| {
            let ours = still_busy(q).is_some() && q.runs.id.as_ref().is_none_or(|id| *id == run.id);
            q.runs.id = Some(run.id.clone());
            if !ours {
                joined = true;
                clear_words(q);
                // Whatever else this window waited for in R comes to nothing.
                q.run_no += 1;
                q.work = Some(Work {
                    step: run.step,
                    started_ms: now_ms() - run.elapsed_ms as i64,
                    words: run.words.clone(),
                    session: Some(run.session.clone()),
                    run: true,
                    carried: true,
                });
                q.busy = Some(run.words.clone());
                q.running = Some((run.session.clone(), Some(place)));
                q.stop = Stop::No;
                if opening {
                    q.step_open = Some(place);
                }
            }
            if run.stopping {
                q.stop = Stop::Stopping;
            }
        });
        if joined {
            crate::missing_packages::guide_ran(self, place);
        }
    }

    /// Reads the record again when the run has written into it, after this
    /// window's own saves. `false` when it couldn't, or the project closed.
    async fn guided_read_result(&self, run: &StepRun, end: &StepRunEnd) -> bool {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return false;
        };
        let place = run.step.unwrap_or(GuidedStepId::Samples);
        if end.unwritten.is_some() {
            return true;
        }
        // One that failed or lost its R may have put its old results away.
        let result = matches!(end.how, StepRunHow::Finished | StepRunHow::Stopped);
        loop {
            let before = self.guided_analysis();
            if before
                .as_ref()
                .is_some_and(|a| written(a, place, &run.id).is_some())
            {
                return true;
            }
            let read = daemon
                .call_in_order::<GuidedAnalysis>(Call::GuidedRead {
                    project: project.clone(),
                })
                .await;
            if self.project_path().as_deref() != Some(&project) {
                return false;
            }
            match read {
                Ok(mut analysis) => {
                    // Changed here meanwhile: that is saved by now, and
                    // read with the next.
                    let changing =
                        self.with_quick_untracked(|q| q.guide_draft.is_some()) == Some(true);
                    if changing || self.guided_analysis() != before {
                        timer(READ_AGAIN).await;
                        continue;
                    }
                    analysis.add_missing_steps();
                    crate::quick::single_cell::pathways::outdate_legacy(&mut analysis);
                    self.update_quick(|q| q.analysis = Some(analysis.clone()));
                    self.qpcr_take(&analysis);
                    self.blots_take(&analysis);
                    return true;
                }
                Err(_) if !result => return true,
                Err(err) => {
                    self.update_quick(|q| {
                        over(q);
                        q.error = Some(format!("The analysis can't be read: {err:#}"));
                    });
                    return false;
                }
            }
        }
    }

    /// The run has ended, and its result is in the record: shows it.
    fn guided_show_end(&self, run: &StepRun, end: StepRunEnd, at_ms: i64, shown: Shown) {
        let id = run.step;
        let place = id.unwrap_or(GuidedStepId::Samples);
        let how = end.how;
        let opened = shown == Shown::Opened;
        // Another Mac's run may have begun while the record was read.
        let latest = self.with_quick_untracked(|q| q.runs.id.as_ref() == Some(&run.id));
        let idle = self.with_quick_untracked(|q| still_busy(q).is_none());
        if latest != Some(true) || shown == Shown::Late && idle != Some(true) {
            self.guide.figures.invalidate(place);
            return self.guided_take_tables(end.tables, place, &run.id);
        }
        if let Some(why) = end.unwritten {
            let name = ai_work::name_in(self, place);
            let error = format!(
                "{name} ended, but its result isn't saved yet: {why} Sandhill tries again when \
                 you open this project."
            );
            self.update_quick(|q| {
                over(q);
                if opened {
                    q.step_open = Some(place);
                }
                q.error = Some(error.clone());
                q.runs.keeps(&error, opened);
            });
            if let Some(id) = id {
                ai_work::failed(self, id, &error);
            }
            return self.guided_load_owed();
        }
        self.update_quick(|q| {
            over(q);
            q.made = true;
            if opened {
                q.step_open = Some(place);
            }
        });
        self.guide.figures.invalidate(place);
        let compared = (run.clone(), end.clone());
        match how {
            StepRunHow::Finished => {
                if place == GuidedStepId::Samples {
                    self.guide.links.update(|l| l.reread_matrices = false);
                    // The samples just read, with their cells and genes, in R.
                    self.guided_sync_samples(false);
                }
                if !opened {
                    self.sc_step_kept(place);
                }
                self.guided_take_tables(end.tables, place, &run.id);
                if let Some(id) = id {
                    let ended = self
                        .guided_analysis()
                        .map_or(Ok(()), |a| step_result::ended(&a, id));
                    match ended {
                        Ok(()) if opened => self.update_quick(|q| {
                            q.back = Some(Back { step: id, at_ms });
                        }),
                        Ok(()) => {
                            let name = ai_work::name_in(self, id);
                            let took = end.took_ms as i64;
                            self.notice.notice(finished_notice(name, took));
                            ai_work::finished(self, id);
                        }
                        Err(why) => ai_work::failed(self, id, &why),
                    }
                }
            }
            StepRunHow::Stopped => {
                if let Some(step) = id {
                    let after_ms = end.took_ms as i64;
                    let halted = Halted {
                        step,
                        after_ms,
                        together: !end.straight,
                    };
                    self.update_quick(|q| q.halted = Some(halted));
                    ai_work::failed(self, step, STOPPED);
                }
            }
            StepRunHow::Failed => {
                let error = end
                    .error
                    .unwrap_or_else(|| "The step did not finish.".into());
                self.update_quick(|q| {
                    q.missing_packages = end
                        .problem
                        .as_ref()
                        .map(|p| p.missing_packages.clone())
                        .unwrap_or_default();
                    q.problem = end.problem.clone();
                    q.error = Some(error.clone());
                    q.runs.keeps(&error, opened);
                });
                if let Some(id) = id {
                    ai_work::failed(self, id, &error);
                }
            }
            StepRunHow::KernelEnded | StepRunHow::Unfinished => {
                let language = self.guided_language();
                self.update_quick(|q| {
                    if how == StepRunHow::KernelEnded
                        && q.loaded_in.as_deref() == Some(&run.session)
                    {
                        q.loaded_in = None;
                        q.rerun = None;
                    }
                    q.stopped = Some(Stopped {
                        language,
                        step: Some(place),
                        at_ms: opened.then_some(at_ms),
                        lost: how == StepRunHow::Unfinished,
                    });
                });
                if let Some(id) = id {
                    ai_work::failed(self, id, SESSION_ENDED);
                }
            }
        }
        self.guided_load_owed();
        if opened && !self.guide_selected() {
            self.update_quick(|q| q.runs.unseen = Some(run.id.clone()));
        } else {
            self.guided_seen(run.id.clone());
        }
        // Last: what follows it is a run of its own.
        self.bench_compared(&compared.0, &compared.1);
    }

    /// The tables a run made, which are on the project's list already.
    fn guided_take_tables(&self, tables: Vec<QuickTable>, place: GuidedStepId, run: &str) {
        if tables.is_empty() {
            return;
        }
        self.update_quick(|q| {
            let number = q.analysis.as_ref().and_then(|a| written(a, place, run));
            q.card.written = q.card.written.max(number);
            for table in tables {
                card::merge(&mut q.card, &table);
                q.tables.retain(|t| t.name != table.name);
                q.tables.push(table);
            }
        });
    }

    /// The Guide's R is taken up with a run that the project joined: the
    /// tables wait until it has ended.
    pub(crate) fn guided_load_later(&self) -> bool {
        let mut waits = false;
        self.update_quick(|q| {
            waits = still_busy(q).is_some();
            q.runs.load_owed |= waits;
        });
        waits
    }

    fn guided_load_owed(&self) {
        let mut session = None;
        self.update_quick(|q| {
            if std::mem::take(&mut q.runs.load_owed) {
                session = q.loaded_in.clone();
            }
        });
        if let Some(session) = session {
            self.quick_load(session, TableLoad::All);
        }
    }

    /// The connection ended under a run that goes on there.
    pub(crate) fn guided_connection_lost(&self) {
        self.update_quick(|q| {
            if still_busy(q).is_some() {
                over(q);
                q.error = Some(
                    "The connection ended. The step goes on without it: open this project \
                     again to follow it."
                        .into(),
                );
            }
        });
    }

    /// The Guide comes to the front, and shows how the run ended.
    pub(crate) fn guided_now_seen(&self) {
        let unseen = self.with_quick_untracked(|q| q.runs.unseen.clone());
        if let Some(run) = unseen.flatten() {
            self.update_quick(|q| q.runs.unseen = None);
            self.guided_seen(run);
        }
    }

    /// Its end has been shown: the background program forgets the run. Not
    /// as the project closes: then it is shown when that opens again.
    fn guided_seen(&self, run: String) {
        if self.with_quick_untracked(|q| q.closing) == Some(false)
            && let (Some(daemon), Some(project)) = (self.daemon(), self.project_path())
        {
            daemon.fire(Call::SeenStepRun { project, run });
        }
    }

    /// Stop, for a run that the background program carries: told once it
    /// has the run, it sees to the rest.
    pub(super) fn guided_stop_carried(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let wb = self.clone();
        self.task(async move {
            loop {
                let going = wb.with_quick_untracked(|q| {
                    (q.stop == Stop::Stopping && still_busy(q).is_some()).then(|| q.runs.id.clone())
                });
                let Some(run) = going.flatten() else {
                    return;
                };
                if let Some(run) = run {
                    let project = project.clone();
                    let stop = Call::StopStepRun { project, run };
                    if daemon.call::<Value>(stop).await.is_ok() {
                        return;
                    }
                    timer(super::stopped::STOP_AGAIN).await;
                } else {
                    // A short step would be done before a longer wait is.
                    timer(NUMBER_AGAIN).await;
                }
            }
        });
    }

    /// Stop Kernels and Close: the step stops too, and its R or Python
    /// (returned) ends. On its way, in order, when this returns.
    pub(crate) fn guided_stop_and_leave(&self) -> Option<String> {
        let (daemon, project) = (self.daemon()?, self.project_path()?);
        let (session, run) = self
            .with_quick_untracked(|q| {
                let work = q.work.as_ref().filter(|work| work.carried)?;
                Some((work.session.clone()?, q.runs.id.clone()))
            })
            .flatten()?;
        if let Some(run) = run {
            let _sent = daemon.call_in_order::<Value>(Call::StopStepRun { project, run });
        }
        Some(session)
    }
}

/// The number that `run` wrote its result under, once the record has it.
fn written(analysis: &GuidedAnalysis, place: GuidedStepId, run: &str) -> Option<u64> {
    let written = step_result::step(analysis, place)?.written.as_ref()?;
    (written.run.as_deref() == Some(run)).then_some(written.number)
}

/// The run that the Guide followed is over.
fn over(q: &mut Quick) {
    if still_busy(q).is_none() {
        return;
    }
    q.busy = q.runs.after.take();
    q.running = None;
    q.progress = None;
    q.phase = None;
    q.work = None;
    q.stop = Stop::No;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(id: &str, unwritten: Option<Option<&str>>) -> StepRun {
        StepRun {
            id: id.into(),
            session: "r".into(),
            step: Some(GuidedStepId::Quality),
            words: "Checking cell quality…".into(),
            elapsed_ms: 1000,
            stopping: false,
            requests: Vec::new(),
            end: unwritten.map(|unwritten| StepRunEnd {
                how: StepRunHow::Finished,
                ago_ms: 0,
                took_ms: 1000,
                error: None,
                problem: None,
                blot_figure: None,
                tables: Vec::new(),
                unwritten: unwritten.map(str::to_owned),
                straight: false,
            }),
        }
    }

    /// The answer to a start can come after the run's end, and what comes
    /// twice counts once; only a result that couldn't be saved can still
    /// come.
    #[test]
    fn a_run_ends_once_whatever_order_it_is_told_in() {
        let (going, ended) = (run("a", None), run("a", Some(None)));
        let unsaved = run("a", Some(Some("The disk is full.")));
        let mut runs = Runs::default();
        assert!(!runs.settled(&going) && !runs.settled(&ended));
        runs.ended = Some(("a".into(), true));
        assert!(runs.settled(&going) && runs.settled(&ended));
        assert!(!runs.settled(&run("b", None)));
        runs.ended = Some(("a".into(), false));
        assert!(runs.settled(&going));
        assert!(!runs.settled(&unsaved) && !runs.settled(&ended));

        let later = |a: &StepRun, b: &StepRun| Runs::later(Some(a.clone()), Some(b.clone()));
        assert_eq!(later(&going, &ended), Some(ended.clone()));
        assert_eq!(later(&ended, &going), Some(ended.clone()));
        assert_eq!(later(&ended, &run("b", None)), Some(run("b", None)));
        assert_eq!(Runs::later(None, Some(going.clone())), Some(going.clone()));
        assert_eq!(Runs::later(Some(going.clone()), None), Some(going));
    }

    #[test]
    fn the_time_says_its_day_once_that_is_over() {
        let now = now_ms();
        let shown = at(now);
        assert!(shown.starts_with("at ") && shown.len() == "at 22:14".len());
        let earlier = at(now - 3 * 24 * 3_600_000);
        assert!(earlier.contains(" on "), "{earlier}");
        let back = Back {
            step: GuidedStepId::Quality,
            at_ms: now,
        };
        assert_eq!(
            back.finished(),
            format!("Finished {shown}, while this project was closed.")
        );
    }

    /// A step that joined says what goes on; R's start is said after it.
    #[test]
    fn a_joined_steps_words_come_before_rs_start() {
        let work = |carried| {
            Some(Work {
                step: Some(GuidedStepId::Quality),
                started_ms: 0,
                words: "Checking cell quality…".into(),
                session: Some("r".into()),
                run: true,
                carried,
            })
        };
        let mut q = Quick {
            work: work(true),
            ..Quick::default()
        };
        starts(&mut q, "Starting R…");
        assert_eq!(q.busy.as_deref(), Some("Checking cell quality…"));
        over(&mut q);
        assert_eq!(q.busy.as_deref(), Some("Starting R…"));
        // Nothing of the run is left to end, and R still starts.
        over(&mut q);
        assert_eq!(q.busy.as_deref(), Some("Starting R…"));
        assert!(started(&mut q, "Starting R…"));
        assert_eq!(q.busy, None);
        assert!(!started(&mut q, "Starting R…"));

        q.work = work(true);
        starts(&mut q, "Starting R…");
        assert!(started(&mut q, "Starting R…"));
        assert_eq!(q.busy.as_deref(), Some("Checking cell quality…"));
        over(&mut q);
        assert_eq!(q.busy, None);
    }
}
