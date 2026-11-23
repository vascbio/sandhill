//! The Guide of a guided analysis (`crate::quick::guided`): the steps, one
//! line each when done, and the open one with what it is for, its choices,
//! Run, what it found, its checks and what to look at.

use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use sandhill_proto::{
    GuidedAnalysis, GuidedCheck, GuidedInputRole, GuidedKind, GuidedOutcome, GuidedStatus,
    GuidedStep, GuidedStepId, QuickRequest,
};

use super::*;
use crate::quick::guided::{
    comparison_label, comparisons_text, cutoffs_text, finished, open_step, pathways_text,
};
use crate::quick::pathways::enrich_runs;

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
            "Finding changed genes compares groups of samples. Check which group each sample is in; a sample sheet fills this in. Batches, such as samples prepared on different days, can be another factor."
        }
        GuidedStepId::Quality => {
            "Before comparing groups, check the samples look as expected: libraries of similar size, and replicates of a group more like each other than like the other groups."
        }
        GuidedStepId::Changed => {
            "DESeq2 compares the groups and gives each gene a fold change and an adjusted p-value. Change… has the other methods, designs and batch handling."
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
            "genes far out and high up in the volcano plot changed the most and most surely; grey ones didn't pass the cutoffs.",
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
    let (name, colour) = match check.outcome {
        GuidedOutcome::Pass => ("step.done", p.ok),
        GuidedOutcome::Warning => ("warning", p.warn),
        GuidedOutcome::Fail => ("step.failed", p.err),
    };
    h_flex()
        .items_start()
        .gap(px(look::GAP_4))
        .child(
            div()
                .mt(px(2.))
                .child(icon(name).size(px(look::ICON_SMALL)).text_color(colour)),
        )
        .child(div().flex_1().min_w_0().child(check.text.clone()))
}

