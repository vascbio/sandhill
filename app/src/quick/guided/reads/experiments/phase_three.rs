//! The plan picker and sample similarity in the run's Experiments step.

use super::*;
use sandhill_proto::{
    DesignContinued, ExperimentPlanChoice, ExperimentPlanCopy, ExperimentPlanDestination,
    ExperimentPlanReview, GuidedAnalysis, GuidedStepId, ReadsSimilarity,
};

#[derive(Clone, Debug, PartialEq)]
struct Candidate {
    host: String,
    plan: ExperimentPlanChoice,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanPanel {
    experiment: String,
    run: String,
    host: String,
    samples: Vec<String>,
    choices: Vec<Candidate>,
    selected: Option<usize>,
    review: Option<Result<ExperimentPlanReview, String>>,
    loading: bool,
    sending: bool,
    continued_path: Option<String>,
    error: Option<String>,
}

pub(super) fn plan_panel(panel: &PlanPanel, a: &ExperimentsActions) -> View {
    let mut out = column().test_id("experiment-plan-panel");
    if panel.loading {
        return out.child(muted("Looking for plans on connected devices…"));
    }
    let close = small_button("Cancel", Kind::Plain, !panel.sending, act(&a.close_plan))
        .test_id("experiment-plan-close");
    let Some(ix) = panel.selected else {
        out = out.child(title(&format!("Choose a plan for {}", panel.experiment)));
        if panel.choices.is_empty() {
            out = out.child(muted(
                "No Bulk RNA-seq plans were found on connected devices.",
            ));
        }
        if let Some(error) = &panel.error {
            out = out.child(mark_line(GuidedOutcome::Warning, error.clone(), true));
        }
        for (i, candidate) in panel.choices.iter().enumerate() {
            let choose = a.choose_plan.clone();
            let description = candidate
                .plan
                .unavailable
                .as_deref()
                .unwrap_or(&candidate.plan.project);
            out = out.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_8))
                    .child(
                        small_button(
                            &candidate.plan.name,
                            Kind::Plain,
                            candidate.plan.unavailable.is_none(),
                            move || choose(i),
                        )
                        .test_id(&format!("experiment-plan-choice-{i}")),
                    )
                    .child(muted(format!(
                        "{} · {description}",
                        crate::welcome::host_label(&candidate.host)
                    ))),
            );
        }
        return out.child(close);
    };
    let candidate = &panel.choices[ix];
    let cross = candidate.host != panel.host;
    out = out
        .child(title(if cross {
            "Continue on…"
        } else {
            "Review the sample IDs"
        }))
        .child(prose(format!(
            "{} from {} → {} on {}",
            panel.experiment,
            panel.run,
            candidate.plan.name,
            crate::welcome::host_label(&panel.host),
        )))
        .child(muted(format!(
            "Plan · {} · {}",
            crate::welcome::host_label(&candidate.host),
            candidate.plan.project
        )));
    if cross {
        out = out.child(prose("The plan continues beside the run. Open It in the original plan goes to the analysis with counts."));
    }
    let mut ready = false;
    match &panel.review {
        None => out = out.child(muted("Checking the sample IDs…")),
        Some(Err(error)) => out = out.child(mark_line(GuidedOutcome::Fail, error.clone(), true)),
        Some(Ok(review)) => {
            if let Some(reason) = &review.unavailable {
                out = out.child(mark_line(GuidedOutcome::Warning, reason.clone(), true));
            } else if review.missing.is_empty() && review.unexpected.is_empty() {
                ready = review.sheet_sha256.is_some();
                out = out
                    .child(
                        mark_line(
                            GuidedOutcome::Pass,
                            format!("All {} sample IDs match.", review.planned_samples.len()),
                            false,
                        )
                        .test_id("experiment-plan-match"),
                    )
                    .child(prose(review.planned_samples.join(", ")));
            } else {
                out = out.child(
                    mark_line(
                        GuidedOutcome::Fail,
                        "The sample IDs must match the plan before you can use these counts.",
                        true,
                    )
                    .test_id("experiment-plan-mismatch"),
                );
                if !review.missing.is_empty() {
                    out = out.child(prose(format!(
                        "Missing from the counts · {}",
                        review.missing.join(", ")
                    )));
                }
                if !review.unexpected.is_empty() {
                    out = out.child(prose(format!(
                        "Unexpected in the counts · {}",
                        review.unexpected.join(", ")
                    )));
                }
            }
        }
    }
    if let Some(error) = &panel.error {
        out = out.child(mark_line(GuidedOutcome::Fail, error.clone(), true));
    }
    let label = if panel.sending {
        "Using Counts…"
    } else if panel.continued_path.is_some() {
        "Link Original Plan"
    } else if cross {
        "Continue on This Device"
    } else {
        "Use These Counts"
    };
    out.child(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(close)
            .child(
                small_button(
                    label,
                    Kind::Primary,
                    ready && !panel.sending,
                    act(&a.confirm_plan),
                )
                .test_id("experiment-plan-confirm"),
            ),
    )
}

