//! The same application-owned run card in the Guide and its conversation.

use std::collections::HashMap;

use nsh_core::prelude::*;
use sandhill_proto::client::ClientError;
use sandhill_proto::{
    AppRequest, Call, GuideAuthor, GuideChangeRow, GuideHistory, GuideNotebook, GuideNotebookState,
    GuideReportFigure, GuideRunCard, GuidedAnalysis, GuidedKind, GuidedStatus, GuidedStepId,
    ImageComparison, QuickDeSettings, QuickRequest,
};
use serde_json::{Value, json};

use super::ai_requests::{Active, Next, Requests, Revision, Run};
use super::{ai, atac_steps, images, step, view::t};
use crate::look;
use crate::quick::single_cell;
use crate::quick::view::{gp, line};
use crate::welcome::widgets::{self, Kind, Size};
use crate::workbench::{Workbench, now_ms};

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Work {
    requests: Requests,
    /// Answers the background program couldn't be told, told again before
    /// the next message ([`tell_again`]).
    untold: Vec<Told>,
    notebooks: HashMap<String, GuideNotebookState>,
    figures: Vec<GuideReportFigure>,
    removing: Option<String>,
    notebook_run: Option<(String, Vec<String>, i64)>,
    before_changed: Option<QuickDeSettings>,
    before_compared: Option<ImageComparison>,
    /// What a single-cell step last ran with, as it runs again.
    before_cells: Option<QuickRequest>,
}

/// What came of a request: its number, its conversation and the result.
type Told = (u64, String, Value);

/// A step as this analysis's Guide names it ("Find changed regions").
fn name_in(wb: &Workbench, id: GuidedStepId) -> &'static str {
    wb.with_quick_untracked(|quick| quick.analysis.as_ref().map(|analysis| analysis.kind))
        .flatten()
        .map_or_else(|| id.label(), |kind| id.label_in(kind))
}

/// Changes the requests, for what follows from it.
fn requests<T>(wb: &Workbench, change: impl FnOnce(&mut Requests) -> T) -> T {
    let mut after = None;
    wb.guide
        .ai_work
        .update(|work| after = Some(change(&mut work.requests)));
    after.expect("a signal's update runs at once")
}

pub(crate) fn waiting(wb: &Workbench) -> bool {
    wb.guide
        .ai_work
        .with(|work| work.requests.pending().is_some())
}

pub(crate) fn notification(wb: &Workbench) -> Option<(String, crate::agents::notify::Asked)> {
    wb.guide.ai_work.with_untracked(|work| {
        let run = work.requests.pending()?;
        Some((
            run.card.author.conversation.clone(),
            crate::agents::notify::Asked {
                id: format!("guide-run-{}", run.id),
                words: format!("Asks to run {}", name_in(wb, run.card.request.step)),
                at_ms: Some(run.queued_ms),
            },
        ))
    })
}

fn answer(wb: &Workbench, id: u64, result: Result<Value, String>) {
    if let Some(daemon) = wb.daemon() {
        let (result, error) = match result {
            Ok(value) => (Some(value), None),
            Err(error) => (None, Some(error)),
        };
        daemon.fire(Call::Answer { id, result, error });
    }
}

fn revision(wb: &Workbench) -> Revision {
    wb.with_quick_untracked(|quick| quick.analysis.as_ref().map(Revision::of))
        .flatten()
        .unwrap_or_default()
}

/// What a single-cell step last ran with; `None` in the other Guides.
fn cells_ran_with(wb: &Workbench, id: GuidedStepId) -> Option<QuickRequest> {
    wb.with_quick_untracked(|quick| {
        let analysis = quick.analysis.as_ref()?;
        (analysis.kind == GuidedKind::SingleCell)
            .then(|| step(analysis, id)?.requests.last().cloned())
            .flatten()
    })
    .flatten()
}

/// Why single-cell's step can't run with what its page shows, if it can't
/// (tracked). The other Guides' steps say it as they start.
fn cells_problem(wb: &Workbench, id: GuidedStepId) -> Option<String> {
    let shown = super::view::shown(wb).filter(super::view::Shown::single_cell)?;
    single_cell::agent::problem(&shown, id)
}

pub(super) fn before_run(wb: &Workbench, step: Option<GuidedStepId>) {
    let cells = step.and_then(|id| cells_ran_with(wb, id));
    wb.guide.ai_work.update(|work| work.before_cells = cells);
    if step == Some(GuidedStepId::Changed) {
        let previous = wb
            .with_quick_untracked(|quick| quick.analysis.as_ref().and_then(ai::ran_with).cloned())
            .flatten();
        wb.guide
            .ai_work
            .update(|work| work.before_changed = previous);
    }
    if step == Some(GuidedStepId::CompareGroups) {
        let previous = wb
            .with_quick_untracked(|quick| quick.analysis.as_ref().and_then(compared))
            .flatten();
        wb.guide
            .ai_work
            .update(|work| work.before_compared = previous);
    }
}

/// The comparison RT-qPCR's or Western blot's Compare groups last ran.
fn compared(analysis: &GuidedAnalysis) -> Option<ImageComparison> {
    let step = step(analysis, GuidedStepId::CompareGroups)?;
    step.requests.iter().find_map(|request| match request {
        QuickRequest::QpcrCompare { settings, .. } => Some(settings.comparison.clone()),
        _ => None,
    })
}

