//! The Guide of a guided analysis (`crate::quick::guided`): the steps, one
//! line each when done, and the open one with what it is for, its choices,
//! Run, what it found, its checks and what to look at.

use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use sandhill_proto::{
    GuidedAnalysis, GuidedCheck, GuidedFigure, GuidedKind, GuidedOutcome, GuidedStatus, GuidedStep,
    GuidedStepId, QuickRequest,
};

use super::*;
use crate::quick::guided::{
    DirectionalCounts, comparisons_text, count, cutoffs_text, finished, open_step, pathways_text,
    step_summary,
};
use crate::quick::pathways::enrich_runs;
use crate::quick::single_cell as sc;
use crate::workbench::BottomTab;

mod results;

/// What a step is for, on its line before it runs.
fn purpose(id: GuidedStepId, single_cell: bool) -> &'static str {
    match id {
        GuidedStepId::Samples if single_cell => "cells, genes and conditions",
        GuidedStepId::Quality if single_cell => "which cells to keep",
        GuidedStepId::Clusters => "which cells are alike",
        GuidedStepId::Markers => "the genes that stand out in each cluster",
        GuidedStepId::Names => "what each cluster may be",
        GuidedStepId::Compare => "what changed in each cell type between conditions",
        GuidedStepId::Samples => "which group each sample is in",
        GuidedStepId::Quality => "how alike the samples are",
        GuidedStepId::Changed => "the genes that differ between groups",
        GuidedStepId::Pathways => "what the changed genes do together",
        GuidedStepId::Report => "figures, tables and methods in one document",
    }
}

/// What the open step explains first.
fn explanation(id: GuidedStepId, single_cell: bool) -> &'static str {
    match id {
        GuidedStepId::Samples if single_cell => {
            "Check the cells and genes in each Cell Ranger sample. A sample sheet can fill in the conditions."
        }
        GuidedStepId::Quality if single_cell => {
            "scop finds cells far from each sample's usual counts and genes, cells with a high share of mitochondrial reads, and doublets: two cells caught in one droplet."
        }
        GuidedStepId::Clusters => {
            "scop groups cells with similar gene expression and draws a map of the groups."
        }
        GuidedStepId::Markers => {
            "Look for genes expressed more in each cluster than in the other cells."
        }
        GuidedStepId::Names => {
            "Use marker genes to name each cluster, or leave its name as Unknown."
        }
        GuidedStepId::Compare => {
            "Each sample's cells of a cell type are added up, so each sample counts once. The test compares samples, not cells, because cells from one person are not independent."
        }
        GuidedStepId::Samples => {
            "Check which condition each sample belongs to. If samples were prepared on different days, record that as a batch."
        }
        GuidedStepId::Quality => {
            "Before comparing groups, check the samples look as expected: libraries of similar size, and replicates of a group more like each other than like the other groups."
        }
        GuidedStepId::Changed => {
            "Compare the groups and get a fold change and an adjusted p-value for each gene."
        }
        GuidedStepId::Pathways if single_cell => {
            "Find the pathways that stand out among changed genes, separately for each cell type and condition comparison."
        }
        GuidedStepId::Pathways => {
            "Pathways and other gene sets that stand out among the changed genes. The usual choices are picked; change them if you like."
        }
        GuidedStepId::Report => {
            "One document with every step's figures, explanations and methods, to share or keep with the results. Its code is folded away: a click shows it."
        }
    }
}

/// What to look at in the step's figures, once it has run.
fn look_at(step: &GuidedStep, single_cell: bool) -> Option<&'static str> {
    match step.id {
        GuidedStepId::Quality if single_cell => Some(
            "where the cutoff lines fall on each violin plot, and whether one sample loses many more cells than the others.",
        ),
        GuidedStepId::Clusters => Some(
            "where the PCA line flattens, and whether the same clusters mix samples on the UMAP map.",
        ),
        GuidedStepId::Markers => Some(
            "larger dots mean more cells express the gene; darker dots show higher average expression.",
        ),
        GuidedStepId::Names => Some(
            "whether nearby groups on the UMAP map have the same name, and which groups are still Unknown.",
        ),
        GuidedStepId::Compare
            if step.facts["shares"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty()) =>
        {
            Some(
                "compare genes higher and lower in each cell type. For cell shares, a positive log2 ratio means a larger share in the first condition. Check the adjusted p-value too.",
            )
        }
        GuidedStepId::Compare => Some(
            "the shares figure shows how much of each sample belongs to each cell type, without a test.",
        ),
        GuidedStepId::Quality => Some(
            "in the PCA, samples of one group should sit near each other and apart from the other groups; in the correlation heatmap, replicates should be the most alike.",
        ),
        GuidedStepId::Changed => Some(
            "The farther a dot is from zero, the more that gene changed. High dots on the volcano plot have smaller adjusted p-values. The MA plot shows which changes occur at low or high expression.",
        ),
        GuidedStepId::Pathways if single_cell => Some(
            "which gene sets stand out in each cell type, and whether they are associated with the first condition or the reference.",
        ),
        GuidedStepId::Pathways
            if enrich_runs(&step.requests).any(|(_, s)| s.choices.method.is_gsea()) =>
        {
            Some(
                "in the GSEA volcano plot, each point is a gene set: to the right its genes sit mostly among those higher, to the left among those lower; the higher up, the surer.",
            )
        }
        GuidedStepId::Pathways => Some(
            "in the dot plots, each dot is a term: further right, a larger share of the changed genes are in it; bigger dots hold more genes, and the colour shows how sure.",
        ),
        _ => None,
    }
}