const GRID_PAGE: usize = 12;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SimilarityPanel {
    open: bool,
    result: Option<Result<Rc<ReadsSimilarity>, String>>,
    row: usize,
    col: usize,
}

pub(super) fn similarity_panel(panel: Option<&SimilarityPanel>, a: &ExperimentsActions) -> View {
    let open = panel.is_some_and(|p| p.open);
    let mut out = column().child(
        view().flex_row().child(
            small_button(
                if open {
                    "⌄  Sample similarity"
                } else {
                    "›  Sample similarity"
                },
                Kind::Plain,
                true,
                act(&a.toggle_similarity),
            )
            .test_id("experiment-similarity-toggle"),
        ),
    );
    let Some(panel) = panel.filter(|p| p.open) else {
        return out;
    };
    let figure = match &panel.result {
        None => return out.child(muted("Comparing the samples…")),
        Some(Err(error)) => {
            return out.child(mark_line(GuidedOutcome::Warning, error.clone(), true));
        }
        Some(Ok(figure)) => figure,
    };
    let n = figure.samples.len();
    let row_end = (panel.row + GRID_PAGE).min(n);
    let col_end = (panel.col + GRID_PAGE).min(n);
    let rows = panel.row..row_end;
    let cols = panel.col..col_end;
    if n > GRID_PAGE {
        let mut paging = view().flex_row().items_center().gap(px(look::GAP_4));
        for (label, row, col, enabled) in [
            (
                "Previous rows",
                panel.row.saturating_sub(GRID_PAGE),
                panel.col,
                panel.row > 0,
            ),
            ("Next rows", row_end, panel.col, row_end < n),
            (
                "Previous columns",
                panel.row,
                panel.col.saturating_sub(GRID_PAGE),
                panel.col > 0,
            ),
            ("Next columns", panel.row, col_end, col_end < n),
        ] {
            let page = a.similarity_page.clone();
            paging = paging.child(small_button(label, Kind::Plain, enabled, move || {
                page(row, col)
            }));
        }
        out = out.child(paging);
    }
    let low = figure
        .correlations
        .iter()
        .flatten()
        .copied()
        .fold(1.0_f32, f32::min);
    let square = if n > 10 { 30. } else { 36. };
    let label = |number: usize| {
        let (name, experiment) = &figure.samples[number];
        view()
            .w(px(square))
            .h(px(square))
            .flex_none()
            .items_center()
            .justify_center()
            .child(cell_text((number + 1).to_string()).text_color(gp().muted))
            .tooltip(look::tip(&format!(
                "{name} · {}",
                experiment.as_deref().unwrap_or("In no experiment")
            )))
    };
    let row = || view().flex_row().gap(px(1.0));
    let mut header = row().child(view().w(px(square)).flex_none());
    for col in cols.clone() {
        let mut tick = label(col);
        if col > cols.start && figure.samples[col - 1].1 != figure.samples[col].1 {
            tick = tick.ml(px(4.0));
        }
        header = header.child(tick);
    }
    let mut grid = view()
        .gap(px(1.0))
        .test_id("experiment-similarity-grid")
        .child(header);
    for i in rows.clone() {
        let mut row = row().child(label(i));
        if i > rows.start && figure.samples[i - 1].1 != figure.samples[i].1 {
            row = row.mt(px(4.0));
        }
        for j in cols.clone() {
            let value = figure.correlations[i][j];
            let strength = ((value - low) / (1.0 - low).max(0.01)).clamp(0.0, 1.0);
            let channel = |from: f32, to: f32| (from + (to - from) * strength).round() as u32;
            let colour =
                (channel(218., 9.) << 16) | (channel(232., 57.) << 8) | channel(245., 103.);
            let text = if strength > 0.55 {
                rgb(0xffffff)
            } else {
                rgb(0x101820)
            };
            let mut cell = view()
                .w(px(square))
                .h(px(square))
                .flex_none()
                .items_center()
                .justify_center()
                .bg(rgb(colour))
                .child(
                    cell_text(format!("{value:.2}"))
                        .text_color(text)
                        .text_size(px(11.0)),
                )
                .tooltip(look::tip(&format!(
                    "{} and {} · {value:.3}",
                    figure.samples[i].0, figure.samples[j].0
                )));
            if j > cols.start && figure.samples[j - 1].1 != figure.samples[j].1 {
                cell = cell.ml(px(4.0));
            }
            row = row.child(cell);
        }
        grid = grid.child(row);
    }
    out = out
        .child(muted(format!(
            "Pearson correlation · {low:.2} to 1.00 · higher means more alike"
        )))
        .child(grid);
    let mut samples = view()
        .gap(px(look::GAP_4))
        .test_id("experiment-similarity-samples");
    let indices: std::collections::BTreeSet<_> = rows.chain(cols).collect();
    let mut list = Vec::new();
    let mut previous = None;
    for i in indices {
        let (name, experiment) = &figure.samples[i];
        let group = experiment.as_deref().unwrap_or("In no experiment");
        if previous.is_some_and(|old| old != group) {
            samples = samples.child(prose(format!(
                "{} · {}",
                previous.unwrap_or_default(),
                list.join("   ")
            )));
            list.clear();
        }
        previous = Some(group);
        list.push(format!("{} {name}", i + 1));
    }
    if let Some(group) = previous {
        samples = samples.child(prose(format!("{group} · {}", list.join("   "))));
    }
    out.child(samples)
}

