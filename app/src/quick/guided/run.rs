//! A guided analysis's steps on the workbench: saving the record, running
//! a step's requests in the project's R session, and each bulk step
//! (`app/src/quick/guided.rs`'s `impl Workbench`). Nothing here holds the
//! session across an await, and no closure given to `update_quick` reaches
//! the workbench again.

use std::cell::RefCell;
use std::rc::Rc;

use nsh_core::prelude::Signal;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedCheck, GuidedKind, GuidedLeftOut, GuidedOutcome,
    GuidedReportWritten, GuidedStatus, GuidedStepId, Known, QuickCardTable, QuickComparison,
    QuickCutoffs, QuickPlot, QuickRequest, QuickResult, StepRunKind, StepRunWork,
};

use sandhill_daemon::quick::figure_choices::{apply_factors_all, carry_options};
use sandhill_daemon::quick::step_figures;
use sandhill_daemon::quick::step_run::reads_input;

use super::carried::Handed;
use super::links;
use super::running::{Stop, Work};
use super::*;
use crate::quick::factors;
use crate::quick::pathways::{enrich_request, enrich_runs, typed_choices};
use crate::workbench::Workbench;

/// A run about to go to the Guide's R or Python.
pub(super) struct Begun {
    pub daemon: Rc<crate::daemon::Daemon>,
    pub project: String,
    pub session: String,
    /// The Guide's latest run, by number: what comes back of an earlier one
    /// is dropped.
    pub run_no: u64,
}

/// Whether a run can begin.
pub(super) enum Begin {
    Go(Begun),
    /// The Guide's R or Python has stopped, or is still starting
    /// ([`Workbench::guided_begin_again`]).
    Again,
    No,
}

/// Refresh Changed genes tables that are already open or were made in
/// this session. Their R variable names stay the same for Data Explorer.
fn cutoff_tables(plots: &[QuickRequest], outputs: &[(String, String)]) -> Vec<QuickRequest> {
    outputs
        .iter()
        .filter_map(|(output, source)| {
            plots.iter().find_map(|request| match request {
                QuickRequest::Plot {
                    plot: QuickPlot::Volcano,
                    table,
                    settings,
                    ..
                } if table == source => Some(QuickRequest::Plot {
                    plot: QuickPlot::TopGenes,
                    table: table.clone(),
                    settings: settings.clone(),
                    output: Some(output.clone()),
                }),
                _ => None,
            })
        })
        .collect()
}

/// What a step asks the Guide's R or Python for, and what its page says
/// meanwhile. Made from the Guide alone, so that a card's Run can settle it
/// for a step that begins later (`ai_work::plans`).
#[derive(Debug, PartialEq)]
pub(crate) struct Asks {
    pub words: &'static str,
    pub requests: Vec<QuickRequest>,
}

const UNREAD: &str = "The count table hasn't loaded yet.";

/// Loads the count table again from `data/`, so a step never works on what
/// the Console changed, and restores the labels saved on the card.
pub(super) fn counts_loaded(q: &Quick) -> Option<(Vec<QuickRequest>, QuickCardTable)> {
    let table = counts_table(q)?.clone();
    let organism = q.card.organism.as_ref().and_then(Known::usable);
    let requests = counts_requests(&table, q.analysis.as_ref()?, organism.map(String::as_str));
    Some((requests, table))
}

/// A step's requests as last run and the project's colours, for the
/// figures' options to carry over when it runs again.
pub(super) fn options_before(
    q: &Quick,
    id: GuidedStepId,
) -> (Vec<QuickRequest>, Option<sandhill_proto::QuickColours>) {
    let before = q.analysis.as_ref().map(|analysis| {
        let step = step(analysis, id).map(|s| s.requests.clone());
        (step.unwrap_or_default(), analysis.figure_colours.clone())
    });
    before.unwrap_or_default()
}

pub(super) fn quality_asks(q: &Quick) -> Result<Asks, String> {
    let (mut requests, table) = counts_loaded(q).ok_or(UNREAD)?;
    requests.extend(quality_requests(q, &table));
    // Its figures keep their options and the project's colours.
    let (earlier, colours) = options_before(q, GuidedStepId::Quality);
    carry_options(&earlier, &mut requests, colours.as_ref());
    // And the factors their options colour and shape by (Q1363).
    apply_factors_all(&mut requests, factors(&q.card));
    Ok(Asks {
        words: "Checking the samples…",
        requests,
    })
}

fn typed(q: &Quick, pick: fn(&crate::quick::Inputs) -> Signal<String>) -> String {
    let typed = q.inputs.map(|inputs| pick(&inputs).get_untracked());
    typed.unwrap_or_default()
}

fn design_problem(q: &Quick, table: &QuickCardTable) -> Option<String> {
    let mut samples = usable(&table.samples)?;
    let excluded = left_out(q);
    samples.retain(|sample| !excluded.contains(sample));
    let (formula, reduced) = (typed(q, |i| i.formula), typed(q, |i| i.reduced));
    (q.de).selected_problem(&q.card, table, &formula, &reduced, &samples)
}

fn filter_problem(q: &Quick, table: &QuickCardTable) -> Option<&'static str> {
    let excluded = left_out(q);
    let samples = usable(&table.samples)?;
    let included = samples.iter().filter(|sample| !excluded.contains(sample));
    low_expression_filter(q, included.count()).err()
}

fn changed_with(
    q: &Quick,
    table: &QuickCardTable,
    taken: &mut Vec<String>,
) -> Option<QuickRequest> {
    let (formula, reduced) = (typed(q, |i| i.formula), typed(q, |i| i.reduced));
    changed_request(q, table, &formula, &reduced, &left_out(q), taken)
}