pub(super) fn check_line(check: &GuidedCheck, p: &Palette) -> Div {
    let (name, colour) = check_mark(check.outcome, p);
    h_flex()
        .items_start()
        .gap(px(look::GAP_4))
        .child(
            div()
                .mt(px(look::GAP_2))
                .child(icon(name).size(px(look::ICON_SMALL)).text_color(colour)),
        )
        .child(div().flex_1().min_w_0().child(check.text.clone()))
}

fn check_mark(outcome: GuidedOutcome, p: &Palette) -> (&'static str, Hsla) {
    match outcome {
        GuidedOutcome::Pass => ("step.done", p.ok),
        GuidedOutcome::Warning => ("warning", p.warn),
        GuidedOutcome::Fail => ("step.failed", p.err),
    }
}

fn guide_checks(step: &GuidedStep, show_passes: bool, p: &Palette) -> Option<Div> {
    let warnings = step
        .checks
        .iter()
        .filter(|c| c.outcome != GuidedOutcome::Pass);
    let n = warnings.clone().count();
    if n == 0 && (!show_passes || step.checks.is_empty()) {
        return None;
    }
    Some(
        v_flex()
            .min_w_0()
            .gap(px(look::GAP_6))
            .when(n > 0, |d| {
                let heading = if n == 1 { "warning" } else { "warnings" };
                d.child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{n} {heading}")),
                )
                .children(warnings.enumerate().map(|(ix, check)| {
                    let (mark, color) = check_mark(check.outcome, p);
                    let text = SharedString::from(check.text.clone());
                    h_flex()
                        .id(("guide-warning", ix))
                        .min_w_0()
                        .gap(px(look::GAP_4))
                        .child(icon(mark).size(px(look::ICON_SMALL)).text_color(color))
                        .child(div().flex_1().min_w_0().truncate().child(text.clone()))
                        .tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(text.clone())
                                .build(window, cx)
                        })
                }))
            })
            .when(show_passes, |d| {
                d.children(
                    step.checks
                        .iter()
                        .filter(|c| c.outcome == GuidedOutcome::Pass)
                        .map(|c| check_line(c, p)),
                )
            }),
    )
}

pub(super) fn result_tiles(counts: DirectionalCounts, total: &'static str, p: &Palette) -> Div {
    // PubOmixR's volcano colors (the same red and blue in quick.R).
    let higher = Hsla::from(rgb(if p.dark { 0xfb9a99 } else { 0xe41a1c }));
    let lower = Hsla::from(rgb(if p.dark { 0xa6cee3 } else { 0x1f78b4 }));
    h_flex().flex_wrap().gap(px(look::GAP_6)).children(
        [
            ("Higher", counts.up, higher),
            ("Lower", counts.down, lower),
            (total, counts.total, p.text),
        ]
        .map(|(label, value, color)| number_tile(label, value, color, p)),
    )
}