impl Workbench {
    pub fn experiment_similarity_toggle(&self) {
        let load = self
            .guide
            .reads
            .with_untracked(|r| !r.similarity.open && r.similarity.result.is_none());
        self.guide
            .reads
            .update(|r| r.similarity.open = !r.similarity.open);
        if !load {
            return;
        }
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let wb = self.clone();
        self.task(async move {
            let result = daemon
                .call::<ReadsSimilarity>(Call::ReadsSimilarity {
                    project: project.clone(),
                })
                .await;
            if wb.project_path().as_deref() == Some(&project) {
                wb.guide.reads.update(|r| {
                    if r.similarity.open {
                        r.similarity.result =
                            Some(result.map(Rc::new).map_err(|e| format!("{e:#}")));
                    }
                });
            }
        });
    }

    pub fn experiment_similarity_page(&self, row: usize, col: usize) {
        self.guide.reads.update(|r| {
            r.similarity.row = row;
            r.similarity.col = col;
        });
    }

    pub fn experiment_plan_open(&self, name: String) {
        let Some(project) = self.project_path() else {
            return;
        };
        let Some(analysis) = self.guided_analysis() else {
            return;
        };
        let Some(samples) = self.guide.reads.with_untracked(|r| {
            r.experiments
                .as_ref()?
                .as_ref()
                .ok()?
                .experiments
                .iter()
                .find(|e| e.name == name && !e.samples.is_empty())
                .map(|e| {
                    if e.plan_samples.is_empty() {
                        e.samples.clone()
                    } else {
                        e.plan_samples.clone()
                    }
                })
        }) else {
            return;
        };
        let state = PlanPanel {
            experiment: name.clone(),
            run: analysis.name,
            host: self.host.clone(),
            samples,
            choices: Vec::new(),
            selected: None,
            review: None,
            loading: true,
            sending: false,
            continued_path: None,
            error: None,
        };
        self.guide.reads.update(|r| r.experiment_plan = Some(state));
        let devices = crate::devices::devices();
        let mut daemons = devices.connected_daemons();
        if !daemons.iter().any(|(host, _)| host == &self.host)
            && let Some(daemon) = self.daemon()
        {
            daemons.push((self.host.clone(), daemon));
        }
        let wb = self.clone();
        self.task(async move {
            let mut choices = Vec::new();
            let mut missed = Vec::new();
            for (host, daemon) in daemons {
                match daemon
                    .call::<Vec<ExperimentPlanChoice>>(Call::ExperimentPlans)
                    .await
                {
                    Ok(plans) => choices.extend(plans.into_iter().map(|plan| Candidate {
                        host: host.clone(),
                        plan,
                    })),
                    Err(_) => missed.push(crate::welcome::host_label(&host)),
                }
            }
            choices.sort_by_key(|c| {
                (
                    c.plan.unavailable.is_some(),
                    !c.plan.name.eq_ignore_ascii_case(&name),
                    c.host != wb.host,
                    c.plan.name.to_lowercase(),
                    c.plan.project.clone(),
                )
            });
            if wb.project_path().as_deref() == Some(&project) {
                wb.guide.reads.update(|r| {
                    if let Some(panel) = r
                        .experiment_plan
                        .as_mut()
                        .filter(|p| p.experiment == name && p.loading)
                    {
                        panel.loading = false;
                        panel.choices = choices;
                        if !missed.is_empty() {
                            panel.error =
                                Some(format!("Couldn’t read plans on {}.", missed.join(", ")));
                        }
                    }
                });
            }
        });
    }