/// Its plots for each comparison follow (`step_figures`).
pub(super) fn changed_asks(q: &Quick) -> Result<Asks, String> {
    let (mut requests, table) = counts_loaded(q).ok_or(UNREAD)?;
    if let Some(problem) = design_problem(q, &table) {
        return Err(problem);
    }
    if let Some(problem) = filter_problem(q, &table) {
        return Err(problem.into());
    }
    let tables = q.card.tables.iter().map(|t| t.name.clone());
    let mut taken = tables
        .chain(q.outputs.iter().map(|(n, _)| n.clone()))
        .collect();
    let request = changed_with(q, &table, &mut taken);
    requests.push(request.ok_or("Choose at least one comparison first.")?);
    Ok(Asks {
        words: "Finding changed genes…",
        requests,
    })
}

fn save_request(project: &str, analysis: GuidedAnalysis) -> Call {
    Call::GuidedSave {
        project: project.to_owned(),
        analysis: Box::new(analysis),
    }
}

fn edit_record(q: &mut Quick, mut edit: impl FnMut(&mut GuidedAnalysis)) -> bool {
    let Some(analysis) = q.analysis.as_mut() else {
        return false;
    };
    // Keep the edit on the visible record in case the step's save fails.
    edit(analysis);
    if let Some(draft) = &q.guide_draft {
        edit(&mut draft.borrow_mut());
        return false;
    }
    true
}

enum DraftSave {
    Retry,
    Saved,
    Failed,
    Replaced,
}

fn finish_draft(
    q: &mut Quick,
    draft: &Rc<RefCell<GuidedAnalysis>>,
    analysis: GuidedAnalysis,
    saved: anyhow::Result<()>,
    saved_step: bool,
) -> DraftSave {
    if !q.guide_draft.as_ref().is_some_and(|d| Rc::ptr_eq(d, draft)) {
        return DraftSave::Replaced;
    }
    let outcome = match saved {
        Ok(()) if *draft.borrow() != analysis => return DraftSave::Retry,
        Ok(()) => {
            q.analysis = Some(analysis);
            DraftSave::Saved
        }
        Err(err) => {
            // The step's first snapshot may have saved before the write
            // that included the latest edits failed.
            if saved_step {
                q.analysis = Some(draft.borrow().clone());
            }
            q.error = Some(format!("The analysis can't be saved: {err:#}"));
            DraftSave::Failed
        }
    };
    q.guide_draft = None;
    q.busy = None;
    outcome
}

/// The notice when a step finishes: "Find changed genes finished in 1m
/// 52s", in the settled time format (it said "112 s").
pub fn finished_notice(step: &str, took_ms: i64) -> String {
    format!("{step} finished in {}", crate::units::duration(took_ms))
}

impl Workbench {
    /// The project's guided analysis, untracked.
    pub fn guided_analysis(&self) -> Option<GuidedAnalysis> {
        self.with_quick_untracked(|q| q.analysis.clone()).flatten()
    }

    /// The count table on the card: the input in `data/`.
    pub fn guided_counts(&self) -> Option<QuickCardTable> {
        self.with_quick_untracked(|q| counts_table(q).cloned())
            .flatten()
    }

    pub fn guided_sample_checks(&self) -> Vec<GuidedCheck> {
        self.with_quick_untracked(quick_sample_checks)
            .unwrap_or_default()
    }

    pub fn guided_set_samples_kept(&self, samples: Vec<String>, kept: bool) -> Vec<String> {
        let mut excluded = Vec::new();
        self.guided_update(|analysis| excluded = set_samples_kept(analysis, samples.clone(), kept));
        excluded
    }

    /// A level of Your samples renamed (Juanjose, 2026-12-14, Q1361): the
    /// steps that ran with the old name are marked to run again, as
    /// changed groups mark them; their results keep the old name.
    /// The project's colour for the grouping's level follows its new name
    /// (`grouping`: the level is the grouping factor's).
    pub fn guided_level_renamed(&self, grouping: bool, old: &str, new: &str) {
        self.guided_update(|analysis| {
            outdate_after(analysis, GuidedStepId::Samples);
            if grouping && let Some(colours) = analysis.figure_colours.as_mut() {
                for (group, _) in &mut colours.groups {
                    if group == old {
                        *group = new.to_string();
                    }
                }
            }
        });
    }

    /// Another factor moved into first place, so the samples are grouped
    /// by it (Juanjose, 2026-12-14, Q1362): the steps that ran with the
    /// old grouping are marked to run again, as a changed choice marks
    /// them.
    pub fn guided_grouping_changed(&self) {
        self.guided_update(|analysis| outdate_after(analysis, GuidedStepId::Samples));
    }

    /// The reason typed for samples left out at the first step.
    pub fn guided_set_reason(&self, samples: &[String], reason: &str) {
        let reason = reason.trim().to_string();
        if reason.is_empty() {
            return;
        }
        let samples = samples.to_vec();
        self.guided_update(move |analysis| {
            if let Some(step) = step_mut(analysis, GuidedStepId::Samples) {
                for left in &mut step.left_out {
                    if samples.contains(&left.sample) {
                        left.reason = reason.clone();
                    }
                }
            }
        });
    }

