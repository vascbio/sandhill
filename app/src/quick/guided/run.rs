//! A guided analysis's steps on the workbench: saving the record, running
//! a step's requests in the project's R session, and each bulk step
//! (`app/src/quick/guided.rs`'s `impl Workbench`). Nothing here holds the
//! session across an await, and no closure given to `update_quick` reaches
//! the workbench again.

use std::cell::RefCell;
use std::rc::Rc;

use sandhill_proto::{
    Call, GuidedAnalysis, GuidedCheck, GuidedKind, GuidedLeftOut, GuidedOutcome,
    GuidedReportWritten, GuidedStatus, GuidedStepId, Known, QuickCardTable, QuickComparison,
    QuickCutoffs, QuickPlot, QuickRequest, QuickResult,
};

use super::links;
use super::running::{Stop, Work};
use super::*;
use crate::quick::pathways::{
    enrich_request, enrich_runs, found_any, plot_request, result_plots, typed_choices,
};
use crate::quick::{add_differential_table, factors};
use crate::workbench::Workbench;

struct Recut {
    cutoffs: QuickCutoffs,
    panel: Option<figure_options::Panel>,
    elsewhere: Vec<(GuidedStepId, QuickRequest)>,
}

fn update_cutoff_method(methods: &mut Option<String>, cutoff: &str) {
    let text = methods.get_or_insert_with(String::new);
    let start = ["Genes", "Regions", "Peaks"]
        .iter()
        .find_map(|kind| text.rfind(&format!("{kind} with an adjusted p below ")));
    let suffix = " were counted as changed.";
    if let Some(start) = start
        && let Some(end) = text[start..].find(suffix)
    {
        text.replace_range(start..start + end + suffix.len(), cutoff);
    } else {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(cutoff);
    }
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

/// Shows what went wrong. While a run is keeping its results, its requests
/// done, that is the run's own error too.
fn run_failed(q: &mut Quick, error: String) {
    if q.work.is_some() && q.running.is_none() {
        q.run_error = Some(error.clone());
    }
    q.error = Some(error);
}

/// Whether the run that just ended finished `id`, or why not: when it saved
/// nothing, the check that failed, as single-cell's Quality check has when
/// no cell passes. Other things can go wrong in the window while a step runs
/// (a card that couldn't be saved, a suggestion that couldn't be recorded):
/// `error` shows them, and they say nothing of the run.
fn run_ended(q: &Quick, id: GuidedStepId) -> Result<(), String> {
    if let Some(error) = &q.run_error {
        return Err(error.clone());
    }
    let ran = q.analysis.as_ref().and_then(|a| step(a, id));
    if ran.is_some_and(|s| finished(s.status)) {
        return Ok(());
    }
    Err(ran
        .filter(|s| s.status == GuidedStatus::NotRun)
        .and_then(|s| {
            s.checks
                .iter()
                .find(|check| check.outcome == GuidedOutcome::Fail)
        })
        .map_or_else(
            || "The step did not finish.".into(),
            |check| check.text.clone(),
        ))
}

/// Whether a run of `id` gets a line in History. Reference genes' and
/// Normalise's figures drawn again are no run of theirs: the analyst
/// confirms those steps. In single-cell the analyst's own steps run too
/// (the names saved, Python's samples read again), and a card asked for
/// before such a run goes out of date by its line.
pub(super) fn keeps_history(analysis: &GuidedAnalysis, id: GuidedStepId) -> bool {
    analysis.kind == GuidedKind::SingleCell || analysis.agent_steps().contains(&id)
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
            run_failed(q, format!("The analysis can't be saved: {err:#}"));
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

/// A Bulk step whose choices changed after it ran, and the steps after
/// it: out of date until they run again (a suggestion's Apply,
/// `super::ai`).
pub(super) fn outdate_from(analysis: &mut GuidedAnalysis, id: GuidedStepId) {
    incomplete_bulk_step(analysis, id);
}

fn incomplete_bulk_step(analysis: &mut GuidedAnalysis, id: GuidedStepId) {
    if !matches!(
        analysis.kind,
        GuidedKind::BulkAtacseq | GuidedKind::BulkRnaseq | GuidedKind::ChipCut
    ) {
        return;
    }
    if let Some(step) = step_mut(analysis, id)
        && finished(step.status)
    {
        step.status = GuidedStatus::OutOfDate;
    }
    outdate_after(analysis, id);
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
        self.update_quick(|q| {
            q.step_open = Some(id);
            q.guide_choices = None;
            q.error = None;
        });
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

    /// Runs `requests` one after another in the project's R session, then
    /// `done` with what each returned. The first failure stops them and
    /// shows in the Guide. Requests that read the original inputs check
    /// first that they are where the links say.
    pub fn guided_run(
        &self,
        step_id: Option<GuidedStepId>,
        busy: &str,
        requests: Vec<QuickRequest>,
        done: impl AsyncFnOnce(&Workbench, Vec<QuickRequest>, Vec<QuickResult>) + 'static,
    ) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        if self.guide.links.with_untracked(|l| l.locating.is_some()) {
            return;
        }
        let Some((loaded, running, check_inputs, stopping)) = self.with_quick_untracked(|q| {
            (
                q.loaded_in.clone(),
                q.busy.is_some() || q.guide_draft.is_some() || q.closing,
                q.analysis
                    .as_ref()
                    .is_some_and(|a| requests.iter().any(|r| reads_input(a, r))),
                // Stop came between a step's runs (its tables saved, its
                // figures next): the next one doesn't start.
                q.stop == Stop::Stopping
                    && step_id.is_some()
                    && q.work.as_ref().is_some_and(|w| w.step == step_id),
            )
        }) else {
            return;
        };
        if stopping {
            self.guided_halted();
            return;
        }
        if running {
            return;
        }
        let Some(session) = loaded else {
            // Its R or Python stopped: started again, the run follows
            // (`stopped`).
            let again = busy.to_string();
            if self.guided_start_again(move |wb| wb.guided_run(step_id, &again, requests, done)) {
                return;
            }
            let waiting = if self.guide_is_python() {
                crate::quick::single_cell::python::WAITING
            } else {
                "R isn't ready yet. Wait for the tables to load."
            };
            self.update_quick(|q| run_failed(q, waiting.into()));
            return;
        };
        let busy = busy.to_string();
        let now = crate::workbench::now_ms();
        let first_batch = self
            .with_quick_untracked(|q| !q.work.as_ref().is_some_and(|w| w.step == step_id))
            == Some(true);
        let author = step_id
            .filter(|_| first_batch)
            .and_then(|id| super::ai_work::attribution(self, id).0);
        if first_batch {
            super::ai_work::before_run(self, step_id);
        }
        let mut run_no = 0;
        self.update_quick(|q| {
            q.run_no += 1;
            run_no = q.run_no;
            // A step's next run (its figures after its tables) keeps the
            // step's start and words; anything else starts anew.
            match q.work.as_mut() {
                Some(work) if step_id.is_some() && work.step == step_id => {
                    work.session = Some(session.clone());
                }
                _ => {
                    q.work = Some(Work {
                        step: step_id,
                        started_ms: now,
                        words: busy.clone(),
                        session: Some(session.clone()),
                        run: true,
                    });
                    q.stop = Stop::No;
                }
            }
            q.halted = None;
            q.phase = None;
            q.busy = Some(busy);
            q.running = Some((session.clone(), step_id.or(q.step_open)));
            // A step that runs again makes its figures anew: its figure's
            // options dialog closes rather than keep a preview of the old.
            let running = step_id.or(q.step_open);
            if self
                .guide
                .options
                .with_untracked(|o| o.as_ref().is_some_and(|p| Some(p.step) == running))
            {
                self.guide.options.set(None);
            }
            q.stopped = None;
            q.progress = None;
            q.error = None;
            q.run_error = None;
            q.missing_packages.clear();
            q.problem = None;
            q.sentence = None;
        });
        // What the step's Install said goes with its run (`missing_packages`).
        if let Some(step) = self
            .with_quick_untracked(|q| q.running.as_ref().and_then(|(_, step)| *step))
            .flatten()
        {
            crate::missing_packages::guide_ran(self, step);
        }
        let wb = self.clone();
        self.task(async move {
            let inputs = if check_inputs {
                Some(links::check(&daemon, &project).await)
            } else {
                None
            };
            let blocked = inputs.as_ref().is_some_and(links::blocked);
            let mut results = Vec::new();
            let mut failed = None;
            let mut missing = Vec::new();
            let mut stopped = None;
            let mut figure_errors = Vec::new();
            let stopping = |wb: &Workbench| {
                wb.with_quick_untracked(|q| q.stop == Stop::Stopping)
                    .unwrap_or(false)
            };
            let ours = |wb: &Workbench| {
                wb.project_path().as_deref() == Some(&project)
                    && wb
                        .with_quick_untracked(|q| {
                            q.loaded_in.as_deref() == Some(&session) && q.run_no == run_no
                        })
                        .unwrap_or(false)
            };
            if !blocked {
                for (at, request) in requests.iter().enumerate() {
                    // Stop between two requests, or the project closing:
                    // the next doesn't start.
                    if stopping(&wb) || !ours(&wb) {
                        break;
                    }
                    // What the requests count by themselves (Pathways'
                    // comparisons), with its thin bar.
                    if let Some(phase) = super::running::counted_phase(step_id, &requests, at) {
                        wb.update_quick(|q| q.phase = Some(phase));
                    }
                    let figure = step_id.is_some() && matches!(request, QuickRequest::Plot { .. });
                    let call = match (at, step_id, &author) {
                        (0, Some(step), Some(author)) => Call::GuideRunTemplate {
                            session: session.clone(),
                            project: project.clone(),
                            step,
                            request: request.clone(),
                            author: author.clone(),
                        },
                        _ => Call::QuickRun {
                            session: session.clone(),
                            project: project.clone(),
                            request: request.clone(),
                            guided_step: step_id,
                        },
                    };
                    let run = daemon.call::<QuickResult>(call);
                    match run.await {
                        Ok(result) => {
                            if let Some(problem) = result.problem {
                                if figure && !problem.message.starts_with("Missing R packages:") {
                                    missing.extend(problem.missing_packages);
                                    figure_errors.push(problem.message);
                                    continue;
                                }
                                failed = Some(problem.message.clone());
                                missing.extend(problem.missing_packages.iter().cloned());
                                stopped = Some(problem);
                                break;
                            }
                            results.push(result);
                        }
                        Err(err) => {
                            if figure {
                                figure_errors.push(crate::quick::plain_error(&err));
                                continue;
                            }
                            failed = Some(crate::quick::plain_error(&err));
                            break;
                        }
                    }
                }
            }
            let figures_failed = !figure_errors.is_empty();
            if figures_failed {
                figure_errors.extend(failed.take());
                failed = Some(figure_errors.join(" "));
                missing.sort();
                missing.dedup();
            }
            // Its kernel stopped: the step says so instead of the
            // daemon's error, unless the session's end already did. A stop
            // that ended R says that it was stopped (`guided_stopped`).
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
            // Stopped from the footer: the interrupted request came back
            // as an error, the next one never started, or the last ended
            // just before. The step says it was stopped.
            if stopping(&wb) {
                wb.guided_halted();
                return;
            }
            wb.update_quick(|q| {
                q.progress = None;
                q.phase = None;
                q.running = None;
                if blocked || failed.is_some() {
                    q.busy = None;
                    q.work = None;
                    q.stop = Stop::No;
                }
            });
            if let Some(inputs) = inputs {
                wb.guide.links.update(|l| l.update(inputs));
            }
            if blocked {
                if let Some(id) = step_id {
                    super::ai_work::failed(
                        &wb,
                        id,
                        "The Guide needs its input files before it can run.",
                    );
                }
                return;
            }
            wb.update_quick(|q| q.made = true);
            if let Some(id) = step_id {
                wb.guide.figures.invalidate(id);
                if failed.is_some() {
                    wb.guided_update(|analysis| {
                        if figures_failed || !missing.is_empty() {
                            incomplete_bulk_step(analysis, id);
                        }
                        super::bench_runs::cut_short(analysis, id);
                    });
                }
            }
            match failed {
                Some(err) => {
                    if let Some(id) = step_id {
                        super::ai_work::failed(&wb, id, &err);
                    }
                    wb.update_quick(|q| {
                        q.error = Some(err);
                        q.missing_packages = missing;
                        q.problem = stopped;
                    });
                }
                None => {
                    done(&wb, requests, results).await;
                    if wb.project_path().as_deref() != Some(&project) {
                        return;
                    }
                    // Stop as the results were being kept.
                    if stopping(&wb)
                        && wb.with_quick_untracked(|q| q.running.is_none()) == Some(true)
                    {
                        wb.guided_halted();
                        return;
                    }
                    let mut ended = None;
                    wb.update_quick(|q| {
                        // A completion can already have started drawing its
                        // plots: the step's work goes on in that run.
                        if q.running.is_none() && q.guide_draft.is_none() {
                            q.busy = None;
                            ended = q.work.take();
                            q.stop = Stop::No;
                        }
                    });
                    let took = ended
                        .as_ref()
                        .filter(|work| work.step.is_some() && work.step == step_id)
                        .map(|work| crate::workbench::now_ms() - work.started_ms);
                    // The step's "last time" is its own Run's, not a redraw's.
                    let own_run = ended.is_some_and(|work| work.run);
                    let outcome = step_id
                        .and_then(|id| wb.with_quick_untracked(|q| run_ended(q, id)))
                        .unwrap_or_else(|| Err("The step did not finish.".into()));
                    if let (Some(id), Some(took)) = (step_id, took)
                        && outcome.is_ok()
                    {
                        // In the settled format ("1m 52s", not "112 s"), and
                        // kept for the next run's "last time".
                        let name = wb
                            .guided_analysis()
                            .map_or(id.label(), |analysis| id.label_in(analysis.kind));
                        wb.notice.notice(finished_notice(name, took));
                        if own_run {
                            let (author, changes) = super::ai_work::attribution(&wb, id);
                            let changes = super::ai_work::history_changes(&wb, id, changes);
                            wb.guided_update(|analysis| {
                                let kept = keeps_history(analysis, id);
                                if let Some(step) = step_mut(analysis, id) {
                                    step.last_run_ms = Some(took.max(0) as u64);
                                    if kept {
                                        step.history.push(sandhill_proto::GuideHistory {
                                            at_ms: crate::workbench::now_ms(),
                                            elapsed_ms: step.last_run_ms,
                                            author: author.clone(),
                                            changes: changes.clone(),
                                            made_from: None,
                                            stopped_ms: None,
                                        });
                                    }
                                }
                            });
                            super::ai_work::finished(&wb, id);
                        }
                    } else if let Some(id) = step_id
                        && wb.with_quick_untracked(|q| q.work.is_none()) == Some(true)
                    {
                        let error = outcome.err();
                        let error = error.as_deref().unwrap_or("The step did not finish.");
                        super::ai_work::failed(&wb, id, error);
                    }
                }
            }
        });
    }

    /// Loads the count table again from `data/`, so a step never works on
    /// what the Console changed, and restores the labels saved on the card.
    pub(crate) fn guided_load_counts(&self) -> Option<(Vec<QuickRequest>, QuickCardTable)> {
        self.with_quick_untracked(|q| {
            let table = counts_table(q)?.clone();
            let analysis = q.analysis.as_ref()?;
            let organism = q.card.organism.as_ref().and_then(Known::usable);
            let requests = counts_requests(&table, analysis, organism.map(String::as_str));
            Some((requests, table))
        })
        .flatten()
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
            super::figure_options::apply_factors_all(
                std::slice::from_mut(&mut request),
                factors(&q.card),
            );
        });
        let Some((mut requests, _)) = self.guided_load_counts() else {
            return self.quick_fail("The count table hasn't loaded yet.");
        };
        requests.push(request);
        self.guided_run(None, "Drawing the plot...", requests, async |_, _, _| {});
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
        let Some((mut requests, table)) = self.guided_load_counts() else {
            return self.quick_fail("The count table hasn't loaded yet.");
        };
        let Some(quality) = self.with_quick_untracked(|q| quality_requests(q, &table)) else {
            return;
        };
        requests.extend(quality);
        // Its figures keep their options and the project's colours.
        let (earlier, colours) = self.guided_figure_options_before(GuidedStepId::Quality);
        super::figure_options::carry_options(&earlier, &mut requests, colours.as_ref());
        // And the factors their options colour and shape by (Q1363).
        let factors = self
            .with_quick_untracked(|q| crate::quick::factors(&q.card).to_vec())
            .unwrap_or_default();
        super::figure_options::apply_factors_all(&mut requests, &factors);
        self.guided_run(
            Some(GuidedStepId::Quality),
            "Checking the samples…",
            requests,
            async |wb, requests, mut results| {
                let quality = results.pop().unwrap_or_default();
                let checks: Vec<GuidedCheck> =
                    serde_json::from_value(quality.facts["checks"].clone()).unwrap_or_default();
                let warning = checks.iter().any(|c| c.outcome != GuidedOutcome::Pass);
                let figures = results
                    .into_iter()
                    .flat_map(|result| result.figures)
                    .collect();
                wb.guided_commit(|analysis| {
                    if let Some(step) = step_mut(analysis, GuidedStepId::Quality) {
                        step.status = if warning {
                            GuidedStatus::Warning
                        } else {
                            GuidedStatus::Done
                        };
                        step.requests = requests;
                        step.set_figures(figures);
                        step.checks = checks;
                        step.sentence = quality.sentence;
                        step.methods = quality.facts["methods"].as_str().map(str::to_string);
                        step.facts = quality.facts;
                    }
                    outdate_after(analysis, GuidedStepId::Quality);
                })
                .await;
            },
        );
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
        let formula = self.quick_input(|i| i.formula);
        let reduced = self.quick_input(|i| i.reduced);
        self.with_quick_untracked(|q| {
            changed_request(q, table, &formula, &reduced, &left_out(q), taken)
        })
        .flatten()
    }

    pub fn guided_design_problem(&self, table: &QuickCardTable) -> Option<String> {
        let formula = self.quick_input(|i| i.formula);
        let reduced = self.quick_input(|i| i.reduced);
        self.with_quick_untracked(|q| {
            let mut samples = usable(&table.samples)?;
            let excluded = left_out(q);
            samples.retain(|sample| !excluded.contains(sample));
            q.de.selected_problem(&q.card, table, &formula, &reduced, &samples)
        })
        .flatten()
    }

    pub fn guided_filter_problem(&self, table: &QuickCardTable) -> Option<&'static str> {
        self.with_quick_untracked(|q| {
            let excluded = left_out(q);
            let included = usable(&table.samples)?
                .iter()
                .filter(|sample| !excluded.contains(sample))
                .count();
            low_expression_filter(q, included).err()
        })
        .flatten()
    }

    /// Step 3: Find Changed Genes, then draw the plots for each comparison.
    pub fn guided_run_changed(&self) {
        let Some((mut requests, table)) = self.guided_load_counts() else {
            return self.quick_fail("The count table hasn't loaded yet.");
        };
        if let Some(problem) = self.guided_design_problem(&table) {
            return self.quick_fail(&problem);
        }
        if let Some(problem) = self.guided_filter_problem(&table) {
            return self.quick_fail(problem);
        }
        let mut taken: Vec<String> = self
            .with_quick_untracked(|q| {
                q.card
                    .tables
                    .iter()
                    .map(|t| t.name.clone())
                    .chain(q.outputs.iter().map(|(n, _)| n.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let Some(request) = self.guided_changed_request(&table, &mut taken) else {
            return self.quick_fail("Choose at least one comparison first.");
        };
        requests.push(request);
        // Run closes the choices and the cutoffs (Juanjose, 2026-12-15, F2):
        // while it runs the page says in one line what runs. One update, so
        // the step is drawn once.
        self.update_quick(|q| {
            q.show_differential = false;
            if q.open == Some(crate::quick::Item::Cutoffs) {
                q.open = None;
            }
        });
        let gene_ids = usable(&table.gene_ids);
        // The figures' options, before the run replaces the requests
        // (`figure_options::carry_options`).
        let (earlier, colours) = self.guided_figure_options_before(GuidedStepId::Changed);
        self.guided_run(
            Some(GuidedStepId::Changed),
            "Finding changed genes…",
            requests,
            async move |wb, requests, mut results| {
                let result = results.pop().unwrap_or_default();
                let outputs: Vec<String> = result
                    .differential
                    .iter()
                    .map(|d| d.table.file.clone())
                    .collect();
                // The results tables, one per comparison; not the normalized one.
                let compared: Vec<(String, String)> = result
                    .differential
                    .iter()
                    .filter_map(|d| {
                        let c = d.info.comparison.as_ref()?.usable()?;
                        Some((d.table.name.clone(), comparison_label(c)))
                    })
                    .collect();
                let methods = result.facts["methods"].as_str().map(str::to_string);
                let checks = wb.guided_sample_checks();
                if !wb
                    .guided_commit(|analysis| {
                        if let Some(step) = step_mut(analysis, GuidedStepId::Changed) {
                            // The tables are ready. The step finishes when its figures are ready.
                            step.status = GuidedStatus::NotRun;
                            step.requests = requests;
                            step.outputs = outputs;
                            step.set_figures(Vec::new());
                            step.sentence = result.sentence;
                            step.methods = methods;
                            step.facts = result.facts;
                            step.checks = checks;
                        }
                        outdate_after(analysis, GuidedStepId::Changed);
                    })
                    .await
                {
                    return;
                }
                wb.update_quick(|q| {
                    for output in result.differential {
                        add_differential_table(q, output, gene_ids);
                    }
                });
                wb.quick_save_card();
                let mut plots = wb.guided_changed_plots(compared);
                carry_plot_options(&earlier, &mut plots, colours.as_ref());
                // The figures saved from the Signal, drawn again with the step.
                let views = wb
                    .with_quick_untracked(|q| {
                        let analysis = q.analysis.as_ref()?;
                        Some(super::signal_figures::carried_views(
                            analysis, &q.card, &earlier, &plots,
                        ))
                    })
                    .flatten()
                    .unwrap_or_default();
                plots.extend(views);
                if plots.is_empty() {
                    wb.update_quick(|q| {
                        run_failed(q, "No figures could be prepared for the comparison.".into());
                    });
                    return;
                }
                wb.guided_plots_into(GuidedStepId::Changed, plots, false, true);
            },
        );
    }

    /// A step's requests as last run and the project's colours, for the
    /// figures' options to carry over when it runs again.
    pub(crate) fn guided_figure_options_before(
        &self,
        id: GuidedStepId,
    ) -> (Vec<QuickRequest>, Option<sandhill_proto::QuickColours>) {
        self.with_quick_untracked(|q| {
            let analysis = q.analysis.as_ref()?;
            Some((
                step(analysis, id)
                    .map(|s| s.requests.clone())
                    .unwrap_or_default(),
                analysis.figure_colours.clone(),
            ))
        })
        .flatten()
        .unwrap_or_default()
    }

    /// Plot requests for each results table that was made.
    fn guided_changed_plots(&self, tables: Vec<(String, String)>) -> Vec<(QuickRequest, String)> {
        self.with_quick_untracked(|q| {
            let mut plots = Vec::new();
            let atac = q
                .analysis
                .as_ref()
                .filter(|a| super::atac_steps::is_atac(a));
            for (table, label) in tables {
                let Some(card_table) = q.card.tables.iter().find(|t| t.name == table) else {
                    continue;
                };
                let mut settings = settings(&q.card, card_table, "");
                // Regions: the MA plot first, said as opened and closed.
                let order = if let Some(analysis) = atac {
                    super::atac_steps::plot_settings(
                        &mut settings,
                        super::atac_steps::nearby_ran(analysis),
                        analysis.kind,
                    );
                    [QuickPlot::Ma, QuickPlot::Volcano, QuickPlot::ResultsHeatmap]
                } else {
                    [QuickPlot::Volcano, QuickPlot::Ma, QuickPlot::ResultsHeatmap]
                };
                for plot in order {
                    if plot == QuickPlot::Ma && settings.mean.is_none() {
                        continue;
                    }
                    plots.push((
                        QuickRequest::Plot {
                            plot,
                            settings: Box::new(settings.clone()),
                            table: table.clone(),
                            output: None,
                        },
                        label.clone(),
                    ));
                }
                // Regions: the signal at the most changed ones, from the
                // run's tracks (genome-browser-plan, section 6).
                if let Some(analysis) = atac
                    && let Some(top) =
                        super::signal_figures::top_request(analysis, &q.card, &table, &settings)
                {
                    plots.push((top, label.clone()));
                }
            }
            plots
        })
        .unwrap_or_default()
    }

    /// Draws each `(plot request, what it shows)` and records them as the
    /// step's `plot` requests, so the report draws them too; with
    /// `step_sentence`, what they say becomes the step's sentence. One run
    /// for them all: a second can't start while the first draws.
    pub fn guided_plots_into(
        &self,
        id: GuidedStepId,
        plots: Vec<(QuickRequest, String)>,
        step_sentence: bool,
        finish_step: bool,
    ) {
        self.guided_plots_into_run(id, plots, step_sentence, finish_step, None);
    }

    fn guided_plots_into_run(
        &self,
        id: GuidedStepId,
        plots: Vec<(QuickRequest, String)>,
        step_sentence: bool,
        finish_step: bool,
        cutoff_edit: Option<Recut>,
    ) {
        let (mut requests, labels): (Vec<QuickRequest>, Vec<String>) = plots.into_iter().unzip();
        if requests.is_empty() {
            return;
        }
        if id == GuidedStepId::Changed {
            self.with_quick_untracked(|q| {
                super::figure_options::apply_factors_all(&mut requests, factors(&q.card));
            });
        }
        for request in &mut requests {
            if let QuickRequest::Plot { plot, settings, .. } = request {
                super::figure_options::use_current_label_rule(*plot, settings);
            }
        }
        // Figures drawn again after Change… (`finish_step` off) start no
        // step run of their own: the step's "last time" stays its Run's.
        let redraw = !finish_step
            && self
                .with_quick_untracked(|q| q.work.as_ref().is_none_or(|w| w.step != Some(id)))
                .unwrap_or(false);
        self.guided_run(
            Some(id),
            if cutoff_edit.is_some() {
                "Updating changed genes and figures…"
            } else {
                "Drawing the plots…"
            },
            requests,
            async move |wb, mut requests, results| {
                let mut said = Vec::new();
                let mut facts = Vec::new();
                let mut figures = Vec::new();
                for ((request, label), result) in requests.iter().zip(labels).zip(results) {
                    figures.extend(result.figures);
                    let QuickRequest::Plot { plot, table, .. } = request else {
                        continue;
                    };
                    if id != GuidedStepId::Changed || *plot == QuickPlot::Volcano {
                        if let Some(sentence) = result.sentence {
                            said.push(format!("{label}: {sentence}"));
                        }
                        if id == GuidedStepId::Changed {
                            facts.push(serde_json::json!({"table": table, "counts": result.facts}));
                        }
                    }
                }
                let said = (!said.is_empty()).then(|| said.join(" "));
                let shown = said.clone();
                if cutoff_edit.is_some() {
                    requests.retain(|r| {
                        !matches!(
                            r,
                            QuickRequest::Plot {
                                plot: QuickPlot::TopGenes,
                                ..
                            }
                        )
                    });
                }
                if wb
                    .guided_commit(|analysis| {
                        if let Some(edit) = &cutoff_edit {
                            if let Some(panel) = &edit.panel {
                                figure_options::prepare_cutoff_options(analysis, panel);
                            }
                            recut(analysis, edit.cutoffs);
                        }
                        if let Some(step) = step_mut(analysis, id) {
                            if finish_step {
                                step.status = GuidedStatus::Done;
                            }
                            put_plots(step, requests);
                            step.set_figures(figures);
                            if id == GuidedStepId::Changed {
                                if cutoff_edit.is_some()
                                    && let Some(method) = facts
                                        .first()
                                        .and_then(|f| f["counts"]["cutoff_method"].as_str())
                                {
                                    update_cutoff_method(&mut step.methods, method);
                                }
                                step.facts["comparisons"] = serde_json::Value::Array(facts);
                            }
                            if step_sentence && said.is_some() {
                                step.sentence = said;
                            }
                        }
                    })
                    .await
                {
                    wb.update_quick(|q| {
                        q.sentence = shown;
                        if let Some(edit) = &cutoff_edit {
                            q.card.cutoffs = edit.cutoffs;
                        }
                    });
                    if let Some(edit) = cutoff_edit {
                        wb.quick_save_card();
                        if let Some(session) =
                            wb.with_quick_untracked(|q| q.loaded_in.clone()).flatten()
                        {
                            wb.side.data.finished(wb, &session);
                        }
                        if !edit.elsewhere.is_empty() {
                            let later = wb.clone();
                            let project = wb.project_path();
                            wb.task(async move {
                                nsh_core::prelude::timer(std::time::Duration::ZERO).await;
                                if later.project_path() == project {
                                    later.guided_redraw_figures(edit.elsewhere);
                                }
                            });
                        }
                    }
                }
            },
        );
        if redraw {
            self.update_quick(|q| {
                if let Some(work) = q.work.as_mut().filter(|w| w.step == Some(id)) {
                    work.run = false;
                }
            });
        }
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
        let mut elsewhere = Vec::new();
        let mut requests = self.guided_analysis().map_or_else(Vec::new, |mut draft| {
            if let Some(panel) = &panel {
                elsewhere = figure_options::prepare_cutoff_options(&mut draft, panel);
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
        let plots = requests
            .into_iter()
            .map(|request| {
                let label = match &request {
                    QuickRequest::Plot {
                        table, settings, ..
                    } => settings
                        .comparison
                        .as_ref()
                        .map_or_else(|| table.clone(), comparison_label),
                    _ => String::new(),
                };
                (request, label)
            })
            .collect();
        self.guided_plots_into_run(
            GuidedStepId::Changed,
            plots,
            true,
            false,
            Some(Recut {
                cutoffs,
                panel,
                elsewhere,
            }),
        );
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
        let comparisons: Vec<QuickComparison> = results.into_iter().map(|(_, c)| c).collect();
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
        let (earlier, colours) = self.guided_figure_options_before(GuidedStepId::Pathways);
        self.guided_run(
            Some(GuidedStepId::Pathways),
            "Finding enriched pathways…",
            requests,
            async move |wb, requests, results| {
                let mut said = Vec::new();
                let mut outputs = Vec::new();
                let mut facts = Vec::new();
                let mut plots = Vec::new();
                let mut methods = None;
                let mut tables = Vec::new();
                let mut gmt = None;
                let enriched = requests
                    .iter()
                    .zip(results)
                    .filter_map(|(request, result)| match request {
                        QuickRequest::Enrich { settings, .. } => Some((settings, result)),
                        _ => None,
                    });
                for ((settings, result), c) in enriched.zip(&comparisons) {
                    let label = comparison_label(c);
                    if let Some(sentence) = &result.sentence {
                        said.push(format!("{label}: {sentence}"));
                    }
                    outputs.extend(result.tables.iter().map(|t| t.file.clone()));
                    outputs.push(format!("{}/{}.rds", settings.directory, settings.object));
                    if methods.is_none() {
                        methods = result.facts["methods"].as_str().map(str::to_string);
                    }
                    // After a run, the GMT file is the folder's copy, which
                    // later runs and the record use.
                    if let Some(kept) = result.facts["gmt"].as_str() {
                        gmt = Some(kept.to_string());
                    }
                    if found_any(&result) {
                        plots.extend(
                            result_plots(settings.choices.method)
                                .iter()
                                .map(|&plot| (plot_request(plot, settings), label.clone())),
                        );
                    }
                    facts.push(
                        serde_json::json!({"table": settings.object, "counts": result.facts}),
                    );
                    tables.extend(result.tables);
                }
                if !wb
                    .guided_commit(|analysis| {
                        if let Some(step) = step_mut(analysis, GuidedStepId::Pathways) {
                            step.status = if plots.is_empty() {
                                GuidedStatus::Done
                            } else {
                                GuidedStatus::NotRun
                            };
                            step.requests = requests;
                            step.outputs = outputs;
                            step.set_figures(Vec::new());
                            step.sentence = (!said.is_empty()).then(|| said.join(" "));
                            step.methods = methods;
                            step.facts = serde_json::json!({"comparisons": facts});
                        }
                        outdate_after(analysis, GuidedStepId::Pathways);
                    })
                    .await
                {
                    return;
                }
                if let Some(gmt) = gmt {
                    wb.update_quick(|q| q.card.enrichment.gmt = Some(gmt));
                }
                wb.quick_add_tables(tables);
                carry_plot_options(&earlier, &mut plots, colours.as_ref());
                wb.guided_plots_into(GuidedStepId::Pathways, plots, false, true);
            },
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
                run: false,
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

/// The options of the earlier figures of the same kind and comparison,
/// and the project's colours, on freshly made plot requests.
pub(crate) fn carry_plot_options(
    earlier: &[QuickRequest],
    plots: &mut [(QuickRequest, String)],
    colours: Option<&sandhill_proto::QuickColours>,
) {
    let mut requests: Vec<QuickRequest> = plots.iter().map(|(r, _)| r.clone()).collect();
    super::figure_options::carry_options(earlier, &mut requests, colours);
    for ((request, _), carried) in plots.iter_mut().zip(requests) {
        *request = carried;
    }
}

#[cfg(test)]
mod save_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::{GuidedKind, GuidedLanguage};

    #[test]
    fn a_bulk_step_with_a_failed_figure_is_unfinished() {
        let mut analysis = GuidedAnalysis {
            figure_colours: None,
            version: 1,
            kind: GuidedKind::BulkAtacseq,
            language: GuidedLanguage::R,
            name: "Human ATAC-seq".into(),
            inputs: Vec::new(),
            reads: None,
            imaging: None,
            qpcr: None,
            blots: None,
            geo_symbol_package: None,
            steps: vec![
                GuidedStep::new(GuidedStepId::Samples),
                GuidedStep::new(GuidedStepId::Quality),
                GuidedStep::new(GuidedStepId::NearbyGenes),
            ],
            report_file: None,
            report_sha256: None,
            design: None,
        };
        incomplete_bulk_step(&mut analysis, GuidedStepId::Quality);
        assert_eq!(analysis.steps[1].status, GuidedStatus::NotRun);
        for step in &mut analysis.steps {
            step.status = GuidedStatus::Done;
        }
        incomplete_bulk_step(&mut analysis, GuidedStepId::Quality);
        assert_eq!(analysis.steps[0].status, GuidedStatus::Done);
        assert_eq!(analysis.steps[1].status, GuidedStatus::OutOfDate);
        assert_eq!(analysis.steps[2].status, GuidedStatus::OutOfDate);
    }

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

    /// Whatever else went wrong meanwhile, a run is judged by its own end:
    /// the step's result kept, or why it couldn't be. A step that ran again
    /// is still marked finished from the time before when it couldn't be.
    #[test]
    fn a_run_is_judged_by_its_own_errors() {
        let id = GuidedStepId::Quality;
        let other = "The suggestion couldn't be recorded: disk full";
        for status in [
            GuidedStatus::NotRun,
            GuidedStatus::Done,
            GuidedStatus::Warning,
            GuidedStatus::OutOfDate,
        ] {
            let mut analysis = GuidedAnalysis {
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
                steps: vec![GuidedStep::new(id)],
                report_file: None,
                report_sha256: None,
                design: None,
            };
            analysis.steps[0].status = status;
            let work = Work {
                step: Some(id),
                started_ms: 0,
                words: "Checking the samples…".into(),
                session: None,
                run: true,
            };
            let mut q = Quick {
                analysis: Some(analysis),
                work: Some(work),
                running: Some(("r".into(), Some(id))),
                ..Quick::default()
            };
            let kept = finished(status);

            // During its requests, any error is something else's.
            run_failed(&mut q, other.into());
            assert_eq!(q.error.as_deref(), Some(other));
            assert_eq!(run_ended(&q, id).is_ok(), kept, "{status:?}");
            if !kept {
                assert_eq!(run_ended(&q, id).unwrap_err(), "The step did not finish.");
            }

            // Its results couldn't be kept, and then something else failed.
            q.running = None;
            run_failed(&mut q, "The analysis can't be saved: disk full".into());
            q.error = Some(other.into());
            assert_eq!(
                run_ended(&q, id).unwrap_err(),
                "The analysis can't be saved: disk full"
            );
        }
    }

    #[test]
    fn single_cells_own_steps_keep_history_and_drawn_figures_do_not() {
        use GuidedStepId::*;
        let kept = |kind, language, id| {
            let analysis = serde_json::from_value(serde_json::json!({
                "version": 1, "kind": kind, "language": language, "name": "one",
                "inputs": [], "steps": [],
            }))
            .unwrap();
            keeps_history(&analysis, id)
        };
        for language in [GuidedLanguage::R, GuidedLanguage::Python] {
            for id in [Samples, Quality, Names, Compare] {
                assert!(kept(GuidedKind::SingleCell, language, id), "{id:?}");
            }
        }
        let r = GuidedLanguage::R;
        assert!(kept(GuidedKind::BulkRnaseq, r, Quality));
        assert!(kept(GuidedKind::Rtqpcr, r, CompareGroups));
        assert!(!kept(GuidedKind::Rtqpcr, r, ReferenceGenes));
        assert!(!kept(GuidedKind::WesternBlot, r, Normalise));
    }

    /// Quality check in single-cell when no cell passes: it ran, saved
    /// nothing, and its failed check says why.
    #[test]
    fn a_run_that_saved_nothing_says_which_check_failed() {
        let id = GuidedStepId::Quality;
        let text = "No cells pass these cutoffs.";
        let analysis = serde_json::from_value(serde_json::json!({
            "version": 1, "kind": "single-cell", "name": "Cells", "inputs": [],
            "steps": [{"id": id, "status": "not-run", "checks": [
                {"outcome": "pass", "text": "Three samples."},
                {"outcome": "fail", "text": text},
            ]}],
        }))
        .unwrap();
        let q = Quick {
            analysis: Some(analysis),
            ..Quick::default()
        };
        assert_eq!(run_ended(&q, id).unwrap_err(), text);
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