    pub fn experiment_plan_choose(&self, ix: usize) {
        let Some(panel) = self
            .guide
            .reads
            .with_untracked(|r| r.experiment_plan.clone())
        else {
            return;
        };
        let Some(candidate) = panel
            .choices
            .get(ix)
            .filter(|c| c.plan.unavailable.is_none())
        else {
            return;
        };
        let Some(project) = self.project_path() else {
            return;
        };
        let from = candidate.host.clone();
        let source = candidate.plan.project.clone();
        let daemon = if from == self.host {
            self.daemon()
        } else {
            crate::devices::devices().daemon(&from)
        };
        self.guide.reads.update(|r| {
            if let Some(panel) = &mut r.experiment_plan {
                panel.selected = Some(ix);
                panel.review = None;
                panel.error = None;
            }
        });
        let wb = self.clone();
        self.task(async move {
            let review = match daemon {
                Some(daemon) => daemon
                    .call::<ExperimentPlanReview>(Call::ExperimentPlanSamples {
                        project: source,
                        samples: panel.samples,
                    })
                    .await
                    .map_err(|e| format!("{e:#}")),
                None => Err(format!(
                    "{} disconnected.",
                    crate::welcome::host_label(&from)
                )),
            };
            if wb.project_path().as_deref() == Some(&project) {
                wb.guide.reads.update(|r| {
                    if let Some(current) = r
                        .experiment_plan
                        .as_mut()
                        .filter(|p| p.experiment == panel.experiment && p.selected == Some(ix))
                    {
                        current.review = Some(review);
                    }
                });
            }
        });
    }

    pub fn experiment_plan_close(&self) {
        self.guide.reads.update(|r| {
            if r.experiment_plan.as_ref().is_some_and(|p| !p.sending) {
                r.experiment_plan = None;
            }
        });
    }