    /// Opens a step in the Guide.
    pub fn guided_open(&self, id: GuidedStepId) {
        let from = self.with_quick_untracked(|q| q.step_open).flatten();
        if from == Some(GuidedStepId::Lanes) && id != GuidedStepId::Lanes {
            self.blots_leave_lanes();
        }
        self.update_quick(|q| {
            q.step_open = Some(id);
            q.guide_choices = None;
            q.error = None;
            super::carried::moved_on(q);
        });
        self.guided_ask_drawable();
        if id == GuidedStepId::Report
            && self
                .guided_analysis()
                .is_some_and(|analysis| analysis.kind.agent_works())
        {
            super::ai_work::load_figures(self);
        }
        if self.is_peaks() {
            match id {
                GuidedStepId::FindPeaks
                    if self.atac_groups_ready()
                        && self
                            .guide
                            .reads
                            .with_untracked(|r| !r.pipeline.started() && !r.pipeline.planning)
                        && self
                            .guided_analysis()
                            .is_some_and(|a| a.reads.is_some_and(|r| r.pipeline.is_none())) =>
                {
                    self.pipeline_review()
                }
                GuidedStepId::ReadQuality
                    if !self.guide.reads.with_untracked(|r| r.pipeline.running()) =>
                {
                    self.atac_read_quality()
                }
                _ => {}
            }
            // The steps after the peaks are the bulk Guide's, on regions.
            if matches!(
                id,
                GuidedStepId::Reads | GuidedStepId::FindPeaks | GuidedStepId::ReadQuality
            ) {
                return;
            }
            if id == GuidedStepId::Samples {
                self.atac_group_factor();
            }
        }
        if id == GuidedStepId::Samples {
            self.sc_maybe_read();
        }
        if id == GuidedStepId::PositiveAreas {
            self.images_tissue_maybe(false);
        }
        // Both counts: the comparison again, as Find changed genes may
        // have run since.
        let project = self.project_path();
        if id == GuidedStepId::ReadQuality
            && project.is_some()
            && self
                .guide
                .reads
                .with_untracked(|r| r.project == project && !r.single_cell)
        {
            self.reads_compare();
        }
        self.py_recheck(id);
    }

    /// Opens the step after `id`; in Python it asks again what that step
    /// needs, as opening it from the rail does.
    pub fn guided_open_next(&self, id: GuidedStepId) {
        let mut next = None;
        self.update_quick(|q| {
            q.step_open = q.analysis.as_ref().and_then(|a| next_step(a, id));
            q.guide_choices = None;
            super::carried::moved_on(q);
            next = q.step_open;
        });
        if let Some(next) = next {
            self.py_recheck(next);
        }
    }

    /// Shows or hides a step's additional choices.
    pub fn guided_toggle_choices(&self, id: GuidedStepId) {
        self.update_quick(|q| {
            q.guide_choices = if q.guide_choices == Some(id) {
                None
            } else {
                Some(id)
            };
        });
    }

    /// Changes the record, then saves it.
    pub fn guided_update(&self, f: impl FnMut(&mut GuidedAnalysis)) {
        let mut save = false;
        self.update_quick(|q| save = edit_record(q, f));
        if save {
            self.guided_save();
        }
    }

    /// A figure went into the report's list or out of it. The daemon marked
    /// the record's report out of date with it (`outdate_report`); the
    /// record shown here follows.
    pub(crate) fn guided_report_outdated(&self) {
        self.update_quick(|q| {
            edit_record(q, super::report_out_of_date);
        });
    }

    /// Writes the record through the daemon, in order with the others.
    fn guided_save(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(analysis) = self.guided_analysis() else {
            return;
        };
        let saved = daemon.call_in_order::<()>(save_request(&project, analysis));
        let wb = self.clone();
        self.task(async move {
            if let Err(err) = saved.await
                && wb.project_path().as_deref() == Some(&project)
            {
                wb.update_quick(|q| {
                    q.error = Some(format!("The analysis can't be saved: {err:#}"))
                });
            }
        });
    }

    /// Publishes a completed step only after the daemon has saved it.
    pub(in crate::quick) async fn guided_commit(
        &self,
        change: impl FnOnce(&mut GuidedAnalysis),
    ) -> bool {
        let (Some(daemon), Some(project), Some(before_step)) =
            (self.daemon(), self.project_path(), self.guided_analysis())
        else {
            return false;
        };
        if self.with_quick_untracked(|q| q.guide_draft.is_some()) != Some(false) {
            return false;
        }
        let mut analysis = before_step.clone();
        change(&mut analysis);
        let draft = Rc::new(RefCell::new(analysis));
        self.update_quick(|q| q.guide_draft = Some(draft.clone()));
        let mut saved_step = false;
        loop {
            let analysis = draft.borrow().clone();
            let saved = daemon
                .call_in_order::<()>(save_request(&project, analysis.clone()))
                .await;
            if self.project_path().as_deref() != Some(&project) {
                return false;
            }
            let mut outcome = DraftSave::Replaced;
            self.update_quick(|q| outcome = finish_draft(q, &draft, analysis, saved, saved_step));
            match outcome {
                DraftSave::Retry => saved_step = true,
                DraftSave::Saved => return true,
                DraftSave::Failed => {
                    if self.with_quick_untracked(|q| q.analysis.as_ref() != Some(&before_step))
                        == Some(true)
                    {
                        self.guided_save();
                    }
                    return false;
                }
                DraftSave::Replaced => return false,
            }
        }
    }

    pub(in crate::quick) fn guided_accept_samples(
        &self,
        change: impl FnOnce(&mut GuidedAnalysis) + 'static,
    ) {
        let wb = self.clone();
        self.task(async move {
            if wb.guided_commit(change).await {
                wb.guided_open_next(GuidedStepId::Samples);
            }
        });
    }

    /// Runs `requests` that belong to no step one after another in the
    /// project's R session, then `done` with what each returned: a table
    /// opened, a plot drawn into the Plots tab. The first failure stops
    /// them and shows in the Guide, and closing ends them. Requests that
    /// read the original inputs check first that they are where the links
    /// say. A step's go to the background program (`carried`).
    pub fn guided_run(
        &self,
        busy: &str,
        requests: Vec<QuickRequest>,
        done: impl AsyncFnOnce(&Workbench, Vec<QuickResult>) + 'static,
    ) {
        self.guided_runs(busy, requests, done, false);
    }

