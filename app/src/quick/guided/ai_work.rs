//! The same application-owned run card in the Guide and its conversation.

use std::collections::HashMap;

use nsh_core::prelude::*;
use sandhill_proto::{
    AppRequest, Call, GuideAuthor, GuideChangeRow, GuideHistory, GuideNotebook, GuideNotebookState,
    GuideReportFigure, GuideRunCard, GuidedStepId, QuickDeSettings,
};
use serde_json::{Value, json};

use super::ai_requests::{Active, Next, Requests, Revision, Run};
use super::{ai, atac_steps, step, view::t};
use crate::look;
use crate::quick::view::{gp, line};
use crate::welcome::widgets::{self, Kind, Size};
use crate::workbench::{Workbench, now_ms};

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Work {
    requests: Requests,
    pub(crate) next_message: Vec<(String, String, Value)>,
    notebooks: HashMap<String, GuideNotebookState>,
    figures: Vec<GuideReportFigure>,
    removing: Option<String>,
    notebook_run: Option<(String, Vec<String>, i64)>,
    before_changed: Option<QuickDeSettings>,
}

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

pub(super) fn before_run(wb: &Workbench, step: Option<GuidedStepId>) {
    if step == Some(GuidedStepId::Changed) {
        let previous = wb
            .with_quick_untracked(|quick| quick.analysis.as_ref().and_then(ai::ran_with).cloned())
            .flatten();
        wb.guide
            .ai_work
            .update(|work| work.before_changed = previous);
    }
}

pub(super) fn history_changes(
    wb: &Workbench,
    step: GuidedStepId,
    chosen: Vec<GuideChangeRow>,
) -> Vec<GuideChangeRow> {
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
    {
        return answer(
            wb,
            request.id,
            Err("The Guide already has a run or a Run card waiting.".into()),
        );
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
            answer(wb, id, Ok(json!({"status": "declined"})));
        }
        return;
    }
    if stale(wb, &run) {
        return;
    }
    if wb.with_quick_untracked(|q| {
        q.busy.is_some() || q.guide_draft.is_some() || q.loaded_in.is_none()
    }) != Some(false)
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
    if let Some(problem) = wb
        .guided_analysis()
        .and_then(|analysis| atac_steps::problem(&analysis, step))
    {
        return failed(wb, step, problem);
    }
    match step {
        GuidedStepId::Quality => wb.guided_run_quality(),
        GuidedStepId::NearbyGenes => wb.guided_run_nearby(),
        GuidedStepId::Changed => wb.guided_run_changed(),
        GuidedStepId::Motifs => wb.guided_run_motifs(),
        GuidedStepId::Pathways => wb.guided_run_pathways(),
        _ => (),
    }
    if wb.with_quick_untracked(|q| q.running.as_ref().is_some_and(|(_, id)| *id == Some(step)))
        != Some(true)
    {
        let error = wb
            .with_quick_untracked(|q| q.error.clone())
            .flatten()
            .unwrap_or_else(|| "This step could not start. Check its choices in the Guide.".into());
        failed(wb, step, &error);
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
                "step": id, "summary": step.sentence, "checks": step.checks,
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
        "steps": active.results, "problem": error,
    });
    let Some(daemon) = wb.daemon() else { return };
    let sent = daemon.call::<bool>(Call::GuideRunAnswer {
        id: active.run.id,
        result: result.clone(),
    });
    let state = wb.guide.ai_work;
    wb.task(async move {
        if !matches!(sent.await, Ok(true)) {
            state.update(|work| {
                work.next_message.push((
                    active.run.project,
                    active.run.card.author.conversation,
                    result,
                ));
            });
        }
    });
}

pub(crate) fn notebook_opened(wb: &Workbench, file: &str) {
    if !file.starts_with("notebooks/") || !file.ends_with(".qmd") {
        return;
    }
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let file = file.to_owned();
    let read = daemon.call::<Option<GuideNotebookState>>(Call::GuideNotebookRead {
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
        notebook
            .notebook
            .inputs
            .iter()
            .all(|input| serde_json::to_string(&input.file).is_ok_and(|file| code.contains(&file)))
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
                                    wb.notice.notice("Figure added to the report");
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

pub(super) fn figures(wb: &Workbench) -> Option<View> {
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
                                Ok(()) => load_figures(&remove),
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
    if stale {
        body = body.child(line(
            format!("The Guide changed since {agent} asked. Ask again with the current choices."),
            p.muted,
        ));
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
    let ready = wb
        .with_quick(|q| q.loaded_in.is_some() && q.busy.is_none() && q.guide_draft.is_none())
        == Some(true);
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
            ready && !stale,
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

pub(super) fn history(step: &sandhill_proto::GuidedStep, wb: &Workbench) -> Option<View> {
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
    let description = match (&entry.author, entry.elapsed_ms) {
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