pub(super) fn history_changes(
    wb: &Workbench,
    step: GuidedStepId,
    chosen: Vec<GuideChangeRow>,
) -> Vec<GuideChangeRow> {
    if step == GuidedStepId::CompareGroups {
        let before = wb
            .guide
            .ai_work
            .with_untracked(|work| work.before_compared.clone());
        let after = wb
            .with_quick_untracked(|quick| quick.analysis.as_ref().and_then(compared))
            .flatten();
        return before
            .zip(after)
            .map_or(chosen, |(before, after)| after.rows_since(&before));
    }
    let before = wb
        .guide
        .ai_work
        .with_untracked(|work| work.before_cells.clone());
    if let (Some(before), Some(after)) = (before, cells_ran_with(wb, step)) {
        return single_cell::agent::changed_choices(&before, &after);
    }
    if step != GuidedStepId::Changed {
        return chosen;
    }
    let before = wb
        .guide
        .ai_work
        .with_untracked(|work| work.before_changed.clone());
    let after = wb
        .with_quick_untracked(|quick| quick.analysis.as_ref().and_then(ai::ran_with).cloned())
        .flatten();
    let (Some(before), Some(after)) = (before, after) else {
        return chosen;
    };
    with_chosen(chosen, changed_choices(before, after))
}

/// History's rows of a run asked for with choices: the ones the card
/// said, and Normalise by, which a card can't say because it is the
/// analyst's own.
fn with_chosen(
    mut chosen: Vec<GuideChangeRow>,
    changed: Vec<GuideChangeRow>,
) -> Vec<GuideChangeRow> {
    if chosen.is_empty() {
        return changed;
    }
    chosen.extend(
        changed
            .into_iter()
            .filter(|row| row.label == atac_steps::NORMALISE_BY),
    );
    chosen
}

/// What a run by hand of Find changed genes or regions chose otherwise
/// than the run before it, for its line in History.
fn changed_choices(before: QuickDeSettings, after: QuickDeSettings) -> Vec<GuideChangeRow> {
    let mut rows = sandhill_proto::GuideChanges {
        method: Some(after.method),
        batch: Some(after.batch),
        cores: None,
    }
    .rows(Some(&before));
    if let (Some(from), Some(to)) = (before.normalise, after.normalise)
        && from != to
    {
        rows.push(GuideChangeRow {
            label: atac_steps::NORMALISE_BY.into(),
            from: Some(atac_steps::normalise_name(from).into()),
            to: atac_steps::normalise_name(to).into(),
        });
    }
    if before.design.formula != after.design.formula {
        rows.push(GuideChangeRow {
            label: "Design".into(),
            from: Some(before.design.formula),
            to: after.design.formula,
        });
    }
    rows
}