    /// `again`: R or Python was started again for it already.
    fn guided_runs(
        &self,
        busy: &str,
        requests: Vec<QuickRequest>,
        done: impl AsyncFnOnce(&Workbench, Vec<QuickResult>) + 'static,
        again: bool,
    ) {
        let begun = match self.guided_begin(None, busy, None) {
            Begin::Go(begun) => begun,
            Begin::Again => {
                let busy = busy.to_string();
                return self.guided_begin_again(None, move |wb| {
                    wb.guided_runs(&busy, requests, done, true);
                });
            }
            Begin::No => return,
        };
        let check_inputs = self.with_quick_untracked(|q| {
            q.analysis
                .as_ref()
                .is_some_and(|a| requests.iter().any(|r| reads_input(a, r)))
        }) == Some(true);
        let Begun {
            daemon,
            project,
            session,
            run_no,
        } = begun;
        let (wb, busy) = (self.clone(), busy.to_string());
        self.task(async move {
            let inputs = if check_inputs {
                Some(links::check(&daemon, &project).await)
            } else {
                None
            };
            let blocked = inputs.as_ref().is_some_and(links::blocked);
            let mut results = Vec::new();
            let mut failed = None;
            let mut stopped = None;
            let mut not_run = false;
            let ours = |wb: &Workbench| {
                wb.project_path().as_deref() == Some(&project)
                    && wb
                        .with_quick_untracked(|q| {
                            q.loaded_in.as_deref() == Some(&session) && q.run_no == run_no
                        })
                        .unwrap_or(false)
            };
            for request in requests.iter().filter(|_| !blocked) {
                // The project closing: the next doesn't start.
                if !ours(&wb) {
                    break;
                }
                let run = daemon.call::<QuickResult>(Call::QuickRun {
                    session: session.clone(),
                    project: project.clone(),
                    request: request.clone(),
                    guided_step: None,
                });
                match run.await {
                    Ok(result) => {
                        if let Some(problem) = result.problem {
                            failed = Some(problem.message.clone());
                            stopped = Some(problem);
                            break;
                        }
                        results.push(result);
                    }
                    Err(err) => {
                        not_run = results.is_empty() && crate::quick::not_run(&err).is_some();
                        failed = Some(crate::quick::plain_error(&err));
                        break;
                    }
                }
            }
            // It had stopped before the first of them: as for one that is
            // known to have, also when the session's end was told by now.
            let still = wb.project_path().as_deref() == Some(&project)
                && wb.with_quick_untracked(|q| {
                    let here = q
                        .loaded_in
                        .as_ref()
                        .map_or(q.stopped.is_some(), |s| *s == session);
                    here && q.run_no == run_no
                }) == Some(true);
            if not_run && still && !again {
                wb.guided_stopped(None);
                return wb.guided_begin_again(None, move |wb| {
                    wb.guided_runs(&busy, requests, done, true);
                });
            }
            // Its kernel stopped: that is said instead of the daemon's
            // error, unless the session's end already did.
            if failed.is_some() && wb.guided_session_gone(&session).await {
                if ours(&wb) {
                    let step = wb
                        .with_quick_untracked(|q| q.running.as_ref().and_then(|(_, step)| *step))
                        .flatten();
                    wb.guided_stopped(step);
                }
                return;
            }
            if !ours(&wb) {
                return;
            }
            wb.update_quick(|q| {
                q.busy = None;
                q.progress = None;
                q.phase = None;
                q.running = None;
                q.work = None;
                q.stop = Stop::No;
                q.made |= !blocked;
                if let Some(problem) = &stopped {
                    q.missing_packages.clone_from(&problem.missing_packages);
                }
                q.problem = stopped;
                q.error.clone_from(&failed);
            });
            if let Some(inputs) = inputs {
                wb.guide.links.update(|l| l.update(inputs));
            }
            if !blocked && failed.is_none() {
                done(&wb, results).await;
            }
        });
    }

    /// The Guide's R or Python has stopped: it is started again, and
    /// `run` follows (`stopped`).
    pub(super) fn guided_begin_again(
        &self,
        step: Option<GuidedStepId>,
        run: impl FnOnce(&Workbench) + 'static,
    ) {
        if self.guided_start_again(step, run) {
            return;
        }
        let waiting = if self.guide_is_python() {
            crate::quick::single_cell::python::WAITING
        } else {
            "R isn't ready yet. Wait for the tables to load."
        };
        self.update_quick(|q| q.error = Some(waiting.into()));
    }

    /// Run on a step whose R or Python has stopped: that starts again, and
    /// `run` then makes the step's requests from the tables and groups as
    /// they are read there. Until then the groups may be a guess, or what
    /// the sample sheet said last time.
    pub(crate) fn guided_starts_again(
        &self,
        step: Option<GuidedStepId>,
        run: impl FnOnce(&Workbench) + 'static,
    ) -> bool {
        let stopped = self.with_quick_untracked(|q| {
            q.stopped.is_some()
                && q.loaded_in.is_none()
                && q.busy.is_none()
                && q.guide_draft.is_none()
                && !q.closing
        });
        stopped == Some(true)
            && self.guide.links.with_untracked(|l| l.locating.is_none())
            && self.guided_start_again(step, run)
    }