    pub fn experiment_plan_confirm(&self) {
        let (Some(daemon), Some(project), Some(panel)) = (
            self.daemon(),
            self.project_path(),
            self.guide
                .reads
                .with_untracked(|r| r.experiment_plan.clone()),
        ) else {
            return;
        };
        let Some(candidate) = panel.selected.and_then(|i| panel.choices.get(i)).cloned() else {
            return;
        };
        let Some(Ok(review)) = &panel.review else {
            return;
        };
        let Some(sha) = review.sheet_sha256.clone() else {
            return;
        };
        if panel.sending
            || !review.missing.is_empty()
            || !review.unexpected.is_empty()
            || review.unavailable.is_some()
        {
            return;
        }
        self.guide.reads.update(|r| {
            if let Some(panel) = &mut r.experiment_plan {
                panel.sending = true;
                panel.error = None;
            }
            r.experiments_sending = true;
        });
        let wb = self.clone();
        self.task(async move {
            let cross = candidate.host != wb.host;
            let result = async {
                let source = if cross {
                    Some(
                        crate::devices::devices()
                            .daemon(&candidate.host)
                            .ok_or_else(|| anyhow::anyhow!("The plan’s device disconnected."))?,
                    )
                } else {
                    None
                };
                let path = if let Some(path) = panel.continued_path {
                    path
                } else {
                    let destination = if let Some(source) = &source {
                        let plan = source
                            .call::<ExperimentPlanCopy>(Call::ExperimentPlanCopy {
                                project: candidate.plan.project.clone(),
                                host: candidate.host.clone(),
                                sheet_sha256: sha.clone(),
                            })
                            .await?;
                        ExperimentPlanDestination::Continue {
                            plan: Box::new(plan),
                        }
                    } else {
                        ExperimentPlanDestination::Here {
                            project: candidate.plan.project.clone(),
                        }
                    };
                    daemon
                        .call::<String>(Call::IntoExperimentPlan {
                            project: project.clone(),
                            experiment: panel.experiment.clone(),
                            destination,
                            sheet_sha256: sha,
                        })
                        .await?
                };
                if let Some(source) = source {
                    if wb.project_path().as_deref() == Some(&project) {
                        wb.guide.reads.update(|r| {
                            if let Some(panel) = &mut r.experiment_plan {
                                panel.continued_path = Some(path.clone());
                            }
                        });
                    }
                    source
                        .call::<GuidedAnalysis>(Call::GuidedDesignContinued {
                            project: candidate.plan.project.clone(),
                            continued: DesignContinued {
                                host: wb.host.clone(),
                                path: path.clone(),
                            },
                        })
                        .await?;
                    wb.experiment_plan_reload(&candidate.host, &candidate.plan.project, None);
                }
                anyhow::Ok(path)
            }
            .await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.guide.reads.update(|r| {
                r.experiments_sending = false;
                if let Some(panel) = r.experiment_plan.as_mut() {
                    panel.sending = false;
                    panel.error = result.as_ref().err().map(|e| format!("{e:#}"));
                }
            });
            wb.experiments_load();
            match result {
                Ok(path) => {
                    wb.experiment_plan_close();
                    wb.experiment_plan_reload(&wb.host, &path, Some(GuidedStepId::Samples));
                    crate::shell::open_project(&wb.host, &path);
                }
                Err(_) => {}
            }
        });
    }

    fn experiment_plan_reload(&self, host: &str, project: &str, step: Option<GuidedStepId>) {
        for (open, on, path) in crate::devices::devices().projects_open() {
            if on != host || !same_folder(project, &path) {
                continue;
            }
            let Some(daemon) = open.daemon() else {
                continue;
            };
            let wb = open.clone();
            open.task(async move {
                let record = daemon
                    .call::<GuidedAnalysis>(Call::GuidedRead {
                        project: path.clone(),
                    })
                    .await;
                if wb.project_path().as_deref() == Some(&path) {
                    wb.sc_load_record(record);
                    if let Some(step) = step {
                        wb.quick_start();
                        wb.guided_open(step);
                    }
                }
            });
        }
    }
}
