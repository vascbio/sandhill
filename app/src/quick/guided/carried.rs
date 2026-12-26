//! A step that the background program carries to its end (Juanjose,
//! 2026-12-23, Q1801 A, `docs/design/done/guide-background-plan.md`). The window
//! hands the whole run over, follows it, and joins one that runs already
//! when the project opens. It writes nothing of the result: told that the
//! run has ended, it reads the record again.

use std::time::Duration;

use nsh_core::prelude::timer;
use sandhill_daemon::quick::approved::{SESSION_ENDED, STOPPED};
use sandhill_daemon::quick::{card, step_kept, step_result};
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedStepId, QuickRequest, QuickTable, StepRun, StepRunEnd, StepRunHow,
    StepRunKind, StepRunStart, StepRunStarted, StepRunWork,
};
use serde_json::Value;

use super::run::{Begin, finished_notice};
use super::running::{Phase, Stop, Work};
use super::signal_figures::{Asked, Saving};
use super::stopped::{Halted, Stopped};
use super::{ai_plans, ai_work};
use crate::quick::{Quick, TableLoad, plain_error};
use crate::workbench::{Workbench, now_ms};

/// How soon a record that is being changed is read once more.
const READ_AGAIN: Duration = Duration::from_millis(50);
/// How often a Stop is sent again while its run goes on.
const STOP_AGAIN: Duration = Duration::from_millis(500);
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
    /// The last one whose first part this window has taken over.
    taken: Option<String>,
    /// The figure from the Signal that this window asked for.
    pub(super) figure: Option<Asked>,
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
    /// Why the background program doesn't say what goes on in the project,
    /// as when a newer Sandhill began its step.
    refused: Option<String>,
    /// The steps whose missing figures can be drawn from their tables, once
    /// the background program has said it (`undrawn`).
    pub(super) drawable: Option<Vec<GuidedStepId>>,
}