    /// Why `step` doesn't start on the groups there are (`groups_problem`).
    pub(super) fn guided_groups_problem(&self, step: GuidedStepId) -> Option<&'static str> {
        if self.guided_analysis()?.kind == GuidedKind::SampleSize {
            return None;
        }
        matches!(step, GuidedStepId::Quality | GuidedStepId::Changed)
            .then(|| self.with_quick_untracked(crate::quick::groups_problem))??
    }

    /// The Guide turns to a run, unless something else goes on: `carried`
    /// by the background program, or sent by this window.
    pub(super) fn guided_begin(
        &self,
        step_id: Option<GuidedStepId>,
        busy: &str,
        carried: Option<StepRunKind>,
    ) -> Begin {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return Begin::No;
        };
        if self.guide.links.with_untracked(|l| l.locating.is_some()) {
            return Begin::No;
        }
        let Some((loaded, running)) = self.with_quick_untracked(|q| {
            (
                q.loaded_in.clone(),
                q.busy.is_some() || q.sheet.reading() || q.guide_draft.is_some() || q.closing,
            )
        }) else {
            return Begin::No;
        };
        if running {
            return Begin::No;
        }
        let Some(session) = loaded else {
            return Begin::Again;
        };
        let kind = carried.unwrap_or_default();
        if let Some(problem) = step_id
            .filter(|_| kind.is_step())
            .and_then(|id| self.guided_groups_problem(id))
        {
            self.update_quick(|q| q.error = Some(problem.into()));
            return Begin::No;
        }
        let busy = busy.to_string();
        let mut run_no = 0;
        let mut running = None;
        self.update_quick(|q| {
            q.run_no += 1;
            run_no = q.run_no;
            q.work = Some(Work {
                step: step_id,
                started_ms: crate::workbench::now_ms(),
                words: busy.clone(),
                session: Some(session.clone()),
                kind,
                carried: carried.is_some(),
                first: false,
            });
            q.stop = Stop::No;
            super::carried::clear_words(q);
            if carried.is_some() {
                q.runs.id = None;
            }
            q.busy = Some(busy);
            let changes = matches!(kind, StepRunKind::Redraw | StepRunKind::Figure);
            running = step_id.or(q.step_open).filter(|_| !changes);
            q.running = Some((session.clone(), running));
        });
        if let Some(step) = running {
            // A step that runs again, or takes new cutoffs, makes its
            // figures anew: its figure's
            // options dialog closes rather than keep a preview of the old.
            let of_it = |o: &Option<figure_options::Panel>| {
                o.as_ref().is_some_and(|panel| panel.step == step)
            };
            if self.guide.options.with_untracked(of_it) {
                self.guide.options.set(None);
            }
            // What the step's Install said goes with its run
            // (`missing_packages`).
            crate::missing_packages::guide_ran(self, step);
        }
        Begin::Go(Begun {
            daemon,
            project,
            session,
            run_no,
        })
    }

    /// See [`counts_loaded`].
    pub(crate) fn guided_load_counts(&self) -> Option<(Vec<QuickRequest>, QuickCardTable)> {
        self.with_quick_untracked(counts_loaded).flatten()
    }

    /// What `asks` says of the Guide as it is now; a problem shows on the
    /// step's page.
    pub(super) fn guided_asks(
        &self,
        asks: impl FnOnce(&Quick) -> Result<Asks, String>,
    ) -> Option<Asks> {
        self.with_quick_untracked(asks)?
            .map_err(|problem| self.quick_fail(&problem))
            .ok()
    }

    /// Replays one quality plot without changing the recorded result.
    pub fn guided_draw_quality_plot(&self, plot: QuickPlot) {
        let Some(analysis) = self.guided_analysis() else {
            return;
        };
        let Some(mut request) = step(&analysis, GuidedStepId::Quality).and_then(|quality| {
            quality
                .requests
                .iter()
                .find(|r| matches!(r, QuickRequest::Plot { plot: kind, .. } if *kind == plot))
                .cloned()
        }) else {
            return;
        };
        if let QuickRequest::Plot { settings, .. } = &mut request
            && let Some(colours) = analysis.figure_colours
        {
            settings.colours = Some(colours);
        }
        self.with_quick_untracked(|q| {
            apply_factors_all(std::slice::from_mut(&mut request), factors(&q.card));
        });
        let Some((mut requests, _)) = self.guided_load_counts() else {
            return self.quick_fail("The count table hasn't loaded yet.");
        };
        requests.push(request);
        self.guided_run("Drawing the plot...", requests, async |_, _| {});
    }

    /// Gene symbols added to or taken from the count table: the steps that
    /// name genes (changed genes onward) are out of date.
    pub fn guided_labels_changed(&self, table: &str) {
        if self.guided_counts().is_some_and(|t| t.name == table) {
            self.guided_update(|analysis| outdate_after(analysis, GuidedStepId::Quality));
        }
    }

    /// Step 1's Continue: the groups as they are now, checked.
    pub fn guided_continue_samples(&self) {
        let checks = self.guided_sample_checks();
        if checks.is_empty() || checks.iter().any(|c| c.outcome == GuidedOutcome::Fail) {
            return;
        }
        let Some(groups) =
            self.with_quick_untracked(|q| groups_text(factors(&q.card), &left_out(q)))
        else {
            return;
        };
        let warning = checks.iter().any(|c| c.outcome == GuidedOutcome::Warning);
        self.guided_accept_samples(move |analysis| {
            let changed = step(analysis, GuidedStepId::Samples)
                .is_some_and(|s| s.methods.as_deref() != Some(groups.as_str()));
            if let Some(samples) = step_mut(analysis, GuidedStepId::Samples) {
                samples.status = if warning {
                    GuidedStatus::Warning
                } else {
                    GuidedStatus::Done
                };
                samples.sentence = checks
                    .iter()
                    .find(|c| c.outcome == GuidedOutcome::Pass)
                    .map(|c| c.text.clone());
                samples.checks = checks;
                samples.methods = Some(groups);
            }
            if changed {
                outdate_after(analysis, GuidedStepId::Samples);
            }
        });
    }

    /// Step 2: library sizes, count distribution, PCA, the heatmaps,
    /// and their checks.
    pub fn guided_run_quality(&self) {
        if self.guided_starts_again(Some(GuidedStepId::Quality), Self::guided_run_quality) {
            return;
        }
        if let Some(asks) = self.guided_asks(quality_asks) {
            self.guided_carry(Some(GuidedStepId::Quality), asks.words, asks.requests);
        }
    }

    /// Leaves a sample out of the steps after the quality check, with the
    /// user's reason, which the report gives.
    pub fn guided_leave_out(&self, sample: String, reason: String) {
        let reason = reason.trim().to_string();
        if reason.is_empty() {
            return self.quick_fail("Say why it is left out: the report gives the reason.");
        }
        if self
            .with_quick_untracked(|q| samples_left_out(q).iter().any(|l| l.sample == sample))
            .unwrap_or(false)
        {
            return;
        }
        self.update_quick(|q| q.leaving_out = None);
        self.guided_update(|analysis| {
            if let Some(step) = step_mut(analysis, GuidedStepId::Quality) {
                step.left_out.retain(|l| l.sample != sample);
                step.left_out.push(GuidedLeftOut {
                    sample: sample.clone(),
                    reason: reason.clone(),
                });
            }
            outdate_after(analysis, GuidedStepId::Quality);
        });
    }

    pub fn guided_put_back(&self, sample: String) {
        self.guided_update(|analysis| {
            if let Some(step) = step_mut(analysis, GuidedStepId::Quality) {
                step.left_out.retain(|l| l.sample != sample);
            }
            outdate_after(analysis, GuidedStepId::Quality);
        });
    }

    /// What Find Changed Genes runs: the card's design (DESeq2 at first),
    /// without the samples left out; `None` until the choices are complete.
    pub fn guided_changed_request(
        &self,
        table: &QuickCardTable,
        taken: &mut Vec<String>,
    ) -> Option<QuickRequest> {
        self.with_quick_untracked(|q| changed_with(q, table, taken))
            .flatten()
    }

    pub fn guided_design_problem(&self, table: &QuickCardTable) -> Option<String> {
        self.with_quick_untracked(|q| design_problem(q, table))
            .flatten()
    }

    pub fn guided_filter_problem(&self, table: &QuickCardTable) -> Option<&'static str> {
        self.with_quick_untracked(|q| filter_problem(q, table))
            .flatten()
    }

    /// Step 3: Find Changed Genes; its plots for each comparison follow.
    pub fn guided_run_changed(&self) {
        if self.guided_starts_again(Some(GuidedStepId::Changed), Self::guided_run_changed) {
            return;
        }
        let Some(asks) = self.guided_asks(changed_asks) else {
            return;
        };
        // Run closes the choices and the cutoffs (Juanjose, 2026-12-15, F2):
        // while it runs the page says in one line what runs. One update, so
        // the step is drawn once.
        self.update_quick(|q| {
            q.show_differential = false;
            if q.open == Some(crate::quick::Item::Cutoffs) {
                q.open = None;
            }
        });
        self.guided_carry(Some(GuidedStepId::Changed), asks.words, asks.requests);
    }

    /// A step's requests as last run and the project's colours, for the
    /// figures' options to carry over when it runs again.
    pub(crate) fn guided_figure_options_before(
        &self,
        id: GuidedStepId,
    ) -> (Vec<QuickRequest>, Option<sandhill_proto::QuickColours>) {
        self.with_quick_untracked(|q| options_before(q, id))
            .unwrap_or_default()
    }

    /// New cutoffs from the Changed genes step: kept on the card for the
    /// next run. Once the step ran, DESeq2 isn't run again: its recorded
    /// requests take the cutoffs, the plots are drawn again and say the
    /// step's sentence, and the steps that used them are out of date.
    pub fn guided_change_cutoffs(&self, cutoffs: QuickCutoffs) {
        self.guided_recut(cutoffs, None);
    }

    pub(super) fn guided_recut(&self, cutoffs: QuickCutoffs, panel: Option<figure_options::Panel>) {
        let Some((same, busy)) = self.with_quick_untracked(|q| {
            (
                q.card.cutoffs == cutoffs,
                q.busy.is_some() || q.guide_draft.is_some(),
            )
        }) else {
            return;
        };
        if busy {
            return;
        }
        self.update_quick(|q| q.open = None);
        if same && panel.is_none() {
            return;
        }
        let (mut elsewhere, mut colours) = (Vec::new(), None);
        let mut requests = self.guided_analysis().map_or_else(Vec::new, |mut draft| {
            if let Some(panel) = &panel {
                elsewhere = figure_options::prepare_cutoff_options(&mut draft, panel);
                colours.clone_from(&draft.figure_colours);
            }
            recut(&mut draft, cutoffs)
        });
        if requests.is_empty() {
            self.update_quick(|q| q.card.cutoffs = cutoffs);
            self.quick_save_card();
            return;
        }
        if let Some(tables) = self.with_quick_untracked(|q| cutoff_tables(&requests, &q.outputs)) {
            requests.extend(tables);
        }
        step_figures::label_as_now(&mut requests);
        self.with_quick_untracked(|q| apply_factors_all(&mut requests, factors(&q.card)));
        self.guided_hand_over(Handed {
            step: Some(GuidedStepId::Changed),
            words: "Updating changed genes and figures…".into(),
            requests,
            work: StepRunWork::Cutoffs {
                cutoffs,
                colours,
                then: elsewhere,
            },
        });
    }

    /// The results tables step 3 wrote, one per comparison in its order, as
    /// loaded on the card, with what each compares.
    pub fn guided_results(&self) -> Vec<(QuickCardTable, QuickComparison)> {
        self.with_quick_untracked(results_of).unwrap_or_default()
    }

    /// The names a new pathway result can't take: the session's tables and
    /// the results made before (Explore's `quick_enrich_taken`).
    fn guided_enrich_taken(&self) -> Vec<String> {
        self.with_quick_untracked(|q| {
            let recorded = q
                .analysis
                .iter()
                .flat_map(|a| a.steps.iter().flat_map(|s| enrich_runs(&s.requests)));
            let objects = enrich_runs(&q.enriched)
                .chain(recorded)
                .map(|(_, settings)| settings.object.clone());
            q.card
                .tables
                .iter()
                .map(|t| t.name.clone())
                .chain(q.outputs.iter().map(|(name, _)| name.clone()))
                .chain(objects)
                .collect()
        })
        .unwrap_or_default()
    }

    /// The pathways request for a results `table` with the choices as typed
    /// (Explore's `quick_enrich_request`).
    pub fn guided_enrich_request(
        &self,
        table: &QuickCardTable,
        taken: &[String],
    ) -> Result<QuickRequest, &'static str> {
        let (term_padj, min_size, max_size) = (
            self.quick_input(|i| i.term_padj),
            self.quick_input(|i| i.min_size),
            self.quick_input(|i| i.max_size),
        );
        self.with_quick_untracked(|q| {
            let mut choices = typed_choices(&q.card.enrichment, &term_padj, &min_size, &max_size)?;
            let loaded = q.tables.iter().find(|t| t.name == table.name);
            let Some(analysis) = q
                .analysis
                .as_ref()
                .filter(|a| super::atac_steps::is_atac(a))
            else {
                return enrich_request(&q.card, table, loaded, &choices, taken);
            };
            // Regions: the genes nearest to opened and to closed regions,
            // by their Ensembl IDs, for the organism the reads came from;
            // GSEA isn't offered, since regions give no ranking of genes.
            let mut card = q.card.clone();
            if card.organism.as_ref().and_then(Known::usable).is_none() {
                let organism = analysis.reads.as_ref().map(|r| r.selection.organism);
                card.organism = match organism {
                    Some(sandhill_proto::ReadsOrganism::Human) => Some(Known::told("human".into())),
                    Some(sandhill_proto::ReadsOrganism::Mouse) => Some(Known::told("mouse".into())),
                    _ => None,
                };
            }
            let mut regions = table.clone();
            regions.gene = Some(Known::told(super::atac_steps::NEAREST_GENE_ID.into()));
            regions.gene_ids = Some(Known::told(sandhill_proto::GeneIds::Ensembl));
            if choices.method.is_gsea() {
                choices.method = sandhill_proto::QuickEnrichMethod::ClusterProfiler;
            }
            // The card keeps the choice; the request carries it in `regions`.
            let promoters_only = std::mem::take(&mut choices.promoters_only);
            let mut request = enrich_request(&card, &regions, loaded, &choices, taken)?;
            if let QuickRequest::Enrich { settings, .. } = &mut request {
                settings.regions = Some(sandhill_proto::QuickEnrichRegions {
                    place: super::atac_steps::PLACE.into(),
                    promoters_only,
                    chip: analysis.kind == GuidedKind::ChipCut,
                });
            }
            Ok(request)
        })
        .unwrap_or(Err("R isn't ready yet."))
    }

    /// Step 4: Find Enriched Pathways for each comparison's results, with
    /// the choices on the card, then draw each result's plots.
    pub fn guided_run_pathways(&self) {
        if self.guided_starts_again(Some(GuidedStepId::Pathways), Self::guided_run_pathways) {
            return;
        }
        let results = self.guided_results();
        if results.is_empty() {
            return self.quick_fail("Find changed genes first.");
        }
        let mut taken = self.guided_enrich_taken();
        let mut requests = Vec::new();
        for (table, _) in &results {
            let enrich = match self.guided_enrich_request(table, &taken) {
                Ok(request) => request,
                Err(message) => return self.quick_fail(message),
            };
            if let QuickRequest::Enrich { settings, .. } = &enrich {
                taken.push(settings.object.clone());
                taken.extend(settings.tables.iter().cloned());
            }
            // Each comparison's table loads again from results/ first.
            requests.push(QuickRequest::Load {
                file: table.file.clone(),
                sheet: None,
                name: table.name.clone(),
            });
            requests.push(enrich);
        }
        // Run closes the choices and the cutoffs: while it runs the page
        // says in one line what runs (pathways-plan, as Find changed genes'
        // F2). One update, so the step is drawn once.
        self.update_quick(|q| {
            if q.guide_choices == Some(GuidedStepId::Pathways) {
                q.guide_choices = None;
            }
            if q.open == Some(crate::quick::Item::PathwayCutoffs) {
                q.open = None;
            }
        });
        self.guided_carry(
            Some(GuidedStepId::Pathways),
            "Finding enriched pathways…",
            requests,
        );
    }

    /// Step 5: writes `report.qmd`, and with `render` its HTML.
    pub fn guided_report(&self, render: bool) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some((busy, has_analysis)) = self.with_quick_untracked(|q| {
            (
                q.busy.is_some() || q.guide_draft.is_some(),
                q.analysis.is_some(),
            )
        }) else {
            return;
        };
        if busy || self.guide.links.with_untracked(|l| l.locating.is_some()) {
            return;
        }
        // The Bulk Guides' one button writes the report and makes its page
        // and slides from what the steps saved; nothing runs again, so the
        // inputs needn't be there (question 807).
        let slides = self
            .with_quick_untracked(|q| q.analysis.as_ref().is_some_and(super::slides_report))
            .unwrap_or(false);
        let render = render || slides;
        let words = if slides {
            "Writing the report, its page and the slides…"
        } else if render {
            "Making the report with Quarto…"
        } else {
            "Writing the report…"
        };
        let now = crate::workbench::now_ms();
        self.update_quick(|q| {
            q.busy = Some(words.into());
            q.error = None;
            // The Report step runs (its running mark in the step list); the
            // daemon writes it, so Stop can't reach it.
            q.work = Some(Work {
                step: Some(GuidedStepId::Report),
                started_ms: now,
                words: words.into(),
                session: None,
                kind: StepRunKind::Step,
                carried: false,
                first: false,
            });
            q.halted = None;
        });
        let check_inputs = render && has_analysis && !slides;
        let wb = self.clone();
        self.task(async move {
            // Writing the source does not read the inputs; making HTML runs
            // the report's recorded steps again.
            let inputs = if check_inputs {
                Some(links::check(&daemon, &project).await)
            } else {
                None
            };
            let written = if inputs.as_ref().is_some_and(links::blocked) {
                None
            } else {
                Some(
                    daemon
                        .call::<GuidedReportWritten>(Call::GuidedReport {
                            project: project.clone(),
                            render,
                        })
                        .await,
                )
            };
            let read = match &written {
                Some(Ok(_)) => Some(
                    daemon
                        .call::<GuidedAnalysis>(Call::GuidedRead {
                            project: project.clone(),
                        })
                        .await,
                ),
                _ => None,
            };
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            if let Some(inputs) = inputs {
                wb.guide.links.update(|l| l.update(inputs));
            }
            let read = match read {
                Some(Ok(mut analysis)) => {
                    analysis.add_missing_steps();
                    crate::quick::single_cell::pathways::outdate_legacy(&mut analysis);
                    Some(analysis)
                }
                _ => None,
            };
            wb.update_quick(|q| {
                q.busy = None;
                q.work = None;
                match written {
                    Some(Ok(written)) => q.report = Some(written),
                    Some(Err(err)) => q.error = Some(crate::quick::plain_error(&err)),
                    None => {}
                }
                if let Some(analysis) = read {
                    q.analysis = Some(analysis);
                }
            });
        });
    }
}