pub(super) fn number_tile(label: &'static str, value: u64, color: Hsla, p: &Palette) -> Div {
    v_flex()
        .flex_none()
        .min_w(px(look::GUIDE_TILE))
        .px(px(look::GAP_8))
        .py(px(look::GAP_4))
        .border_1()
        .border_color(p.glass_edge)
        .rounded(px(look::RADIUS))
        .bg(p.chrome)
        .child(
            div()
                .text_size(px(look::title()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(count(value)),
        )
        .child(label)
}

fn guide_plot_grid() -> Div {
    div()
        .grid()
        .grid_cols(2)
        .items_start()
        .w_full()
        .min_w_0()
        .max_w(px(2. * look::GUIDE_FIGURE_MAX_WIDTH + look::GAP_6))
        .gap(px(look::GAP_6))
}

pub(super) fn result_table(label: impl Into<SharedString>, button: Button) -> Div {
    h_flex()
        .flex_wrap()
        .gap(px(look::GAP_8))
        .child(
            h_flex()
                .gap(px(look::GAP_4))
                .child(icon("table").size(px(look::ICON_SMALL)))
                .child(label.into()),
        )
        .child(button)
}

fn look_at_note(text: &'static str, p: &Palette) -> Div {
    v_flex()
        .gap(px(look::GAP_2))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child("What to look at"),
        )
        .child(div().text_color(p.muted).child(text))
}

impl Workbench {
    pub(super) fn guided_header_facts(
        &self,
        q: &quick::Quick,
        analysis: &GuidedAnalysis,
    ) -> String {
        let single_cell = analysis.kind == GuidedKind::SingleCell;
        let organism = if single_cell {
            crate::quick::guided::step(analysis, GuidedStepId::Samples)
                .and_then(|step| step.facts["organism"].as_str())
                .filter(|&name| matches!(name, "human" | "mouse"))
        } else {
            q.card
                .organism
                .as_ref()
                .and_then(Known::usable)
                .map(String::as_str)
        };
        let samples = if single_cell {
            Some(sc::input_names(q).count())
        } else {
            self.guided_sample_names().map(<[String]>::len)
        };
        let mut facts = analysis.kind.label().to_string();
        if let Some(organism) = organism {
            use std::fmt::Write as _;
            let _ = write!(facts, " · {organism}");
        }
        if let Some(n) = samples {
            use std::fmt::Write as _;
            let _ = write!(
                facts,
                " · {n} {}",
                if n == 1 { "sample" } else { "samples" }
            );
        }
        facts
    }

    fn guided_sample_names(&self) -> Option<&[String]> {
        self.guided_counts()?
            .samples
            .as_ref()
            .and_then(Known::usable)
            .map(Vec::as_slice)
    }

    pub(super) fn render_guided(
        &self,
        q: &quick::Quick,
        analysis: &GuidedAnalysis,
        window: &Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let narrow = guide_narrow(self.editor_width(window));
        let open = open_step(analysis, q.step_open);
        let selected = open.and_then(|id| crate::quick::guided::step(analysis, id));
        let single_cell = analysis.kind == GuidedKind::SingleCell;
        let rows = analysis.steps.iter().enumerate().map(|(ix, step)| {
            let samples = (step.id == GuidedStepId::Samples).then(|| {
                if single_cell {
                    let names: Vec<_> = sc::input_names(q).map(String::as_str).collect();
                    quick::samples::summary(q, names.into_iter())
                } else if let Some(names) = self.guided_sample_names() {
                    quick::samples::summary(q, names.iter().map(String::as_str))
                } else {
                    purpose(step.id, single_cell).into()
                }
            });
            let summary = step_summary(step, samples, purpose(step.id, single_cell));
            Self::guided_row(ix, step, open == Some(step.id), narrow, summary, p, cx)
        });
        let nav = if narrow {
            h_flex()
                .id("guide-step-chips")
                .flex_none()
                .min_w_0()
                .overflow_x_scroll()
                .border_b_1()
                .border_color(p.glass_edge)
                .bg(p.chrome)
                .gap(px(look::GAP_4))
                .p(px(look::GAP_6))
                .children(rows)
                .into_any_element()
        } else {
            guide_scroll("guide-step-rail")
                .flex_none()
                .w(px(look::GUIDE_RAIL))
                .border_r_1()
                .border_color(p.glass_edge)
                .bg(p.chrome)
                .child(
                    v_flex()
                        .p(px(look::GAP_8))
                        .gap(px(look::GAP_4))
                        .children(rows),
                )
                .into_any_element()
        };
        let step = if let Some(step) = selected {
            let editing = q.guide_choices == Some(step.id)
                || match step.id {
                    GuidedStepId::Changed => q.show_differential || q.open == Some(Item::Cutoffs),
                    GuidedStepId::Quality => {
                        q.sc.form
                            .as_ref()
                            .is_some_and(|form| form.cutoff_fields.is_some())
                    }
                    GuidedStepId::Compare => {
                        q.sc.compare
                            .as_ref()
                            .is_some_and(|form| form.editor.is_some())
                    }
                    _ => false,
                };
            v_flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .child(
                    guide_scroll((step.id.label(), usize::from(editing)))
                        .when(step.id == GuidedStepId::Samples, |scroll| {
                            scroll.flex().flex_col()
                        })
                        .child(
                            guide_padding(self.guided_body(step, p, window, cx))
                                .when(step.id == GuidedStepId::Samples, |body| body.flex_auto()),
                        ),
                )
                .child(self.guided_footer(q, analysis, step, p, cx))
        } else {
            v_flex()
                .flex_1()
                .children(self.guided_input_problems(q, p, cx).map(guide_padding))
        };
        let frame = if narrow {
            v_flex()
        } else {
            h_flex().items_stretch()
        };
        frame.flex_1().min_h_0().min_w_0().child(nav).child(step)
    }

    fn guided_footer(
        &self,
        q: &quick::Quick,
        analysis: &GuidedAnalysis,
        step: &GuidedStep,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = step.id;
        let single_cell = analysis.kind == GuidedKind::SingleCell;
        let busy = q.busy.is_some() || q.loaded_in.is_none() || q.links.locating.is_some();
        let ready_before =
            !single_cell || id == GuidedStepId::Report || sc::ready_before(analysis, id);
        let compare_problem = (single_cell && id == GuidedStepId::Compare && ready_before)
            .then(|| sc::compare::design(q).and_then(|design| design.description().err()))
            .flatten();
        let pathways_problem = if single_cell && id == GuidedStepId::Pathways && ready_before {
            self.sc_pathways_problem(analysis, cx)
        } else {
            None
        };
        let sample_problem = (id == GuidedStepId::Samples)
            .then(|| self.guided_samples_problem(q, single_cell))
            .flatten();
        let ran = finished(step.status);
        let skip = !ran && (compare_problem.is_some() || pathways_problem.is_some());
        let ready = ready_before
            && (skip
                || if id == GuidedStepId::Samples {
                    sample_problem.is_none()
                } else {
                    finished(step.status)
                });
        let bulk_problem = if single_cell {
            None
        } else {
            match id {
                GuidedStepId::Changed | GuidedStepId::Quality if self.guided_counts().is_none() => {
                    Some("Reading the count table.")
                }
                GuidedStepId::Changed
                    if self.guided_counts().is_some_and(|table| {
                        self.guided_changed_request(table, &mut Vec::new(), cx)
                            .is_none()
                    }) =>
                {
                    Some("Choose at least one comparison and a method under Change...")
                }
                GuidedStepId::Pathways => self.bulk_pathways_problem(cx),
                _ => None,
            }
        };
        let problem = q
            .error
            .clone()
            .or_else(|| q.links.status_error.clone())
            .or_else(|| q.links.status.missing.first().map(|input| input.message()))
            .or_else(|| q.busy.clone())
            .or_else(|| (!ready_before).then(|| "Finish the earlier steps first.".into()))
            .or(sample_problem)
            .or_else(|| compare_problem.map(str::to_string))
            .or_else(|| pathways_problem.or(bulk_problem).map(str::to_string))
            .or_else(|| {
                if !ready && step.status != GuidedStatus::OutOfDate {
                    step.checks
                        .iter()
                        .find(|check| check.outcome == GuidedOutcome::Fail)
                        .map(|check| check.text.clone())
                } else {
                    None
                }
            })
            .or_else(|| (busy && q.loaded_in.is_none()).then(|| "Waiting for R.".into()));
        let (message, mark, color) = if let Some(problem) = &problem {
            (problem.as_str(), "warning", p.warn)
        } else if id == GuidedStepId::Report {
            if ready {
                ("Report written", "step.done", p.ok)
            } else {
                ("Write the report to finish.", "circle", p.muted)
            }
        } else if ready {
            ("Ready to continue", "step.done", p.ok)
        } else if step.status == GuidedStatus::OutOfDate {
            ("Run this step again to continue.", "refresh", p.muted)
        } else {
            ("Run this step to continue.", "circle", p.muted)
        };
        let change = if ready_before {
            self.guided_change_button(q, step, single_cell, busy, cx)
        } else {
            None
        };
        let run = self.guided_run_button(
            step,
            busy || !ready_before
                || compare_problem.is_some()
                || pathways_problem.is_some()
                || bulk_problem.is_some(),
            cx,
        );
        h_flex()
            .flex_none()
            .min_h(px(look::row()))
            .gap(px(look::GAP_8))
            .px(px(look::PANE_PAD_X))
            .py(px(look::PANE_PAD_Y))
            .bg(p.chrome)
            .border_t_1()
            .border_color(p.glass_edge)
            .child(if mark == "circle" {
                div()
                    .size(px(look::ICON_SMALL))
                    .rounded_full()
                    .border_1()
                    .border_color(p.faint)
                    .into_any_element()
            } else {
                icon(mark)
                    .size(px(look::ICON_SMALL))
                    .text_color(color)
                    .into_any_element()
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(message.to_string()),
            )
            .children(change)
            .when(id == GuidedStepId::Report, |bar| {
                bar.child(
                    Button::new("guided-report-render")
                        .small()
                        .label("Make the HTML")
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| this.guided_report(true, cx))),
                )
            })
            .children(run)
            .when(
                id != GuidedStepId::Report && (id == GuidedStepId::Samples || ran || skip),
                |bar| {
                    bar.child(
                        Button::new("guided-continue")
                            .small()
                            .primary()
                            .label(if skip { "Skip to Report" } else { "Continue" })
                            .disabled(
                                busy || !ready
                                    || (id == GuidedStepId::Samples
                                        && q.links.status_error.is_some()),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| match id {
                                GuidedStepId::Samples if single_cell => {
                                    this.sc_continue_samples(cx)
                                }
                                GuidedStepId::Samples => this.guided_continue_samples(cx),
                                GuidedStepId::Compare if skip => {
                                    this.guided_open(GuidedStepId::Report, cx)
                                }
                                _ => this.guided_open_next(id, cx),
                            })),
                    )
                },
            )
    }

    fn guided_run_button(
        &self,
        step: &GuidedStep,
        blocked: bool,
        cx: &mut Context<Self>,
    ) -> Option<Button> {
        use GuidedStepId as Step;
        let q = self.quick.as_ref()?;
        let analysis = q.analysis.as_ref()?;
        let single_cell = analysis.kind == GuidedKind::SingleCell;
        let form = q.sc.form.as_ref();
        type Run = fn(&mut Workbench, &mut Context<Workbench>);
        let (label, run, invalid): (&str, Run, bool) = match step.id {
            Step::Samples => return None,
            Step::Quality if single_cell => (
                "Run the Quality Check",
                Self::sc_run_quality,
                form.is_none_or(|form| form.cutoff_fields.is_some()),
            ),
            Step::Quality => ("Run the Quality Check", Self::guided_run_quality, false),
            Step::Changed => (
                "Find Changed Genes",
                Self::guided_run_changed,
                q.open == Some(Item::Cutoffs),
            ),
            Step::Pathways if single_cell => (
                "Find Enriched Pathways",
                Self::sc_run_pathways,
                q.sc.pathways.is_none(),
            ),
            Step::Pathways => ("Find Enriched Pathways", Self::guided_run_pathways, false),
            Step::Clusters => (
                "Find Clusters",
                Self::sc_run_clusters,
                form.is_none_or(|form| form.cluster_settings(cx).is_none()),
            ),
            Step::Markers => ("Find Marker Genes", Self::sc_run_markers, form.is_none()),
            Step::Names => ("Save Names", Self::sc_run_names, q.sc.names.is_empty()),
            Step::Compare => (
                if sc::compare::design(q).is_some_and(|design| design.shares_only().is_some()) {
                    "Show Cell Shares"
                } else {
                    "Compare Conditions"
                },
                Self::sc_run_compare,
                q.sc.compare
                    .as_ref()
                    .is_none_or(|form| form.editor.is_some()),
            ),
            Step::Report => (
                "Write the Report",
                |this, cx| this.guided_report(false, cx),
                false,
            ),
        };
        let ran = finished(step.status);
        let button = Button::new("guided-run")
            .small()
            .disabled(blocked || invalid)
            .label(if ran || step.status == GuidedStatus::OutOfDate {
                if step.id == Step::Report {
                    "Write Again"
                } else {
                    "Run Again"
                }
            } else {
                label
            })
            .on_click(cx.listener(move |this, _, _, cx| run(this, cx)));
        Some(if ran { button } else { button.primary() })
    }

    fn guided_change_button(
        &self,
        q: &quick::Quick,
        step: &GuidedStep,
        single_cell: bool,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = step.id;
        if matches!(id, GuidedStepId::Clusters | GuidedStepId::Names) && !finished(step.status)
            || id == GuidedStepId::Pathways
                && single_cell
                && sc::pathways::source(q.analysis.as_ref()?, &q.card).is_err()
        {
            return None;
        }
        let button = Button::new("guided-change")
            .small()
            .label("Change...")
            .disabled(busy);
        let toggled = || q.guide_choices == Some(id);
        let toggle = cx.listener(move |this, _, _, cx| {
            if let Some(q) = &mut this.quick {
                q.guide_choices = (q.guide_choices != Some(id)).then_some(id);
                cx.notify();
            }
        });
        let button = match id {
            GuidedStepId::Samples => {
                let workbench = cx.entity().downgrade();
                button
                    .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, _, _| {
                        let edit = workbench.clone();
                        let import = workbench.clone();
                        menu.item(PopupMenuItem::new("Add Factor").on_click(
                            move |_, window, cx| {
                                edit.update(cx, |this, cx| {
                                    this.show_sample_edit(
                                        quick::samples::SampleEdit::AddFactor,
                                        window,
                                        cx,
                                    )
                                })
                                .ok();
                            },
                        ))
                        .item(
                            PopupMenuItem::new("Import a Sample Sheet...").on_click(
                                move |_, _, cx| {
                                    import
                                        .update(cx, |this, cx| this.quick_import_sheet(cx))
                                        .ok();
                                },
                            ),
                        )
                    })
                    .into_any_element()
            }
            GuidedStepId::Quality if single_cell => {
                let opened = q.sc.form.as_ref()?.cutoff_fields.is_some();
                button
                    .label(if opened { "Hide Choices" } else { "Change..." })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if opened {
                            this.sc_close_cutoffs(false, cx);
                        } else {
                            this.sc_open_cutoffs(window, cx);
                        }
                    }))
                    .into_any_element()
            }
            GuidedStepId::Quality
            | GuidedStepId::Pathways
            | GuidedStepId::Clusters
            | GuidedStepId::Names => button
                .label(if toggled() {
                    "Hide Choices"
                } else {
                    "Change..."
                })
                .on_click(toggle)
                .into_any_element(),
            GuidedStepId::Changed if self.guided_counts().is_some() => {
                let workbench = cx.entity().downgrade();
                let show_comparison = !q.show_differential;
                let show_cutoffs = q.open != Some(Item::Cutoffs);
                button
                    .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, _, _| {
                        let comparison = workbench.clone();
                        let cutoffs = workbench.clone();
                        menu.item(
                            PopupMenuItem::new(if show_comparison {
                                "Comparison and Method"
                            } else {
                                "Hide Comparison Choices"
                            })
                            .on_click(move |_, _, cx| {
                                comparison
                                    .update(cx, |this, cx| {
                                        if let Some(q) = &mut this.quick {
                                            q.show_differential = show_comparison;
                                            cx.notify();
                                        }
                                    })
                                    .ok();
                            }),
                        )
                        .item(
                            PopupMenuItem::new(if show_cutoffs {
                                "Cutoffs"
                            } else {
                                "Hide Cutoffs"
                            })
                            .on_click(move |_, _, cx| {
                                cutoffs
                                    .update(cx, |this, cx| this.quick_toggle(Item::Cutoffs, cx))
                                    .ok();
                            }),
                        )
                    })
                    .into_any_element()
            }
            GuidedStepId::Compare
                if sc::compare::design(q)
                    .is_some_and(|d| d.description().is_ok() && d.shares_only().is_none())
                    && q.sc
                        .compare
                        .as_ref()
                        .is_some_and(|form| form.editor.is_none()) =>
            {
                button
                    .on_click(
                        cx.listener(|this, _, window, cx| this.sc_open_compare_choices(window, cx)),
                    )
                    .into_any_element()
            }
            _ => return None,
        };
        Some(button)
    }

    fn bulk_pathways_problem(&self, cx: &App) -> Option<&'static str> {
        let results = self.guided_results();
        if results.is_empty() {
            Some("Find changed genes first.")
        } else {
            results
                .iter()
                .find_map(|(table, _)| self.quick_enrich_request(table, &[], cx).err())
        }
    }

    pub(super) fn guide_show_plots(&mut self, cx: &mut Context<Self>) {
        self.show_files = true;
        self.maximized_panel = None;
        if self.panel_collapsed(Panel::LeftBottom) {
            self.toggle_panel(Panel::LeftBottom, false, cx);
        }
        self.bottom_tab = BottomTab::Plots;
        cx.notify();
    }

    fn guide_plot_history_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("guide-open-plots")
            .small()
            .label("Open Plots")
            .on_click(cx.listener(|this, _, _, cx| this.guide_show_plots(cx)))
    }

    fn guide_thumbnail(
        &self,
        step: GuidedStepId,
        figure: &GuidedFigure,
        p: &Palette,
        cx: &Context<Self>,
    ) -> Option<Button> {
        let image = self.guide_figure_image(step, &figure.file)?;
        let file = figure.file.clone();
        let label = SharedString::from(figure.label.clone());
        Some(
            Button::new(format!("guide-figure-{file}"))
                .small()
                .ghost()
                .w_full()
                .h_auto()
                .p(px(look::GAP_4))
                .border_1()
                .border_color(p.line)
                .accessibility_label(format!("Open {label}"))
                .tooltip(label.clone())
                .child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .gap(px(look::GAP_4))
                        .child(
                            div()
                                .relative()
                                .w_full()
                                .aspect_ratio(look::GUIDE_FIGURE_RATIO)
                                .child(
                                    img(image)
                                        .absolute()
                                        .top_0()
                                        .left_0()
                                        .size_full()
                                        .object_fit(ObjectFit::Contain),
                                ),
                        )
                        .child(div().truncate().text_center().child(label)),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_guide_figure(step, file.clone(), window, cx)
                })),
        )
    }

    pub(super) fn sc_step_figures(
        &self,
        step: &GuidedStep,
        had_plots: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if step.figures.is_empty() && !had_plots {
            return None;
        }
        let mut missing = step.figures.is_empty();
        let gallery = guide_plot_grid().children(step.figures.iter().filter_map(|figure| {
            let card = self.guide_thumbnail(step.id, figure, p, cx);
            missing |= card.is_none();
            card
        }));
        Some(
            v_flex()
                .gap(px(look::GAP_6))
                .when(!step.figures.is_empty(), |body| body.child(gallery))
                .children(missing.then(|| h_flex().child(self.guide_plot_history_button(cx)))),
        )
    }

    fn guided_input_problems(
        &self,
        q: &quick::Quick,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if q.links.status_error.is_none() && !q.links.has_missing() {
            return None;
        }
        let busy = q.busy.is_some() || q.sc.sheet_loading || q.links.locating.is_some();
        Some(
            v_flex()
                .gap(px(look::GAP_4))
                .children(
                    q.links
                        .status_error
                        .iter()
                        .map(|error| div().text_color(p.err).child(error.clone())),
                )
                .children(
                    q.links
                        .status
                        .missing
                        .iter()
                        .enumerate()
                        .map(|(ix, input)| {
                            let file = input.file.clone();
                            let error = q
                                .links
                                .locate_error
                                .as_ref()
                                .filter(|(file, _)| *file == input.file);
                            v_flex()
                                .gap(px(look::GAP_4))
                                .child(
                                    h_flex()
                                        .gap(px(look::GAP_8))
                                        .child(
                                            div()
                                                .max_w(px(look::GUIDE_PROSE))
                                                .min_w_0()
                                                .text_color(p.warn)
                                                .child(input.message()),
                                        )
                                        .child(
                                            Button::new(("guided-locate-input", ix))
                                                .small()
                                                .label("Locate…")
                                                .disabled(busy)
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        this.guided_locate(
                                                            file.clone(),
                                                            window,
                                                            cx,
                                                        );
                                                    },
                                                )),
                                        ),
                                )
                                .children(
                                    error.map(|(_, error)| {
                                        div().text_color(p.err).child(error.clone())
                                    }),
                                )
                        }),
                ),
        )
    }

    /// A step's line: its mark, number and name, then what it found or is for.
    fn guided_row(
        ix: usize,
        step: &GuidedStep,
        shown: bool,
        narrow: bool,
        summary: String,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let mark: AnyElement = match step.status {
            GuidedStatus::Done => icon("step.done")
                .size(px(look::ICON))
                .text_color(p.ok)
                .into_any_element(),
            GuidedStatus::Warning => icon("warning")
                .size(px(look::ICON))
                .text_color(p.warn)
                .into_any_element(),
            GuidedStatus::OutOfDate => icon("refresh")
                .size(px(look::ICON))
                .text_color(p.muted)
                .into_any_element(),
            GuidedStatus::NotRun => div()
                .size(px(look::ICON_SMALL))
                .m(px(look::GAP_2 / 2.))
                .rounded_full()
                .border_1()
                .border_color(if shown { p.accent } else { p.faint })
                .when(shown, |d| {
                    d.child(
                        div()
                            .size(px(look::GAP_6))
                            .m(px(look::GAP_2))
                            .rounded_full()
                            .bg(p.accent),
                    )
                })
                .into_any_element(),
        };
        let id = step.id;
        h_flex()
            .id(("guided-step", ix))
            .items_start()
            .when(narrow, |d| {
                d.flex_none()
                    .items_center()
                    .border_1()
                    .border_color(p.glass_edge)
            })
            .gap(px(look::GAP_8))
            .p(px(look::GAP_6))
            .min_h(px(look::row()))
            .rounded(px(look::CONTROL_RADIUS))
            .cursor_pointer()
            .when(shown, |d| d.bg(p.accent_soft))
            .hover(|d| d.bg(p.ink(look::ROW_HOVER)))
            .child(div().flex_none().w(px(look::ICON)).child(mark))
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{} {}", ix + 1, id.label())),
                    )
                    .when(!narrow, |d| {
                        d.flex_1().child(
                            div()
                                .text_ellipsis()
                                .line_clamp(2)
                                .text_color(p.muted)
                                .child(summary),
                        )
                    }),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.guided_open(id, cx)))
    }

    /// The open step: what it is for, its choices, Run, and what it found.
    fn guided_body(
        &self,
        step: &GuidedStep,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(q) = &self.quick else {
            return div();
        };
        let single_cell = crate::quick::single_cell::analysis(q).is_some();
        let busy = q.busy.is_some() || q.loaded_in.is_none() || q.links.locating.is_some();
        let ran = finished(step.status);
        if ran {
            self.sync_guide_figures(step, cx);
        }
        let mut body = v_flex()
            .gap(px(look::GAP_6))
            .child(
                div()
                    .text_size(px(look::title()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(step.id.label()),
            )
            .when(
                !ran || !matches!(
                    step.id,
                    GuidedStepId::Changed | GuidedStepId::Compare | GuidedStepId::Pathways
                ),
                |d| {
                    d.child(
                        div()
                            .max_w(px(look::GUIDE_PROSE))
                            .text_color(p.muted)
                            .child(explanation(step.id, single_cell)),
                    )
                },
            );
        let id = step.id;
        if id == GuidedStepId::Samples && q.links.status.linked {
            body = body.child(div().text_color(p.muted).child(
                "Your files stay where they are: data/ links to them. Moving or deleting them stops this analysis.",
            ));
        }
        body = body.children(self.guided_input_problems(q, p, cx));
        body = body.children(q.error.as_ref().map(|error| {
            div()
                .text_color(p.err)
                .max_w(px(look::GUIDE_PROSE))
                .child(error.clone())
        }));
        let header = (ran && id != GuidedStepId::Samples)
            .then(|| std::mem::replace(&mut body, v_flex().gap(px(look::GAP_8))));
        if !ran && id != GuidedStepId::Samples {
            if step.status != GuidedStatus::OutOfDate {
                body = body.children(guide_checks(step, false, p));
            }
            body = body.child(results::preview(q, step.id, single_cell, p));
        }
        match step.id {
            GuidedStepId::Samples if single_cell => {
                body = body.child(self.render_sc_samples(q, step, busy, p, window, cx));
            }
            id if single_cell && id != GuidedStepId::Report => {
                body = body.child(self.render_sc_step(q, step, busy, p, cx));
            }
            GuidedStepId::Samples => {
                body = body.child(self.render_bulk_samples(q, p, window, cx));
            }
            GuidedStepId::Quality => {
                if ran {
                    let warnings = step
                        .checks
                        .iter()
                        .filter(|c| c.outcome != GuidedOutcome::Pass)
                        .count() as u64;
                    body = body
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap(px(look::GAP_6))
                                .child(number_tile(
                                    "Warnings",
                                    warnings,
                                    if warnings == 0 { p.ok } else { p.warn },
                                    p,
                                ))
                                .children(step.facts["libraries"].as_array().map(|rows| {
                                    number_tile("Libraries", rows.len() as u64, p.text, p)
                                })),
                        )
                        .child(self.guided_quality_plots(step, busy, p, cx));
                }
                if q.guide_choices == Some(id) || !step.left_out.is_empty() {
                    body = body.child(self.guided_leave_out_row(step, busy, p, cx));
                }
            }
            GuidedStepId::Changed => {
                let counts = self.guided_counts();
                let request = counts
                    .and_then(|table| self.guided_changed_request(table, &mut Vec::new(), cx));
                // The cutoffs of the run recorded, else of the next one.
                let differential = if ran {
                    step.requests
                        .iter()
                        .find(|r| matches!(r, QuickRequest::Differential { .. }))
                } else {
                    request.as_ref()
                };
                let omnibus = matches!(
                    differential,
                    Some(QuickRequest::Differential { settings, .. }) if settings.reduced.is_some()
                );
                let editing = q.open == Some(Item::Cutoffs);
                if !ran || editing || q.show_differential {
                    body = body
                        .children(request.as_ref().and_then(comparisons_text))
                        .child(cutoffs_text(q.card.cutoffs, omnibus));
                }
                if editing {
                    body = body.child(self.render_cutoffs_editor(
                        omnibus,
                        busy,
                        |this, cutoffs, cx| this.guided_change_cutoffs(cutoffs, cx),
                        cx,
                    ));
                }
                if let Some(table) = counts.filter(|_| q.show_differential) {
                    body = body.child(self.render_find_changed_genes(table, cx));
                }
                if ran {
                    body = body.child(self.guided_changed_results(step, busy, p, cx));
                }
            }
            GuidedStepId::Pathways => {
                if !ran || q.guide_choices == Some(id) {
                    body = body.children(pathways_text(&self.guided_results()).map(|text| {
                        div()
                            .max_w(px(look::GUIDE_PROSE))
                            .text_color(p.muted)
                            .child(text)
                    }));
                }
                if q.guide_choices == Some(id) {
                    body = body.child(self.render_pathway_choices(cx));
                }
                if ran {
                    body = body.child(self.guided_pathway_results(step, busy, p, cx));
                }
            }
            GuidedStepId::Report => {
                let recorded = |suffix: &str| {
                    step.outputs
                        .iter()
                        .find(|file| file.ends_with(suffix))
                        .map(String::as_str)
                };
                if let Some(file) = q
                    .report
                    .as_ref()
                    .map(|report| report.file.as_str())
                    .or_else(|| recorded(".qmd"))
                {
                    let file = file.to_string();
                    let mut row = h_flex()
                        .flex_wrap()
                        .gap(px(look::GAP_8))
                        .child(format!("Wrote {file}."))
                        .child(
                            Button::new("guided-report-open")
                                .small()
                                .label(format!("Open {file}"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_file(file.clone(), cx)
                                })),
                        );
                    let html = q
                        .report
                        .as_ref()
                        .and_then(|report| report.rendered.as_deref())
                        .or_else(|| recorded(".html"));
                    if let (Some(html), Some(project)) = (html, &self.project) {
                        let path = std::path::Path::new(project).join(html);
                        row = row.child(
                            Button::new("guided-report-show")
                                .small()
                                .label("Show the HTML in Finder")
                                .on_click(move |_, _, cx| cx.reveal_path(&path)),
                        );
                    }
                    body = body.child(row);
                }
            }
            GuidedStepId::Clusters
            | GuidedStepId::Markers
            | GuidedStepId::Names
            | GuidedStepId::Compare => unreachable!(),
        }
        if let Some(header) = header {
            let notes = look_at(step, single_cell);
            body = if notes.is_some() || !step.checks.is_empty() {
                let notes = v_flex()
                    .min_w_0()
                    .gap(px(look::GAP_8))
                    .children(guide_checks(step, true, p))
                    .children(notes.map(|text| look_at_note(text, p).max_w(px(look::GUIDE_PROSE))));
                let editor = self.editor_width(window);
                let rail = if guide_narrow(editor) {
                    0.
                } else {
                    look::GUIDE_RAIL
                };
                if editor - rail - 2. * look::PANE_PAD_X >= look::GUIDE_RESULT_SPLIT {
                    header.child(
                        h_flex()
                            .w_full()
                            .items_start()
                            .gap(px(look::GAP_12))
                            .child(body.flex_1().min_w_0())
                            .child(notes.flex_shrink_0().w(relative(0.4))),
                    )
                } else {
                    header.child(body).child(notes)
                }
            } else {
                header.child(body)
            };
        }
        if (q.not_ready && single_cell)
            || q.error
                .as_deref()
                .is_some_and(|error| error.contains("Missing R packages"))
        {
            body = body.child(
                h_flex().child(
                    Button::new("guided-open-ready")
                        .small()
                        .label("Open R and Python")
                        .on_click(|_, _, cx| {
                            cx.defer(|cx| {
                                crate::shell::app_window::show_welcome(
                                    Some(crate::welcome::start_screen::StartMode::Ready(
                                        sandhill_link::LOCAL.into(),
                                    )),
                                    cx,
                                )
                            });
                        }),
                ),
            );
        }
        body
    }

    /// Leave Out a Sample…, its reason, and the samples left out.
    fn guided_leave_out_row(
        &self,
        step: &GuidedStep,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(q) = &self.quick else {
            return div();
        };
        let mut column = v_flex().gap(px(look::GAP_4));
        for (ix, left) in step.left_out.iter().enumerate() {
            let sample = left.sample.clone();
            column = column.child(
                h_flex()
                    .gap(px(look::GAP_8))
                    .child(
                        div()
                            .max_w(px(look::GUIDE_PROSE))
                            .child(format!("Left out {}: {}", left.sample, left.reason)),
                    )
                    .child(
                        Button::new(("guided-put-back", ix))
                            .small()
                            .ghost()
                            .label("Put Back")
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.guided_put_back(sample.clone(), cx)
                            })),
                    ),
            );
        }
        if let Some(sample) = &q.leaving_out {
            let input = q.inputs.as_ref().map(|i| i.reason.clone());
            let chosen = sample.clone();
            column = column
                .child(format!(
                    "Leave out {sample}? Say why: the report gives the reason."
                ))
                .children(input.map(|input| {
                    div()
                        .w(px(look::GUIDE_FORM_FIELD))
                        .max_w_full()
                        .child(Input::new(&input).small())
                }))
                .child(
                    h_flex()
                        .gap(px(look::GAP_8))
                        .child(
                            Button::new("guided-leave-cancel")
                                .small()
                                .label("Cancel")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(quick) = &mut this.quick {
                                        quick.leaving_out = None;
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("guided-leave-out")
                                .small()
                                .primary()
                                .label("Leave Out")
                                .disabled(busy)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let reason = this.quick_input(|i| &i.reason, cx);
                                    this.guided_leave_out(chosen.clone(), reason, cx);
                                    if let Some(quick) = &mut this.quick {
                                        quick.leaving_out = None;
                                        if let Some(inputs) = &quick.inputs {
                                            inputs.reason.update(cx, |input, cx| {
                                                input.set_value("", window, cx)
                                            });
                                        }
                                    }
                                    cx.notify();
                                })),
                        ),
                );
        } else if q.guide_choices == Some(step.id) {
            let samples: Vec<String> = self
                .guided_counts()
                .and_then(|t| t.samples.as_ref())
                .and_then(Known::usable)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|s| !step.left_out.iter().any(|l| &l.sample == s))
                .filter(|s| !quick::samples::left_out(q).iter().any(|l| &l.sample == s))
                .collect();
            if !samples.is_empty() {
                let listener = cx.entity().downgrade();
                column = column.child(
                    h_flex().child(
                        Button::new("guided-leave-pick")
                            .small()
                            .ghost()
                            .label("Leave Out a Sample…")
                            .disabled(busy)
                            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, _| {
                                samples.iter().fold(menu, |menu, sample| {
                                    let sample = sample.clone();
                                    let listener = listener.clone();
                                    menu.item(PopupMenuItem::new(sample.clone()).on_click(
                                        move |_, _, cx| {
                                            listener
                                                .update(cx, |this, cx| {
                                                    if let Some(quick) = &mut this.quick {
                                                        quick.leaving_out = Some(sample.clone());
                                                    }
                                                    cx.notify();
                                                })
                                                .ok();
                                        },
                                    ))
                                })
                            }),
                    ),
                );
            }
        }
        column.text_color(p.text)
    }
}