impl Workbench {
    /// The Guide of a project made by Start an Analysis.
    pub(super) fn render_guided(
        &self,
        q: &quick::Quick,
        analysis: &GuidedAnalysis,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = *Palette::get(cx);
        let open = open_step(analysis, q.step_open);
        let single_cell = analysis.kind == GuidedKind::SingleCell;
        let organism = q.card.organism.as_ref().and_then(Known::usable).cloned();
        let samples = self
            .guided_counts()
            .and_then(|t| t.samples.as_ref())
            .and_then(Known::usable)
            .map(Vec::len);
        let samples = if single_cell {
            Some(crate::quick::single_cell::input_names(q).count())
        } else {
            samples
        };
        let sub = [
            Some(analysis.kind.label().to_string()),
            organism,
            samples.map(|n| format!("{n} samples")),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        let mut body = v_flex()
            .gap(px(look::GAP_8))
            .child(
                v_flex()
                    .child(
                        div()
                            .text_size(px(look::chrome()))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(analysis.name.clone()),
                    )
                    .child(div().text_color(p.muted).child(sub)),
            )
            .children(self.guide_tables(q, &p, cx));
        if open.is_none() {
            body = body.children(self.guided_input_problems(q, &p, cx));
        }
        let mut steps = v_flex().gap(px(look::GAP_2));
        for (ix, step) in analysis.steps.iter().enumerate() {
            let shown = open == Some(step.id);
            steps = steps.child(self.guided_row(ix, step, shown, &p, cx));
            if shown {
                steps = steps.child(self.guided_body(step, &p, cx));
            }
        }
        body.child(steps)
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
                                                .flex_1()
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
        &self,
        ix: usize,
        step: &GuidedStep,
        shown: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let single_cell = self
            .quick
            .as_ref()
            .and_then(crate::quick::single_cell::analysis)
            .is_some();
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
                .m(px(1.))
                .rounded_full()
                .border_1()
                .border_color(if shown { p.accent } else { p.faint })
                .into_any_element(),
        };
        let what = match step.status {
            GuidedStatus::OutOfDate => "out of date: run it again".to_string(),
            GuidedStatus::Warning => step
                .checks
                .iter()
                .find(|c| c.outcome != GuidedOutcome::Pass)
                .map(|c| c.text.clone())
                .unwrap_or_default(),
            GuidedStatus::Done => step
                .sentence
                .clone()
                .unwrap_or_else(|| purpose(step.id, single_cell).to_string()),
            GuidedStatus::NotRun => purpose(step.id, single_cell).to_string(),
        };
        let id = step.id;
        h_flex()
            .id(("guided-step", ix))
            .gap(px(look::GAP_8))
            .px(px(look::GAP_6))
            .min_h(px(look::row()))
            .rounded(px(look::CONTROL_RADIUS))
            .cursor_pointer()
            .when(shown, |d| d.bg(p.accent_soft))
            .hover(|d| d.bg(p.ink(look::ROW_HOVER)))
            .child(div().flex_none().w(px(look::ICON)).child(mark))
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if step.status == GuidedStatus::NotRun && !shown {
                        p.muted
                    } else {
                        p.text
                    })
                    .child(format!("{}  {}", ix + 1, step.id.label())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_color(p.muted)
                    .child(what),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.guided_open(id, cx)))
    }

    /// The open step: what it is for, its choices, Run, and what it found.
    fn guided_body(&self, step: &GuidedStep, p: &Palette, cx: &mut Context<Self>) -> Div {
        let Some(q) = &self.quick else {
            return div();
        };
        let single_cell = crate::quick::single_cell::analysis(q).is_some();
        let busy = q.busy.is_some() || q.loaded_in.is_none() || q.links.locating.is_some();
        let ran = finished(step.status);
        let mut body = v_flex()
            .gap(px(look::GAP_6))
            .pl(px(look::ICON + look::GAP_8 + look::GAP_6))
            .pr(px(look::GAP_6))
            .pb(px(look::GAP_8))
            .child(
                div()
                    .text_color(p.muted)
                    .child(explanation(step.id, single_cell)),
            );
        let id = step.id;
        if id == GuidedStepId::Samples && q.links.status.linked {
            body = body.child(div().text_color(p.muted).child(
                "Your files stay where they are: data/ links to them. Moving or deleting them stops this analysis.",
            ));
        }
        body = body.children(self.guided_input_problems(q, p, cx));
        let run_label = |first: &'static str| if ran { "Run Again" } else { first };
        match step.id {
            id if single_cell && id != GuidedStepId::Report => {
                body = body.child(self.render_sc_step(q, step, busy, p, cx));
            }
            GuidedStepId::Samples => {
                match self.guided_counts() {
                    Some(table) => {
                        let rows = q
                            .tables
                            .iter()
                            .find(|t| t.name == table.name)
                            .map(|t| t.rows);
                        let samples = table
                            .samples
                            .as_ref()
                            .and_then(Known::usable)
                            .map_or(&[][..], Vec::as_slice);
                        let file = crate::panes::files::base_name(&table.file);
                        body = body
                            .child(quick::samples::summary(
                                q,
                                samples.iter().map(String::as_str),
                            ))
                            .child(h_flex().child(
                                self.guided_samples_table_button(busy || samples.is_empty(), cx),
                            ))
                            .child(match rows {
                                Some(rows) => format!("{file}: {rows} genes"),
                                None => file.to_string(),
                            })
                            .children(self.symbols_line(table, false, p, cx))
                            .child(
                                self.render_guided_samples(
                                    samples
                                        .iter()
                                        .map(|sample| (sample.as_str(), sample.clone())),
                                    true,
                                    cx,
                                ),
                            );
                    }
                    None if !q
                        .links
                        .status
                        .missing
                        .iter()
                        .any(|input| input.role == GuidedInputRole::Counts) =>
                    {
                        body =
                            body.child(div().text_color(p.muted).child("Reading the count table…"))
                    }
                    None => {}
                }
                let checks = self.guided_sample_checks();
                let blocked =
                    checks.is_empty() || checks.iter().any(|c| c.outcome == GuidedOutcome::Fail);
                body = body
                    .children(checks.iter().map(|c| check_line(c, p)))
                    .child(
                        h_flex().child(
                            Button::new("guided-samples-continue")
                                .small()
                                .primary()
                                .label("Continue")
                                .disabled(blocked || busy)
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.guided_continue_samples(cx)),
                                ),
                        ),
                    );
            }
            GuidedStepId::Quality => {
                body = body.child(
                    h_flex().gap(px(look::GAP_8)).child(
                        Button::new("guided-quality-run")
                            .small()
                            .primary()
                            .label(run_label("Run the Quality Check"))
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, _, cx| this.guided_run_quality(cx))),
                    ),
                );
                if ran {
                    body = body
                        .children(step.sentence.clone())
                        .children(step.checks.iter().map(|c| check_line(c, p)));
                }
                body = body.child(self.guided_leave_out_row(step, busy, p, cx));
            }
            GuidedStepId::Changed => {
                let counts = self.guided_counts().cloned();
                let request = counts
                    .as_ref()
                    .and_then(|table| self.guided_changed_request(table, &mut Vec::new(), cx));
                // What Find Changed Genes will compare, before it runs.
                let compares = request.as_ref().and_then(comparisons_text);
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
                body = body.children(compares).child(
                    h_flex()
                        .gap(px(look::GAP_8))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(cutoffs_text(q.card.cutoffs, omnibus)),
                        )
                        .child(
                            Button::new("guided-cutoffs")
                                .small()
                                .label(if editing {
                                    "Hide Cutoffs"
                                } else {
                                    "Change Cutoffs…"
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.quick_toggle(Item::Cutoffs, cx)
                                })),
                        ),
                );
                if editing {
                    body = body.child(self.render_cutoffs_editor(
                        omnibus,
                        busy,
                        |this, cutoffs, cx| this.guided_change_cutoffs(cutoffs, cx),
                        cx,
                    ));
                }
                // With the choices open, their own Find Changed Genes runs
                // this step; one button, not two.
                let mut row = h_flex().gap(px(look::GAP_8));
                if !q.show_differential {
                    row = row.child(
                        Button::new("guided-changed-run")
                            .small()
                            .primary()
                            .label(run_label("Find Changed Genes"))
                            .disabled(busy || counts.is_none())
                            .on_click(cx.listener(|this, _, _, cx| this.guided_run_changed(cx))),
                    );
                }
                body = body.child(
                    row.child(
                        Button::new("guided-changed-change")
                            .small()
                            .label(if q.show_differential {
                                "Hide Choices"
                            } else {
                                "Change…"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(quick) = &mut this.quick {
                                    quick.show_differential = !quick.show_differential;
                                }
                                cx.notify();
                            })),
                    ),
                );
                if q.show_differential
                    && let Some(table) = &counts
                {
                    body = body.child(self.render_find_changed_genes(table, cx));
                }
                if ran {
                    body = body.children(step.sentence.clone());
                }
            }
            GuidedStepId::Pathways => {
                // What the step still needs, before Run is offered.
                let results = self.guided_results();
                let blocked = if results.is_empty() {
                    Some("Find changed genes first.")
                } else {
                    results
                        .iter()
                        .find_map(|(table, _)| self.quick_enrich_request(table, &[], cx).err())
                };
                body = body
                    .children(pathways_text(&results))
                    .child(self.render_pathways(
                        blocked,
                        run_label("Find Enriched Pathways"),
                        Workbench::guided_run_pathways,
                        cx,
                    ));
                if ran {
                    // Each comparison's plots, found again from the record.
                    let results: Vec<_> = enrich_runs(&step.requests)
                        .map(|(table, settings)| {
                            let label = settings
                                .comparison
                                .as_ref()
                                .map_or_else(|| table.clone(), comparison_label);
                            (label, settings.clone())
                        })
                        .collect();
                    body = body
                        .children(step.sentence.clone())
                        .children(self.render_pathway_plots(results, cx));
                }
            }
            GuidedStepId::Report => {
                body = body.child(
                    h_flex()
                        .gap(px(look::GAP_8))
                        .child(
                            Button::new("guided-report-write")
                                .small()
                                .primary()
                                .label(if ran {
                                    "Write It Again"
                                } else {
                                    "Write the Report"
                                })
                                .disabled(busy)
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.guided_report(false, cx)),
                                ),
                        )
                        .child(
                            Button::new("guided-report-render")
                                .small()
                                .label("Make the HTML")
                                .disabled(busy)
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.guided_report(true, cx)),
                                ),
                        ),
                );
                if let Some(report) = &q.report {
                    let file = report.file.clone();
                    let mut row = h_flex()
                        .flex_wrap()
                        .gap(px(look::GAP_8))
                        .child(format!("Wrote {}.", report.file))
                        .child(
                            Button::new("guided-report-open")
                                .small()
                                .label(format!("Open {file}"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_file(file.clone(), cx)
                                })),
                        );
                    if let (Some(html), Some(project)) = (&report.rendered, &self.project) {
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
        if ran && let Some(text) = look_at(step, single_cell) {
            body = body.child(
                div()
                    .text_color(p.muted)
                    .child(format!("What to look at: {text}")),
            );
        }
        if ran
            && step.id != GuidedStepId::Report
            && !(single_cell
                && matches!(
                    id,
                    GuidedStepId::Samples | GuidedStepId::Compare | GuidedStepId::Pathways
                ))
        {
            body = body.child(
                h_flex().child(
                    Button::new("guided-continue")
                        .small()
                        .label("Continue")
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, _, cx| this.guided_open_next(id, cx))),
                ),
            );
        }
        if let Some(busy) = &q.busy {
            body = body.child(div().text_color(p.muted).child(busy.clone()));
        }
        if let Some(error) = &q.error {
            body = body.child(div().text_color(p.err).child(error.clone()));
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
                            .flex_1()
                            .min_w_0()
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
                .children(input.map(|input| gpui_kit::component::input::Input::new(&input).small()))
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
        } else {
            let samples: Vec<String> = self
                .guided_counts()
                .and_then(|t| t.samples.as_ref())
                .and_then(Known::usable)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|s| !step.left_out.iter().any(|l| &l.sample == s))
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