impl Runs {
    /// Before the record is read again (the project opens, or its
    /// connection is back). What it followed until then it still knows.
    pub fn restart(&mut self) {
        *self = Self {
            id: self.id.take(),
            figure: self.figure.take(),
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
    q.runs.failed.clone().or_else(|| q.runs.refused.clone())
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

/// A run as a window hands it over.
#[derive(Clone)]
pub(super) struct Handed {
    /// `None` for samples that are read, and for figures of several steps.
    pub step: Option<GuidedStepId>,
    /// What the page says meanwhile.
    pub words: String,
    pub requests: Vec<QuickRequest>,
    pub work: StepRunWork,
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
        self.guided_hand_over(Handed {
            step,
            words: busy.into(),
            requests,
            work: StepRunWork::Step,
        });
    }

    /// The same for new cutoffs, figures drawn again and the Signal's.
    pub(super) fn guided_hand_over(&self, handed: Handed) {
        self.guided_hands(handed, false);
    }

    /// `again`: its R or Python was started again for it already.
    fn guided_hands(&self, handed: Handed, again: bool) {
        let kind = handed.work.kind();
        let begun = match self.guided_begin(handed.step, &handed.words, Some(kind)) {
            Begin::Go(begun) => begun,
            Begin::Again => {
                return self
                    .guided_begin_again(handed.step, move |wb| wb.guided_hands(handed, true));
            }
            Begin::No => return,
        };
        let Handed {
            step,
            words,
            requests,
            work,
        } = handed.clone();
        let own = step.filter(|_| kind.is_step());
        if own.is_some_and(|id| id != GuidedStepId::Samples) {
            crate::step_news::ask_once();
        }
        let (author, changes) =
            own.map_or_else(Default::default, |id| ai_work::attribution(self, id));
        // What the figures after a step's tables are prepared from.
        let draws = own.is_some_and(|id| {
            let kind = self.with_quick_untracked(|q| q.analysis.as_ref().map(|a| a.kind));
            (kind.flatten()).is_some_and(|kind| step_kept::two_parts(kind, id))
        });
        let card = self.with_quick_untracked(|q| draws.then(|| Box::new(q.card.clone())));
        let checks = if draws && own == Some(GuidedStepId::Changed) {
            self.guided_sample_checks()
        } else {
            Vec::new()
        };
        let run = Box::new(StepRunStart {
            session: begun.session.clone(),
            step,
            words,
            work,
            requests,
            card: card.flatten(),
            checks,
            author,
            changes,
        });
        debug_assert!(
            run.author.is_none()
                || ai_work::as_planned(self, |plans| ai_plans::as_planned(plans, &run)),
            "an approved step asks for something else than its plan: {run:?}"
        );
        // After the record's own saves, and before the project's closing.
        let started = begun
            .daemon
            .call_in_order::<StepRunStarted>(Call::StartStepRun {
                project: begun.project.clone(),
                run,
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
                let stops = wb.with_quick_untracked(|q| q.stop == Stop::Stopping) == Some(true);
                if ours(&wb) && !again && !stops {
                    // It had stopped before the run, which hasn't begun: as
                    // Run does for one that is known to have.
                    wb.guided_stopped(None);
                    wb.guided_begin_again(step, move |wb| wb.guided_hands(handed, true));
                } else if ours(&wb) {
                    let step = step.or(kind.is_step().then_some(GuidedStepId::Samples));
                    let language = wb.guided_language().label();
                    wb.guided_stopped(step.filter(|_| kind.is_step()));
                    if !kind.is_step() {
                        wb.guided_undone(undone(kind, false, &format!("{language} stopped")));
                    }
                }
                return;
            }
            wb.update_quick(over);
            if kind == StepRunKind::Missing {
                // Refused when the tables have changed: the page says so.
                wb.guided_ask_drawable();
            }
            if let Some(why) = &refused {
                wb.guided_undone(why.clone());
            } else {
                wb.update_quick(|q| q.error = None);
            }
            if let Some(id) = own {
                let why = refused.as_deref();
                let why = why.unwrap_or("The Guide needs its input files before it can run.");
                ai_work::couldnt_begin(&wb, id, why);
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

    /// The background program doesn't say what goes on in the project, for
    /// the reason `why`.
    pub(crate) fn guided_refused(&self, why: String) {
        self.update_quick(|q| {
            q.runs.refused = Some(why.clone());
            q.error = Some(why);
        });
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
            if wb.guided_read_result(&run).await {
                wb.guided_show_end(&run, end, at_ms, shown);
            }
        });
    }

    /// Follows a run that goes on: this window's own, or one it finds.
    fn guided_join_running(&self, run: &StepRun, opening: bool) {
        let place = place(run);
        let phase = run.phase.as_ref();
        let phase = phase.map(|phase| Phase::new(&phase.name, phase.done, phase.total));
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
                    kind: run.kind,
                    carried: true,
                    first: run.first.is_some(),
                });
                q.busy = Some(run.words.clone());
                q.running = Some((run.session.clone(), place));
                q.phase.clone_from(&phase);
                q.stop = Stop::No;
                if opening && place.is_some() {
                    q.step_open = place;
                }
            } else if let Some(work) = q.work.as_mut() {
                work.first = run.first.is_some();
                // What R says of a request meanwhile goes with it.
                let next = work.words != run.words;
                if next {
                    work.words.clone_from(&run.words);
                    q.busy = Some(run.words.clone());
                    q.progress = None;
                }
                if next || phase.is_some() {
                    q.phase.clone_from(&phase);
                }
            }
            if run.stopping {
                q.stop = Stop::Stopping;
            }
        });
        if joined && let Some(place) = place {
            crate::missing_packages::guide_ran(self, place);
        }
        let taken = self.with_quick_untracked(|q| q.runs.taken.as_ref() == Some(&run.id));
        if run.first.is_some() && taken == Some(false) {
            let (wb, run) = (self.clone(), run.clone());
            self.task(async move {
                if wb.guided_read_result(&run).await {
                    wb.guided_take_first(&run);
                }
            });
        }
    }

    /// The first part of a run in two is in the project: its tables, or the
    /// new cutoffs with their figures. Figures are still drawn.
    fn guided_take_first(&self, run: &StepRun) {
        let Some(first) = &run.first else {
            return;
        };
        let mut session = None;
        self.update_quick(|q| {
            if q.runs.taken.as_ref() == Some(&run.id) {
                return;
            }
            q.runs.taken = Some(run.id.clone());
            q.made = true;
            let marks = [run.id.clone(), step_result::tables_mark(&run.id)];
            let number = q
                .analysis
                .as_ref()
                .and_then(|a| marks.iter().find_map(|mark| written(a, mark)));
            q.card.written = q.card.written.max(number);
            card::take_first(&mut q.card, first);
            let made = first.differential.iter().map(|output| &output.table);
            for table in made.chain(&first.tables) {
                q.tables.retain(|t| t.name != table.name);
                q.tables.push(table.clone());
            }
            session = Some(run.session.clone());
        });
        let Some(session) = session else {
            return;
        };
        if let Some(place) = place(run) {
            self.guide.figures.invalidate(place);
        }
        if run.kind == StepRunKind::Cutoffs {
            // The tables of changed genes that are open.
            self.side.data.finished(self, &session);
        }
    }

    /// Reads the record again when the run has written into it, after this
    /// window's own saves. `false` when it couldn't, or the project closed.
    async fn guided_read_result(&self, run: &StepRun) -> bool {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return false;
        };
        let end = run.end.as_ref();
        if end.is_some_and(|end| end.unwritten.is_some()) {
            return true;
        }
        // One that failed or lost its R may have put its old results away.
        let result = end.is_some_and(|end| {
            run.kind.is_step() && matches!(end.how, StepRunHow::Finished | StepRunHow::Stopped)
        });
        loop {
            let before = self.guided_analysis();
            let there = |a: &GuidedAnalysis| {
                let first = || written(a, &step_result::tables_mark(&run.id));
                written(a, &run.id).is_some() || end.is_none() && first().is_some()
            };
            if before.as_ref().is_some_and(there) {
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
        // The step's own run, not a change to what it made.
        let own = run.step.filter(|_| run.kind.is_step());
        let place = place(run);
        let how = end.how;
        let opened = shown == Shown::Opened;
        self.guided_take_first(run);
        for (step, _) in &end.figures {
            self.guide.figures.invalidate(*step);
        }
        if let Some(place) = place {
            self.guide.figures.invalidate(place);
        }
        // Another Mac's run may have begun while the record was read.
        let latest = self.with_quick_untracked(|q| q.runs.id.as_ref() == Some(&run.id));
        let idle = self.with_quick_untracked(|q| still_busy(q).is_none());
        if latest != Some(true) || shown == Shown::Late && idle != Some(true) {
            return self.guided_take_tables(end.tables, &run.id);
        }
        if let Some(why) = end.unwritten {
            let what = match (run.kind, place) {
                (StepRunKind::Step, Some(place)) => {
                    let name = ai_work::name_in(self, place);
                    format!("{name} ended, but its result isn't saved yet")
                }
                (StepRunKind::Cutoffs, _) => {
                    "The new cutoffs and their figures aren't saved yet".into()
                }
                (StepRunKind::Figure, _) => "The figure isn't saved yet".into(),
                (StepRunKind::Missing, _) => "The missing figures aren't saved yet".into(),
                _ => "The figures drawn again aren't saved yet".to_string(),
            };
            let error = format!("{what}: {why} Sandhill tries again when you open this project.");
            self.update_quick(|q| {
                over(q);
                if opened && place.is_some() {
                    q.step_open = place;
                }
                q.runs.keeps(&error, opened);
            });
            self.guided_undone(error.clone());
            if let Some(id) = own {
                ai_work::failed(self, id, &error);
            }
            return self.guided_load_owed();
        }
        self.update_quick(|q| {
            over(q);
            q.made = true;
            if opened && place.is_some() {
                q.step_open = place;
            }
        });
        let compared = (run.clone(), end.clone());
        let first = run.first.is_some();
        match how {
            StepRunHow::Finished => {
                if place == Some(GuidedStepId::Samples) {
                    self.guide.links.update(|l| l.reread_matrices = false);
                    // The samples just read, with their cells and genes, in R.
                    self.guided_sync_samples(false);
                }
                if let Some(place) = place
                    && !opened
                {
                    self.sc_step_kept(place);
                }
                let took = end.took_ms as i64;
                self.guided_take_tables(end.tables, &run.id);
                if let Some(id) = own {
                    let ended = self
                        .guided_analysis()
                        .map_or(Ok(()), |a| step_result::ended(&a, id));
                    match ended {
                        Ok(()) if opened => self.update_quick(|q| {
                            q.back = Some(Back { step: id, at_ms });
                        }),
                        Ok(()) => {
                            let name = ai_work::name_in(self, id);
                            self.notice.notice(finished_notice(name, took));
                            ai_work::finished(self, id);
                        }
                        Err(why) => ai_work::failed(self, id, &why),
                    }
                }
                if run.kind == StepRunKind::Cutoffs
                    && !opened
                    && let Some(place) = place
                {
                    let name = ai_work::name_in(self, place);
                    self.notice.notice(finished_notice(name, took));
                }
                if let Some((_, file)) = end.figures.first()
                    && run.kind == StepRunKind::Figure
                {
                    self.guided_view_drawn(file);
                }
            }
            StepRunHow::Stopped => {
                if let Some(step) = own {
                    let after_ms = end.took_ms as i64;
                    let halted = Halted {
                        step,
                        after_ms,
                        together: !end.straight,
                        tables: first,
                    };
                    self.update_quick(|q| q.halted = Some(halted));
                    ai_work::failed(self, step, STOPPED);
                } else if !run.kind.is_step() {
                    if self.guided_asked_figure().is_some() {
                        self.signal.inner().saving.set(None);
                    }
                    self.notice.notice(undone(run.kind, first, "Stopped"));
                }
            }
            StepRunHow::Failed => {
                let error = end
                    .error
                    .unwrap_or_else(|| "The step did not finish.".into());
                let asked = self.with_quick_untracked(|q| q.runs.figure.is_some());
                self.update_quick(|q| {
                    if asked != Some(true) {
                        q.missing_packages = end
                            .problem
                            .as_ref()
                            .map(|p| p.missing_packages.clone())
                            .unwrap_or_default();
                        q.problem = end.problem.clone();
                        q.runs.keeps(&error, opened);
                    }
                });
                self.guided_undone(error.clone());
                if let Some(id) = own {
                    ai_work::failed(self, id, &error);
                }
            }
            StepRunHow::KernelEnded | StepRunHow::Unfinished => {
                let language = self.guided_language();
                let lost = how == StepRunHow::Unfinished;
                self.update_quick(|q| {
                    if !lost && q.loaded_in.as_deref() == Some(&run.session) {
                        q.loaded_in = None;
                        q.rerun = None;
                    }
                    q.stopped = Some(Stopped {
                        language,
                        step: place.filter(|_| run.kind.is_step()),
                        at_ms: opened.then_some(at_ms),
                        lost,
                        tables: first,
                    });
                });
                if let Some(id) = own {
                    ai_work::failed(self, id, SESSION_ENDED);
                }
                if !run.kind.is_step() {
                    let what = if lost { "was interrupted" } else { "stopped" };
                    let what = format!("{} {what}", language.label());
                    let error = undone(run.kind, first, &what);
                    self.update_quick(|q| q.runs.keeps(&error, opened));
                    self.guided_undone(error);
                }
            }
        }
        self.guided_load_owed();
        self.guided_ask_drawable();
        if opened && !self.guide_selected() {
            self.update_quick(|q| q.runs.unseen = Some(run.id.clone()));
        } else {
            self.guided_seen(run.id.clone());
        }
        // Last: what follows it is a run of its own.
        if run.kind.is_step() {
            self.bench_compared(&compared.0, &compared.1);
        }
    }

    /// Says what went wrong: in the Signal of a figure asked for there, on
    /// the page of anything else.
    fn guided_undone(&self, error: String) {
        if self.guided_asked_figure().is_some() {
            self.signal.inner().saving.set(Some(Saving::Failed(error)));
        } else {
            self.update_quick(|q| q.error = Some(error.clone()));
        }
    }

    /// The figure that this window asked for in the Signal, once.
    pub(super) fn guided_asked_figure(&self) -> Option<Asked> {
        let mut asked = None;
        self.update_quick(|q| asked = q.runs.figure.take());
        asked
    }

    /// The tables a run made, which are on the project's list already.
    fn guided_take_tables(&self, tables: Vec<QuickTable>, run: &str) {
        if tables.is_empty() {
            return;
        }
        self.update_quick(|q| {
            let number = q.analysis.as_ref().and_then(|a| written(a, run));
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
        let more = ai_work::goes_on_after(self);
        self.update_quick(|q| {
            if still_busy(q).is_some() {
                over(q);
                let goes_on = if more {
                    "The connection ended. The step goes on without it, and those after it with \
                     the choices made so far: open this project again to follow them."
                } else {
                    "The connection ended. The step goes on without it: open this project \
                     again to follow it."
                };
                q.error = Some(goes_on.into());
            }
        });
    }

    /// The Guide comes to the front, and shows how the run ended.
    pub(crate) fn guided_now_seen(&self) {
        self.guided_ask_drawable();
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
                    timer(STOP_AGAIN).await;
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
        ai_work::stopped_on_leaving(self);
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

/// The step whose page a run is on; none for figures of several steps, or
/// one from the Signal.
fn place(run: &StepRun) -> Option<GuidedStepId> {
    match run.kind {
        StepRunKind::Step => Some(run.step.unwrap_or(GuidedStepId::Samples)),
        StepRunKind::Cutoffs | StepRunKind::Missing => run.step,
        StepRunKind::Redraw | StepRunKind::Figure => None,
    }
}

/// What became of figures that change by themselves, or of new cutoffs,
/// when `what` happened to them ("R stopped"): `first` when the cutoffs
/// were in, with their own figures.
fn undone(kind: StepRunKind, first: bool, what: &str) -> String {
    let when = if what == "Stopped" {
        ""
    } else {
        match kind {
            StepRunKind::Figure => " before the figure was drawn",
            StepRunKind::Cutoffs if !first => " before the new cutoffs were in",
            StepRunKind::Missing => " while the missing figures were drawn",
            _ => " while the figures were drawn again",
        }
    };
    let stays = match kind {
        StepRunKind::Figure => "The figure wasn’t kept.",
        StepRunKind::Cutoffs if !first => "The cutoffs and the figures stay as they were.",
        StepRunKind::Missing => "Those drawn by then stay.",
        _ => "The figures not drawn yet stay as they were.",
    };
    format!("{what}{when}. {stays}")
}

/// The number of the write that a run left under `mark`, once the record
/// has it.
fn written(analysis: &GuidedAnalysis, mark: &str) -> Option<u64> {
    let mut all = analysis.steps.iter().filter_map(|s| s.written.as_ref());
    let written = all.find(|written| written.run.as_deref() == Some(mark))?;
    Some(written.number)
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
            kind: Default::default(),
            words: "Checking cell quality…".into(),
            phase: None,
            elapsed_ms: 1000,
            stopping: false,
            requests: Vec::new(),
            first: None,
            end: unwritten.map(|unwritten| StepRunEnd {
                how: StepRunHow::Finished,
                ago_ms: 0,
                took_ms: 1000,
                error: None,
                problem: None,
                blot_figure: None,
                tables: Vec::new(),
                figures: Vec::new(),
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
                kind: StepRunKind::Step,
                carried,
                first: false,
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

    #[test]
    fn what_changes_by_itself_says_what_stays() {
        let says = |kind, first, what| undone(kind, first, what);
        assert_eq!(
            says(StepRunKind::Cutoffs, false, "Stopped"),
            "Stopped. The cutoffs and the figures stay as they were."
        );
        let again = "Stopped. The figures not drawn yet stay as they were.";
        assert_eq!(says(StepRunKind::Cutoffs, true, "Stopped"), again);
        assert_eq!(says(StepRunKind::Redraw, false, "Stopped"), again);
        assert_eq!(
            says(StepRunKind::Missing, false, "Stopped"),
            "Stopped. Those drawn by then stay."
        );
        assert_eq!(
            says(StepRunKind::Missing, false, "R stopped"),
            "R stopped while the missing figures were drawn. Those drawn by then stay."
        );
        assert_eq!(
            says(StepRunKind::Figure, false, "R stopped"),
            "R stopped before the figure was drawn. The figure wasn’t kept."
        );
        assert_eq!(
            says(StepRunKind::Redraw, false, "R was interrupted"),
            "R was interrupted while the figures were drawn again. The figures not drawn yet \
             stay as they were."
        );
    }
}