/// The results tables Find Changed Genes wrote, one per comparison in its
/// order, as loaded on the card, with what each compares.
pub fn results_of(q: &Quick) -> Vec<(QuickCardTable, QuickComparison)> {
    let Some(changed) = q
        .analysis
        .as_ref()
        .and_then(|a| step(a, GuidedStepId::Changed))
        .filter(|s| finished(s.status))
    else {
        return Vec::new();
    };
    changed
        .outputs
        .iter()
        .filter_map(|file| {
            let table = q.card.tables.iter().find(|t| &t.file == file)?;
            let c = table.differential.as_ref()?.comparison.as_ref()?.usable()?;
            Some((table.clone(), c.clone()))
        })
        .collect()
}

#[cfg(test)]
mod save_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::{GuidedKind, GuidedLanguage};

    /// The end notice in the settled format: "1m 52s", never "112 s".
    #[test]
    fn a_finished_step_says_its_time_as_everything_else_does() {
        assert_eq!(
            finished_notice("Find changed genes", 112_000),
            "Find changed genes finished in 1m 52s"
        );
        assert_eq!(
            finished_notice("Quality check", 4_200),
            "Quality check finished in 4.2s"
        );
        assert_eq!(
            finished_notice("Find clusters", 3_725_000),
            "Find clusters finished in 1h 02m"
        );
    }

    #[test]
    fn an_edit_during_a_failed_step_save_is_kept() {
        let analysis = GuidedAnalysis {
            figure_colours: None,
            version: 1,
            kind: GuidedKind::BulkRnaseq,
            language: GuidedLanguage::R,
            name: "TP53 expression".into(),
            inputs: Vec::new(),
            reads: None,
            imaging: None,
            qpcr: None,
            blots: None,
            geo_symbol_package: None,
            steps: vec![
                GuidedStep::new(GuidedStepId::Samples),
                GuidedStep::new(GuidedStepId::Quality),
            ],
            report_file: None,
            report_sha256: None,
            design: None,
        };
        let mut submitted = analysis.clone();
        submitted.steps[1].status = GuidedStatus::Done;
        let draft = Rc::new(RefCell::new(submitted.clone()));
        let mut q = Quick {
            analysis: Some(analysis),
            guide_draft: Some(draft.clone()),
            ..Quick::default()
        };
        assert!(!edit_record(&mut q, |record| {
            record.steps[0].sentence = Some("Checked GAPDH samples.".into());
        }));
        finish_draft(
            &mut q,
            &draft,
            submitted,
            Err(anyhow::anyhow!("disk full")),
            false,
        );
        assert!(q.guide_draft.is_none());
        assert!(q.error.is_some());
        let visible = q.analysis.unwrap();
        assert_eq!(visible.steps[1].status, GuidedStatus::NotRun);
        assert_eq!(
            visible.steps[0].sentence.as_deref(),
            Some("Checked GAPDH samples.")
        );
    }
}

#[cfg(test)]
mod cutoff_tests {
    use super::*;

    #[test]
    fn new_cutoffs_refresh_existing_changed_tables_in_place() {
        let settings = sandhill_proto::QuickSettings {
            cutoffs: QuickCutoffs {
                padj: 0.01,
                lfc: 1.5,
            },
            ..Default::default()
        };
        let plots = vec![QuickRequest::Plot {
            plot: QuickPlot::Volcano,
            table: "airway".into(),
            settings: Box::new(settings.clone()),
            output: None,
        }];
        let outputs = vec![
            ("airway_top_genes".into(), "airway".into()),
            ("unrelated_top_genes".into(), "another_table".into()),
        ];
        assert_eq!(
            cutoff_tables(&plots, &outputs),
            vec![QuickRequest::Plot {
                plot: QuickPlot::TopGenes,
                table: "airway".into(),
                settings: Box::new(settings),
                output: Some("airway_top_genes".into()),
            }]
        );
    }
}