pub(crate) fn on_request(wb: &Workbench, request: AppRequest) {
    if wb.project_path().as_deref() != Some(&request.project) {
        return;
    }
    if request.method == "guide_notebook" {
        if let Ok(notebook) = serde_json::from_value::<GuideNotebook>(request.params) {
            wb.open_file(notebook.file);
        }
        return;
    }
    let Ok(card) = serde_json::from_value::<GuideRunCard>(request.params) else {
        return answer(
            wb,
            request.id,
            Err("Sandhill could not read the run request.".into()),
        );
    };
    if wb.guide.ai_work.with_untracked(|work| work.requests.busy())
        || wb.with_quick_untracked(|quick| quick.running.is_some() || quick.guide_draft.is_some())
            != Some(false)
        || wb.guide.images.with_untracked(|g| g.running.is_some())
    {
        return answer(
            wb,
            request.id,
            Err("The Guide already has a run or a Run card waiting.".into()),
        );
    }
    // What the analyst has open or unfinished on a step's page is said now,
    // rather than run past.
    let asked = &card.request;
    let problem = window_problem(wb, asked.step)
        .map(str::to_owned)
        .or_else(|| {
            std::iter::once(&asked.step)
                .chain(&asked.then)
                .find_map(|step| untracked(|| cells_problem(wb, *step)))
        });
    if let Some(problem) = problem {
        return answer(wb, request.id, Err(problem));
    }
    let rows = wb
        .with_quick_untracked(|quick| {
            let mut proposed = quick.de.clone();
            ai::apply(&mut proposed, &card.request.changes);
            card.request
                .changes
                .rows(None)
                .into_iter()
                .filter_map(|row| {
                    let from = ai::form_says(&quick.de, &row.label);
                    let to = ai::form_says(&proposed, &row.label)?;
                    (from.as_ref() != Some(&to)).then_some(GuideChangeRow {
                        label: row.label,
                        from,
                        to,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let run = Run {
        id: request.id,
        project: request.project,
        card,
        queued_ms: now_ms(),
        rows,
        revision: revision(wb),
    };
    let conversation = run.card.author.conversation.clone();
    if requests(wb, |requests| requests.ask(run)) {
        crate::agents::notify::guide_changed(wb, &conversation);
    }
}

fn stale(wb: &Workbench, run: &Run) -> bool {
    revision(wb) != run.revision
        || wb.with_quick_untracked(|q| {
            run.rows
                .iter()
                .any(|row| ai::form_says(&q.de, &row.label) != row.from)
        }) != Some(false)
}

fn decide(wb: &Workbench, id: u64, run_it: bool) {
    let Some(run) = wb
        .guide
        .ai_work
        .with_untracked(|work| work.requests.pending().filter(|run| run.id == id).cloned())
    else {
        return;
    };
    if wb.project_path().as_deref() != Some(&run.project) {
        return;
    }
    if !run_it {
        if requests(wb, |requests| requests.decline(id)).is_some() {
            crate::agents::notify::guide_changed(wb, &run.card.author.conversation);
            tell(wb, &run, declined(&run));
        }
        return;
    }
    if stale(wb, &run) || untracked(|| cells_problem(wb, run.card.request.step)).is_some() {
        return;
    }
    if !ready(wb, run.card.request.step)
        || wb
            .guide
            .links
            .with_untracked(|links| links.locating.is_some())
    {
        return;
    }
    let Some(step) = requests(wb, |requests| requests.accept(id)) else {
        return;
    };
    if step == GuidedStepId::Changed {
        wb.update_quick(|q| ai::apply(&mut q.de, &run.card.request.changes));
    }
    crate::agents::notify::guide_changed(wb, &run.card.author.conversation);
    start(wb, step);
}

/// Starts a step of an approved request, as its own Run button does.
fn start(wb: &Workbench, step: GuidedStepId) {
    // What the footer would say in place of Run: the request was checked
    // when it came, and the Guide may have changed since.
    let Some(analysis) = wb.guided_analysis() else {
        return failed(wb, step, "The Guide was closed.");
    };
    if let Some(problem) = analysis
        .agent_problem(step)
        .or_else(|| window_problem(wb, step))
    {
        return failed(wb, step, problem);
    }
    let cells = analysis.kind == GuidedKind::SingleCell;
    if cells {
        if let Some(problem) = untracked(|| cells_problem(wb, step)) {
            return failed(wb, step, &problem);
        }
        // Right after Compare conditions, its gene sets aren't listed yet:
        // whether they are here decides if Pathways can run.
        if step == GuidedStepId::Pathways
            && let Some(listed) = wb.py_libraries_unlisted()
        {
            let wb = wb.clone();
            wb.clone().task(async move {
                listed.await;
                let waits = wb.guide.ai_work.with_untracked(|work| {
                    work.requests
                        .active()
                        .is_some_and(|active| active.step == step)
                });
                if waits {
                    start(&wb, step);
                }
            });
            return;
        }
    }
    match step {
        _ if cells => single_cell::agent::run(wb, step),
        GuidedStepId::CompareGroups => match analysis.kind {
            GuidedKind::Rtqpcr => wb.qpcr_compare(None),
            GuidedKind::WesternBlot => wb.blots_compare(None),
            GuidedKind::Immunofluorescence => wb.images_compare(),
            _ => (),
        },
        GuidedStepId::ImageQuality => wb.images_check(),
        GuidedStepId::FindCells => wb.images_find(false),
        GuidedStepId::Quality => wb.guided_run_quality(),
        GuidedStepId::NearbyGenes => wb.guided_run_nearby(),
        GuidedStepId::Changed => wb.guided_run_changed(),
        GuidedStepId::Motifs => wb.guided_run_motifs(),
        GuidedStepId::Pathways => wb.guided_run_pathways(),
        _ => (),
    }
    if !under_way(wb, step) {
        not_started(wb, step);
    }
}

/// Whether the step runs, or waits for the R that is starting for it
/// (RT-qPCR and Western blot need none before their last steps).
fn under_way(wb: &Workbench, step: GuidedStepId) -> bool {
    images_at_work(wb)
        || wb.with_quick_untracked(|q| {
            q.running.as_ref().is_some_and(|(_, id)| *id == Some(step))
                || bench(q.analysis.as_ref()) && q.rerun.is_some() && q.busy.is_some()
        }) == Some(true)
}

/// A step that needs R on a device without it.
pub(crate) const NO_R: &str = "Sandhill found no R to run this step in.";

fn not_started(wb: &Workbench, step: GuidedStepId) {
    let error = wb
        .with_quick_untracked(|q| q.error.clone().or_else(|| q.not_ready.then(|| NO_R.into())))
        .flatten()
        .or_else(|| wb.guide.images.with_untracked(|g| g.error.clone()))
        .unwrap_or_else(|| "This step could not start. Check its choices in the Guide.".into());
    if wb.with_quick_untracked(|q| bench(q.analysis.as_ref())) == Some(true) {
        // Nothing runs later for a request that was answered.
        wb.update_quick(|q| q.rerun = None);
    }
    failed(wb, step, &error);
}

/// R is ready, or didn't start, for what waited for it (`stopped`): an
/// approved step that isn't running now is answered, once.
pub(crate) fn r_settled(wb: &Workbench) {
    if wb.with_quick_untracked(|q| bench(q.analysis.as_ref())) != Some(true) {
        return;
    }
    let step = wb
        .guide
        .ai_work
        .with_untracked(|work| work.requests.active().map(|active| active.step));
    if let Some(step) = step
        && !under_way(wb, step)
    {
        not_started(wb, step);
    }
}

/// RT-qPCR and Western blot: R starts with the first step that needs it.
fn bench(analysis: Option<&GuidedAnalysis>) -> bool {
    analysis.is_some_and(|a| matches!(a.kind, GuidedKind::Rtqpcr | GuidedKind::WesternBlot))
}

/// An immunofluorescence job runs, or a save or a start is on its way.
fn images_at_work(wb: &Workbench) -> bool {
    wb.guide
        .images
        .with_untracked(|g| g.sending || g.running.is_some())
}

/// What only this window knows and the footer would say in place of Run.
/// Add and Find the Cells installs something, so it stays the analyst's.
fn window_problem(wb: &Workbench, step: GuidedStepId) -> Option<&'static str> {
    let images = wb.with_quick_untracked(|q| q.analysis.as_ref().is_some_and(images::is_images));
    if images != Some(true) {
        return None;
    }
    wb.guide.images.with_untracked(|g| match step {
        GuidedStepId::FindCells => {
            let finder = g.cells.settings.finder;
            let reviewed = matches!(g.cells.review_for(finder), Some(Ok(_)));
            (reviewed && !g.cells.ready(finder)).then_some(
                "The cell finder isn’t installed. The analyst can press Add and Find the Cells in Find the cells.",
            )
        }
        GuidedStepId::CompareGroups => {
            let none = g.cells.measures.as_ref().is_some_and(Vec::is_empty);
            (none && matches!(g.cells.plan, Some(Ok(_))))
                .then_some("Tick at least one measure in Compare groups first.")
        }
        _ => None,
    })
}

/// Whether Run on the card can start `step` now: nothing is at work, and
/// no choice of the step is open and unsaved, which the run would not use.
fn ready(wb: &Workbench, step: GuidedStepId) -> bool {
    let session = wb.with_quick(|q| {
        let idle = q.busy.is_none() && q.guide_draft.is_none();
        (
            idle,
            q.loaded_in.is_some(),
            q.analysis.as_ref().map(|a| a.kind),
        )
    });
    let Some((true, loaded, kind)) = session else {
        return false;
    };
    match kind {
        Some(GuidedKind::Rtqpcr) => wb.guide.qpcr.with(|g| !g.sending && g.changing.is_none()),
        Some(GuidedKind::WesternBlot) => {
            wb.guide.blots.with(|g| !g.sending && g.changing.is_none())
        }
        Some(GuidedKind::Immunofluorescence) => wb.guide.images.with(|g| {
            let settled = !g.waiting() && g.running.is_none();
            settled
                && match step {
                    GuidedStepId::FindCells => {
                        g.cells.change.is_none() && g.cells.ready(g.cells.settings.finder)
                    }
                    GuidedStepId::CompareGroups => {
                        !g.cells.compare_change
                            && g.cells.measures.as_ref().is_some_and(|m| !m.is_empty())
                    }
                    _ => true,
                }
        }),
        _ => loaded,
    }
}

pub(super) fn attribution(
    wb: &Workbench,
    step: GuidedStepId,
) -> (Option<GuideAuthor>, Vec<GuideChangeRow>) {
    wb.guide.ai_work.with_untracked(|work| {
        work.requests
            .active()
            .filter(|run| run.step == step)
            .map_or_else(
                || (None, Vec::new()),
                |run| {
                    (
                        Some(run.run.card.author.clone()),
                        if run.run.card.request.step == step {
                            run.run.rows.clone()
                        } else {
                            Vec::new()
                        },
                    )
                },
            )
    })
}

pub(super) fn finished(wb: &Workbench, id: GuidedStepId) {
    let notebooks = wb
        .guide
        .ai_work
        .with_untracked(|work| work.notebooks.keys().cloned().collect::<Vec<_>>());
    for file in notebooks {
        notebook_opened(wb, &file);
    }
    let result = wb.guided_analysis().and_then(|analysis| {
        step(&analysis, id).map(|step| {
            json!({
                "step": id, "summary": step.sentence, "checks": analysis.checks_of(step),
            })
        })
    });
    match requests(wb, |requests| requests.finished(id, result)) {
        Some(Next::Start(step)) => start(wb, step),
        Some(Next::Answer(active)) => complete(wb, *active, None),
        None => {}
    }
}

pub(super) fn failed(wb: &Workbench, id: GuidedStepId, error: &str) {
    if let Some(active) = requests(wb, |requests| requests.failed(id)) {
        complete(wb, active, Some(error));
    }
}

fn complete(wb: &Workbench, active: Active, error: Option<&str>) {
    let result = json!({
        "status": if error.is_some() { "stopped" } else { "completed" },
        "asked_for": active.run.card.request.step, "approved_by": ANALYST,
        "steps": active.results, "problem": error,
    });
    tell(wb, &active.run, result);
}

const ANALYST: &str = "the analyst";

fn declined(run: &Run) -> Value {
    json!({
        "status": "declined", "asked_for": run.card.request.step, "declined_by": ANALYST,
    })
}

fn told((id, conversation, result): Told) -> Call {
    Call::GuideRunAnswer {
        id,
        conversation,
        result,
    }
}

/// Tells the agent what came of its request, once: the background program
/// gives it to an agent that still waits, or keeps it for the next message
/// to the conversation that asked.
fn tell(wb: &Workbench, run: &Run, result: Value) {
    let answer = (run.id, run.card.author.conversation.clone(), result);
    let state = wb.guide.ai_work;
    let daemon = wb.daemon();
    wb.task(async move {
        let lost = match daemon {
            Some(daemon) => {
                let sent = daemon.call::<bool>(told(answer.clone())).await;
                sent.is_err_and(|err| unreached(&err))
            }
            None => true,
        };
        if lost {
            state.update(|work| work.untold.push(answer));
        }
    });
}

/// The background program didn't answer, rather than refuse: a
/// conversation deleted since has nobody to tell.
fn unreached(err: &anyhow::Error) -> bool {
    !matches!(
        err.downcast_ref::<ClientError>(),
        Some(ClientError::Remote(_))
    )
}

/// Before a message goes: what the background program couldn't be told, so
/// that it goes with the message.
pub(crate) async fn tell_again(wb: &Workbench) {
    let state = wb.guide.ai_work;
    if state.with_untracked(|work| work.untold.is_empty()) {
        return;
    }
    let Some(daemon) = wb.daemon() else { return };
    let mut untold = Vec::new();
    state.update(|work| untold = std::mem::take(&mut work.untold));
    for answer in untold {
        let sent = daemon.call::<bool>(told(answer.clone())).await;
        if sent.is_err_and(|err| unreached(&err)) {
            state.update(|work| work.untold.push(answer));
        }
    }
}

/// What is still to be told when the analysis closes, oldest first: what
/// the background program couldn't be told, then the card or run that is
/// open. A run may still end well (Immunofluorescence's jobs go on), so
/// only its record says how it ended.
fn left(work: &mut Work) -> Vec<Told> {
    let mut answers = std::mem::take(&mut work.untold);
    let open = std::mem::take(&mut work.requests).close();
    answers.extend(open.map(|(run, approved, results)| {
        let mut result = json!({
            "status": "not_answered", "asked_for": run.card.request.step,
            "problem": "The analysis was closed before the analyst answered.",
        });
        if approved {
            result["status"] = json!("closed");
            result["approved_by"] = json!(ANALYST);
            result["steps"] = json!(results);
            result["problem"] = json!(
                "The analysis was closed before the run ended. guide_state says what came of it."
            );
        }
        (run.id, run.card.author.conversation, result)
    }));
    answers
}

/// The analysis closes, or the window opens another: its card goes and its
/// run is no longer followed, so what was asked for is answered now.
pub(crate) fn closing(wb: &Workbench) {
    let mut answers = Vec::new();
    wb.guide.ai_work.update(|work| answers = left(work));
    if answers.is_empty() {
        return;
    }
    if let Some(daemon) = wb.daemon() {
        // They go though the window closes with it.
        daemon.detached(move |client| async move {
            for answer in answers {
                let _ = client.call::<bool>(told(answer)).await;
            }
        });
    }
}

pub(crate) fn notebook_opened(wb: &Workbench, file: &str) {
    if !file.starts_with("notebooks/") || !(file.ends_with(".qmd") || file.ends_with(".ipynb")) {
        return;
    }
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let file = file.to_owned();
    // After the record's save, which a step that just ended has only asked for.
    let read = daemon.call_in_order::<Option<GuideNotebookState>>(Call::GuideNotebookRead {
        project: project.clone(),
        file: file.clone(),
    });
    let wb = wb.clone();
    wb.clone().task(async move {
        let state = read.await.ok().flatten();
        if wb.project_path().as_deref() == Some(&project) {
            wb.guide.ai_work.update(|work| {
                if let Some(state) = state {
                    work.notebooks.insert(file, state);
                } else {
                    work.notebooks.remove(&file);
                }
            });
        }
    });
}

pub(crate) fn notebook_note(wb: &Workbench, file: &str) -> Option<View> {
    let state = wb
        .guide
        .ai_work
        .with(|work| work.notebooks.get(file).cloned())?;
    let p = gp();
    let words = if state.stale.is_empty() {
        "From the Guide".into()
    } else {
        let steps = state
            .stale
            .iter()
            .map(|id| name_in(wb, *id))
            .collect::<Vec<_>>()
            .join(", ");
        format!("From the Guide · {steps} changed. Run All to bring this notebook up to date.")
    };
    Some(
        view()
            .flex_none()
            .px(px(look::PANE_PAD_X))
            .py(px(look::GAP_4))
            .child(line(
                words,
                if state.stale.is_empty() {
                    p.muted
                } else {
                    p.err
                },
            ))
            .test_id("guide-notebook-source"),
    )
}

pub(crate) fn notebook_stale(wb: &Workbench, file: &str) -> bool {
    file.starts_with("notebooks/")
        && wb.guide.ai_work.with(|work| {
            work.notebooks
                .get(file)
                .is_some_and(|state| !state.stale.is_empty())
        })
}

pub(crate) fn notebook_is_open(wb: &Workbench) -> bool {
    wb.open_file.with(|file| {
        file.as_ref().is_some_and(|file| {
            wb.guide
                .ai_work
                .with(|work| work.notebooks.contains_key(file))
        })
    })
}

pub(crate) fn notebook_run_all(wb: &Workbench) {
    let Some(file) = wb.open_file.get_untracked() else {
        return;
    };
    let notebook = wb
        .guide
        .ai_work
        .with_untracked(|work| work.notebooks.get(&file).cloned());
    let Some(notebook) = notebook else { return };
    let Some(document) = wb.notebook.get_untracked() else {
        return;
    };
    let (first, ids): (Option<String>, Vec<String>) = if document.quarto_source() {
        wb.page.chunks.with_untracked(|chunks| {
            let first = chunks
                .first()
                .filter(|chunk| chunk.label.as_deref() == Some("from-the-guide"));
            (
                first.map(|chunk| chunk.code.clone()),
                chunks.iter().map(|chunk| chunk.id.clone()).collect(),
            )
        })
    } else {
        let cells = || {
            document
                .cells
                .iter()
                .filter(|cell| cell.kind == crate::notebook::CellKind::Code)
        };
        let first = cells().next().filter(|cell| cell.id == "from-the-guide");
        (
            first.and_then(|cell| wb.cell_source(&cell.id)),
            cells().map(|cell| cell.id.clone()).collect(),
        )
    };
    if first.is_some_and(|code| {
        notebook.notebook.inputs.iter().all(|input| {
            let named = input.name.as_ref().unwrap_or(&input.file);
            serde_json::to_string(named).is_ok_and(|name| code.contains(&name))
        })
    }) {
        wb.guide
            .ai_work
            .update(|work| work.notebook_run = Some((file, ids, now_ms())));
    }
}

pub(crate) fn notebook_finished(wb: &Workbench, more: bool) {
    if more {
        return;
    }
    let run = wb
        .guide
        .ai_work
        .with_untracked(|work| work.notebook_run.clone());
    let Some((file, ids, started)) = run else {
        return;
    };
    if wb.open_file.get_untracked().as_ref() != Some(&file) {
        return;
    }
    wb.guide.ai_work.update(|work| work.notebook_run = None);
    let completed = wb.cell_runs.with_untracked(|runs| {
        ids.iter().all(|id| {
            runs.get(id).is_some_and(|run| {
                run.finished_ms.is_some_and(|at| at >= started)
                    && run.status.as_deref() == Some("ok")
            })
        })
    });
    if !completed {
        return;
    }
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let refresh = daemon.call::<()>(Call::GuideNotebookRefresh {
        project,
        file: file.clone(),
    });
    let wb = wb.clone();
    wb.clone().task(async move {
        if refresh.await.is_ok() {
            notebook_opened(&wb, &file);
        }
    });
}

pub(crate) fn load_figures(wb: &Workbench) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let read = daemon.call::<Vec<GuideReportFigure>>(Call::GuideReportFigures {
        project: project.clone(),
    });
    let wb = wb.clone();
    wb.clone().task(async move {
        if let Ok(figures) = read.await
            && wb.project_path().as_deref() == Some(&project)
        {
            wb.guide.ai_work.update(|work| work.figures = figures);
        }
    });
}

pub(crate) fn figure_action(
    wb: &Workbench,
    shown: &crate::notebook::Shown,
    code: impl FnOnce() -> String,
) -> Option<View> {
    let crate::notebook::Shown::Plot { mime, value, .. } = shown else {
        return None;
    };
    if mime != "image/png" {
        return None;
    }
    let file = wb.open_file.get()?;
    let owned = wb
        .guide
        .ai_work
        .with(|work| work.notebooks.contains_key(&file));
    if !owned {
        return None;
    }
    let showing = signal(false);
    let caption = signal(String::new());
    let caption_missing = move || caption.with(|words| words.trim().is_empty());
    let code = code();
    let wb = wb.clone();
    let value = value.clone();
    Some(view().child(dynamic(move || {
        if !showing.get() {
            return widgets::button("Add to Report…", None, Kind::Plain, Size::Row)
                .test_id("guide-report-add")
                .on_press(move || showing.set(true));
        }
        let wb = wb.clone();
        let file = file.clone();
        let value = value.clone();
        let code = code.clone();
        // Keep the caption controls in the figure's row. Quarto draws this
        // result in a block whose measured height may already be in use.
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(
                view().flex_1().min_w(px(0.0)).child(
                    widgets::on_escape(widgets::field(caption, "Figure caption"), move || {
                        showing.set(false);
                    })
                    .h(move || px(look::control_row()))
                    .test_id("guide-report-caption"),
                ),
            )
            .child(
                widgets::button("Cancel", None, Kind::Plain, Size::Row)
                    .on_press(move || showing.set(false)),
            )
            .child(
                widgets::button("Add Figure", None, Kind::Primary, Size::Row)
                    .test_id("guide-report-add-confirm")
                    .disabled(caption_missing)
                    .style_when(caption_missing, |style| style.opacity(0.5))
                    .on_press(move || {
                        let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
                            return;
                        };
                        let near = wb.join(&file);
                        let item = crate::plot_window::Item::picture(
                            "",
                            "Notebook figure",
                            "image/png",
                            value.clone(),
                            near.as_deref(),
                        );
                        let file = file.clone();
                        let code = code.clone();
                        let words = caption.get_untracked();
                        let wb = wb.clone();
                        showing.set(false);
                        wb.clone().task(async move {
                            let result = async {
                                let png = crate::plot_window::original(&daemon, &item).await?;
                                daemon
                                    .call::<()>(Call::GuideReportAdd {
                                        project,
                                        notebook: file,
                                        caption: words,
                                        code,
                                        png,
                                    })
                                    .await?;
                                Ok::<_, anyhow::Error>(())
                            }
                            .await;
                            match result {
                                Ok(()) => {
                                    // The words where the figure is: the
                                    // report already written lacks it.
                                    let written = wb.guided_analysis().is_some_and(|analysis| {
                                        super::step(&analysis, GuidedStepId::Report)
                                            .is_some_and(|step| step.status != GuidedStatus::NotRun)
                                    });
                                    wb.notice.notice(if written {
                                        "Figure added. Write the report again to include it."
                                    } else {
                                        "Figure added to the report"
                                    });
                                    wb.guided_report_outdated();
                                    load_figures(&wb);
                                }
                                Err(err) => wb
                                    .notice
                                    .problem(format!("Could not add the figure: {err:#}")),
                            }
                        });
                    }),
            )
    })))
}

pub(crate) fn figures(wb: &Workbench) -> Option<View> {
    let list = wb.guide.ai_work.with(|state| state.figures.clone());
    if list.is_empty() {
        return None;
    }
    let pending = wb.guide.ai_work.with(|state| state.removing.clone());
    let mut body = view()
        .gap(px(look::GAP_6))
        .test_id("guide-report-figures")
        .child(t("Also in the report").font_weight(FontWeight::SEMIBOLD));
    for figure in list {
        let mut row = view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_6))
            .min_h(move || px(look::row()));
        let p = gp();
        let file = figure.file.clone();
        let state = wb.guide.ai_work;
        if pending.as_deref() == Some(&file) {
            let remove = wb.clone();
            row = row
                .child(t(format!("Remove {}?", figure.caption)).flex_1())
                .child(
                    widgets::button("Cancel", None, Kind::Plain, Size::Row)
                        .on_press(move || state.update(|work| work.removing = None)),
                )
                .child(
                    widgets::button("Remove", None, Kind::Danger, Size::Row).on_press(move || {
                        let (Some(daemon), Some(project)) =
                            (remove.daemon(), remove.project_path())
                        else {
                            return;
                        };
                        let remove = remove.clone();
                        let call = daemon.call::<()>(Call::GuideReportRemove {
                            project,
                            file: file.clone(),
                        });
                        state.update(|work| work.removing = None);
                        remove.clone().task(async move {
                            match call.await {
                                Ok(()) => {
                                    remove.guided_report_outdated();
                                    load_figures(&remove);
                                }
                                Err(err) => remove
                                    .notice
                                    .problem(format!("Could not remove the figure: {err:#}")),
                            }
                        });
                    }),
                );
        } else {
            row = row.child(t(figure.caption).flex_1());
            if !figure.stale.is_empty() {
                row = row.child(line("Out of date", p.muted));
            }
            row = row.child(
                widgets::button("Remove", None, Kind::Plain, Size::Row)
                    .on_press(move || state.update(|work| work.removing = Some(file.clone()))),
            );
        }
        body = body.child(row);
    }
    Some(body)
}

pub(crate) fn card(
    wb: &Workbench,
    step: Option<GuidedStepId>,
    conversation: Option<&str>,
) -> Option<View> {
    let run = wb
        .guide
        .ai_work
        .with(|work| work.requests.pending().cloned())?;
    if wb.project_path().as_deref() != Some(&run.project)
        || step.is_some_and(|id| id != run.card.request.step)
        || conversation.is_some_and(|id| id != run.card.author.conversation)
    {
        return None;
    }
    let req = &run.card.request;
    let p = gp();
    let name = name_in(wb, req.step);
    let agent = &run.card.author.agent;
    // In the conversation it is KokonutUI's card, Run in ink (Juanjose,
    // 2026-12-18, Q1469, Q1470); the Guide's keeps its look and accent.
    let in_chat = conversation.is_some();
    let mut body = view()
        .w_full()
        .gap(px(look::GAP_8))
        .child(t(format!("{agent} wants to run {name}")).font_weight(FontWeight::SEMIBOLD));
    for row in &run.rows {
        let from = row.from.as_deref().unwrap_or("Not set");
        body = body.child(line(format!("{}  {from} → {}", row.label, row.to), p.muted));
    }
    if !req.then.is_empty() {
        let then = req
            .then
            .iter()
            .map(|step| name_in(wb, *step))
            .collect::<Vec<_>>()
            .join(", ");
        body = body.child(line(format!("Then runs {then}."), p.muted));
    }
    if let Some(analysis) = wb.guided_analysis() {
        // Run allows this download as the step's own button does
        // ("Download and Find Motifs").
        if req.step == GuidedStepId::Motifs || req.then.contains(&GuidedStepId::Motifs) {
            body = body
                .children(atac_steps::motifs_download(&analysis).map(|words| line(words, p.muted)));
        }
        let later: Vec<_> = analysis
            .steps
            .iter()
            // Image quality changes nothing the later steps read.
            .filter(|_| req.step != GuidedStepId::ImageQuality || !req.then.is_empty())
            .skip_while(|s| s.id != req.step)
            .skip(1)
            .filter(|s| super::finished(s.status) && !req.then.contains(&s.id))
            .map(|s| s.id.label_in(analysis.kind))
            .collect();
        if !later.is_empty() {
            body = body.child(line(
                format!("{} will then be out of date.", later.join(", ")),
                p.muted,
            ));
        }
        let device = if wb.host == sandhill_link::LOCAL {
            "On This Mac"
        } else {
            "On this project’s device"
        };
        let place = super::step(&analysis, req.step)
            .and_then(|step| step.last_run_ms)
            .map_or_else(
                || device.to_owned(),
                |ms| format!("{device} · last time {}", crate::units::duration(ms as i64)),
            );
        body = body.child(line(place, p.muted));
    }
    let stale = stale(wb, &run);
    let problem = cells_problem(wb, req.step).filter(|_| !stale);
    if stale {
        body = body.child(line(
            format!("The Guide changed since {agent} asked. Ask again with the current choices."),
            p.muted,
        ));
    } else if let Some(problem) = &problem {
        // A form opened since it asked: Run waits for it, as the step's own.
        body = body.child(line(problem.clone(), p.muted));
    } else {
        let queued = run.queued_ms;
        let ended = format!("{agent}’s wait ended. You can still run the step.");
        body = body.child(
            text(move || {
                let elapsed = look::motion::second().saturating_sub(queued);
                if elapsed < 1000 {
                    "Waiting for you".into()
                } else if elapsed < 12 * 60 * 1000 {
                    format!(
                        "Waiting for you · {}",
                        crate::units::duration(look::motion::seconds_counted(elapsed))
                    )
                } else {
                    ended.clone()
                }
            })
            .text_color(p.muted)
            .text_size(move || px(look::small())),
        );
    }
    let ready = ready(wb, req.step);
    let no = wb.clone();
    let yes = wb.clone();
    let id = run.id;
    let (plain, main, size) = if in_chat {
        (Kind::Ghost, Kind::Ink, Size::Pill)
    } else {
        (Kind::Plain, Kind::Primary, Size::Card)
    };
    let mut actions =
        view()
            .flex_row()
            .flex_wrap()
            .gap(px(if in_chat { look::GAP_4 } else { look::GAP_8 }));
    if in_chat {
        let show = wb.clone();
        let step = req.step;
        actions = actions.child(
            widgets::button("Show in Guide", None, plain, size).on_press(move || {
                show.select_guide();
                show.guided_open(step);
            }),
        );
    }
    let decision = view()
        .flex_row()
        .gap(px(if in_chat { look::GAP_4 } else { look::GAP_8 }))
        .child(
            widgets::button("Don’t Run", None, plain, size)
                .test_id("guide-run-no")
                .on_press(move || decide(&no, id, false)),
        )
        .child(widgets::enabled(
            widgets::button("Run", None, main, size)
                .test_id("guide-run-yes")
                .on_press(move || decide(&yes, id, true)),
            ready && !stale && problem.is_none(),
        ));
    // In the conversation Don't Run and Run stay together at the right,
    // going under Show in Guide together in a narrow pane.
    let decision = if in_chat {
        decision.flex_grow(1.0).justify_end()
    } else {
        decision
    };
    let body = body.child(actions.child(decision));
    Some(if in_chat {
        crate::agents::surfaces::tray_card(body).test_id("guide-run-card")
    } else {
        look::float_surface()
            .w_full()
            .p(px(look::GAP_12))
            .test_id("guide-run-card")
            .child(body)
    })
}

pub(crate) fn history(step: &sandhill_proto::GuidedStep, wb: &Workbench) -> Option<View> {
    step.history.last()?;
    let key = format!("history:{:?}", step.id);
    let expanded = wb.guide.opened.with(|opened| opened.contains(&key));
    let mut list = view().gap(px(look::GAP_4)).test_id("guide-history");
    for entry in step
        .history
        .iter()
        .rev()
        .take(if expanded { step.history.len() } else { 1 })
    {
        list = list.child(history_line(entry));
    }
    if step.history.len() > 1 {
        let opened = wb.guide.opened;
        list = list.child(
            widgets::button(
                if expanded { "Show Latest" } else { "Show All" },
                None,
                Kind::Plain,
                Size::Row,
            )
            .on_press(move || {
                opened.update(|set| {
                    if !set.remove(&key) {
                        set.insert(key.clone());
                    }
                })
            }),
        );
    }
    Some(list)
}

fn history_line(entry: &GuideHistory) -> View {
    use chrono::TimeZone as _;
    let p = gp();
    let time = chrono::Local
        .timestamp_millis_opt(entry.at_ms)
        .single()
        .map(|at| at.format("%b %-d %H:%M").to_string())
        .unwrap_or_default();
    let stopped = entry.stopped_ms.map(|ms| {
        let after = crate::units::duration(ms as i64);
        entry.author.as_ref().map_or_else(
            || format!("Stopped by you after {after}"),
            |author| format!("Run for {}, stopped by you after {after}", author.agent),
        )
    });
    let description = match (&entry.author, entry.elapsed_ms) {
        _ if stopped.is_some() => stopped.unwrap_or_default(),
        // An experiment's analysis made from a run of several.
        _ if entry.made_from.is_some() => {
            format!(
                "Made from {}",
                entry.made_from.as_deref().unwrap_or_default()
            )
        }
        (Some(author), Some(ms)) => format!(
            "Run for {}, approved by you · {}",
            author.agent,
            crate::units::duration(ms as i64)
        ),
        (Some(author), None) => format!("Choices changed on {}’s suggestion", author.agent),
        (None, Some(ms)) => format!("Run by you · {}", crate::units::duration(ms as i64)),
        (None, None) => "Choices changed".into(),
    };
    let mut row = view()
        .gap(px(look::GAP_2))
        .child(line(format!("{time} · {description}"), p.muted));
    for change in &entry.changes {
        row = row.child(line(
            format!(
                "{}  {} → {}",
                change.label,
                change.from.as_deref().unwrap_or("Not set"),
                change.to
            ),
            p.muted,
        ));
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Closing tells everything not told yet, once and in order: what the
    /// background program couldn't be told first, then the open card or run,
    /// each to its own conversation.
    #[test]
    fn closing_tells_what_is_left_once() {
        use super::super::ai_requests::request;

        let step = GuidedStepId::Quality;
        let earlier: Told = (7, "another".into(), json!({"status": "completed"}));
        for approved in [false, true] {
            let mut work = Work::default();
            work.untold.push(earlier.clone());
            assert!(work.requests.ask(request(8, step, Vec::new())));
            if approved {
                assert_eq!(work.requests.accept(8), Some(step));
            }
            let answers = left(&mut work);
            assert_eq!(answers[0], earlier);
            let (id, conversation, result) = &answers[1];
            assert_eq!((*id, conversation.as_str()), (8, "one"));
            let status = if approved { "closed" } else { "not_answered" };
            assert_eq!(result["status"], status);
            assert_eq!(result.get("approved_by").is_some(), approved);
            assert_eq!(answers.len(), 2);
            assert!(left(&mut work).is_empty());
        }
    }

    /// History's row for how the regions were normalised: only when both
    /// runs say it, and it changed.
    #[test]
    fn history_says_a_changed_normalising_in_the_steps_words() {
        let ran = |normalise: Option<&str>| -> QuickDeSettings {
            serde_json::from_value(json!({
                "method": "deseq2",
                "design": {"formula": "~ group", "factors": []},
                "gene": "region",
                "samples": [],
                "outputs": [],
                "normalized": "regions_normalized",
                "directory": "results",
                "normalise": normalise,
            }))
            .unwrap()
        };
        let rows = |before, after| changed_choices(ran(before), ran(after));
        assert_eq!(rows(Some("library"), Some("library")), []);
        // Bulk RNA-seq's runs say nothing of it.
        assert_eq!(rows(None, None), []);
        assert_eq!(
            rows(Some("library"), Some("regions")),
            [GuideChangeRow {
                label: "Normalise by".into(),
                from: Some("Usable fragments".into()),
                to: "Reads in regions".into(),
            }]
        );
        // The card's own rows stay as it said them, with this one after.
        let said = GuideChangeRow {
            label: "Method".into(),
            from: Some("DESeq2".into()),
            to: "limma-voom".into(),
        };
        let spike = rows(Some("library"), Some("spike"));
        assert_eq!(spike[0].to, "E. coli spike-in");
        assert_eq!(
            with_chosen(vec![said.clone()], spike.clone()),
            [said.clone(), spike[0].clone()]
        );
        assert_eq!(with_chosen(Vec::new(), spike.clone()), spike);
        assert_eq!(with_chosen(vec![said.clone()], Vec::new()), [said]);
    }
}
