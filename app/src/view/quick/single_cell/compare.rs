//! Compare conditions and Pathways use the Guide's inline choices and result rows.

use gpui_kit::component::checkbox::Checkbox;
use sandhill_proto::{GuidedAnalysis, GuidedStep, GuidedStepId, QuickDeMethod};

use super::super::cutoff_inputs;
use super::super::differential::note;
use super::{check_line, count, number_field};
use crate::look::{self, Palette};
use crate::quick::Quick;
use crate::quick::guided::{comparison_label, cutoffs_text, finished};
use crate::quick::pathways::{enrich_runs, plot_button, result_plots, validate_choices};
use crate::quick::single_cell::compare::{self, CompareEditor, SUMMARY, SUMMARY_FILE};
use crate::workbench::Workbench;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;

fn continue_to(id: GuidedStepId, busy: bool, cx: &mut Context<Workbench>) -> Div {
    h_flex().child(
        Button::new("sc-compare-continue")
            .small()
            .label("Continue")
            .disabled(busy)
            .on_click(cx.listener(move |this, _, _, cx| this.guided_open(id, cx))),
    )
}

fn table_button(
    id: impl Into<ElementId>,
    label: &'static str,
    table: String,
    file: String,
    busy: bool,
    cx: &mut Context<Workbench>,
) -> Button {
    Button::new(id)
        .small()
        .label(label)
        .disabled(busy)
        .on_click(cx.listener(move |this, _, window, cx| {
            this.sc_open_result_table(table.clone(), file.clone(), window, cx)
        }))
}

fn compare_editor(editor: &CompareEditor, busy: bool, cx: &mut Context<Workbench>) -> Div {
    let methods = [
        QuickDeMethod::Deseq2,
        QuickDeMethod::Edger,
        QuickDeMethod::Limma,
    ];
    let settings = editor.settings;
    let method_buttons =
        h_flex()
            .flex_wrap()
            .gap(px(look::GAP_4))
            .children(methods.into_iter().enumerate().map(|(ix, method)| {
                let button = Button::new(("sc-compare-method", ix))
                    .small()
                    .label(method.label());
                (if settings.method == method {
                    button.primary()
                } else {
                    button
                })
                .disabled(busy)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.sc_change_compare_choice(|s| s.method = method, cx);
                }))
            }));
    v_flex()
        .gap(px(look::GAP_6))
        .child(method_buttons)
        .children(match settings.method {
            QuickDeMethod::Deseq2 => Some(
                Checkbox::new("sc-compare-shrink")
                    .label("Shrink fold changes with apeglm")
                    .checked(settings.shrink)
                    .disabled(busy)
                    .on_click(cx.listener(|this, yes: &bool, _, cx| {
                        this.sc_change_compare_choice(|s| s.shrink = *yes, cx);
                    })),
            ),
            QuickDeMethod::Limma => Some(
                Checkbox::new("sc-compare-weights")
                    .label("Estimate sample quality weights")
                    .checked(settings.quality_weights)
                    .disabled(busy)
                    .on_click(cx.listener(|this, yes: &bool, _, cx| {
                        this.sc_change_compare_choice(|s| s.quality_weights = *yes, cx);
                    })),
            ),
            QuickDeMethod::Edger => None,
        })
        .child(cutoff_inputs(&editor.padj, Some(&editor.lfc), busy))
        .child(number_field(
            "Fewest cells of a cell type in a sample",
            &editor.min_cells,
            busy,
        ))
        .child(
            h_flex()
                .flex_wrap()
                .gap(px(look::GAP_8))
                .child(
                    Button::new("sc-compare-cancel")
                        .small()
                        .label("Cancel")
                        .disabled(busy)
                        .on_click(
                            cx.listener(|this, _, _, cx| this.sc_close_compare_choices(false, cx)),
                        ),
                )
                .child(
                    Button::new("sc-compare-apply")
                        .small()
                        .primary()
                        .label("Apply")
                        .disabled(busy || editor.value(cx).is_none())
                        .on_click(
                            cx.listener(|this, _, _, cx| this.sc_close_compare_choices(true, cx)),
                        ),
                ),
        )
}

impl Workbench {
    pub(super) fn render_sc_compare(
        &self,
        q: &Quick,
        step: &GuidedStep,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut body = v_flex().gap(px(look::GAP_6));
        let Some(design) = compare::design(q) else {
            return body;
        };
        let description = match design.description() {
            Ok(description) => description,
            Err(reason) => {
                return body.child(note(p, reason)).child(continue_to(
                    GuidedStepId::Report,
                    busy,
                    cx,
                ));
            }
        };
        let Some(form) = &q.sc.compare else {
            return body;
        };
        let ran = finished(step.status);
        let shares_only = design.shares_only();
        body = body.child(description);
        if !ran && let Some(reason) = &shares_only {
            body = body.child(div().text_color(p.warn).child(reason.clone()));
        }
        if shares_only.is_none() {
            body = body.child(cutoffs_text(form.settings.cutoffs, false));
            if let Some(editor) = &form.editor {
                body = body.child(compare_editor(editor, busy, cx));
            } else {
                body = body.child(note(
                    p,
                    format!(
                        "{}; at least {} cells of a cell type in each sample used.",
                        form.settings.method.label(),
                        form.settings.min_cells,
                    ),
                ));
            }
        }
        if form.editor.is_none() {
            body = body.child(
                h_flex()
                    .flex_wrap()
                    .gap(px(look::GAP_8))
                    .child(
                        Button::new("sc-compare-run")
                            .small()
                            .primary()
                            .label(if shares_only.is_some() {
                                "Show Cell Shares"
                            } else {
                                "Compare Conditions"
                            })
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, _, cx| this.sc_run_compare(cx))),
                    )
                    .children(shares_only.is_none().then(|| {
                        Button::new("sc-compare-choices")
                            .small()
                            .label("Change…")
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.sc_open_compare_choices(window, cx)
                            }))
                    })),
            );
        }
        if !ran {
            return body;
        }
        body = body.children(step.sentence.clone());
        if step.outputs.iter().any(|file| file == SUMMARY_FILE) {
            body = body.child(h_flex().child(table_button(
                "sc-compare-summary",
                "Open Summary Table",
                SUMMARY.into(),
                SUMMARY_FILE.into(),
                busy,
                cx,
            )));
        }
        let mut ix = 0usize;
        for row in compare::cell_types(step) {
            let group = v_flex()
                .gap(px(look::GAP_4))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(row.cell_type));
            body = body.child(if row.compared {
                group.children(row.comparisons.into_iter().map(|c| {
                    ix += 1;
                    h_flex()
                        .flex_wrap()
                        .gap(px(look::GAP_4))
                        .child(div().flex_1().min_w_0().child(format!(
                            "{}: {} higher, {} lower",
                            comparison_label(&c.pair),
                            count(c.up),
                            count(c.down)
                        )))
                        .child(table_button(
                            ("sc-changed-table", ix),
                            "Open Table",
                            c.table,
                            c.file,
                            busy,
                            cx,
                        ))
                }))
            } else {
                group.child(note(
                    p,
                    row.reason.unwrap_or_else(|| "Not compared.".into()),
                ))
            });
        }
        body = body.children(step.checks.iter().map(|check| check_line(check, p)));
        if form.editor.is_none() {
            body = body.child(continue_to(GuidedStepId::Pathways, busy, cx));
        }
        body
    }

    pub(super) fn render_sc_pathways(
        &self,
        analysis: &GuidedAnalysis,
        step: &GuidedStep,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut body = v_flex().gap(px(look::GAP_6));
        let inputs = match compare::pathway_inputs(analysis) {
            Ok(inputs) => inputs,
            Err(reason) => {
                return body.child(note(p, reason)).child(continue_to(
                    GuidedStepId::Report,
                    busy,
                    cx,
                ));
            }
        };
        let blocked = self
            .quick_typed_enrichment(cx)
            .and_then(|choices| validate_choices(&choices))
            .err();
        body = body.child(self.render_pathways(
            blocked,
            if finished(step.status) {
                "Run Again"
            } else {
                "Find Enriched Pathways"
            },
            Workbench::sc_run_pathways,
            cx,
        ));
        if !finished(step.status) {
            return body;
        }
        let recorded = compare::pathway_results(step);
        let mut ix = 0usize;
        for row in inputs.types {
            let mut group = v_flex()
                .gap(px(look::GAP_4))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(row.cell_type));
            let mut any = false;
            for comparison in row.comparisons {
                let Some(result) = recorded.iter().find(|r| r.table == comparison.table) else {
                    continue;
                };
                let Some((_, settings)) =
                    enrich_runs(&step.requests).find(|(table, _)| *table == &result.table)
                else {
                    continue;
                };
                any = true;
                ix += 1;
                let mut buttons = h_flex().flex_wrap().gap(px(look::GAP_4));
                for (side, table) in settings.tables.iter().enumerate() {
                    let label = if settings.choices.method.is_gsea() {
                        "Open Gene Sets"
                    } else if side == 0 {
                        "Open Higher Terms"
                    } else {
                        "Open Lower Terms"
                    };
                    let file = format!("{}/{table}.csv", settings.directory);
                    if step.outputs.contains(&file) {
                        buttons = buttons.child(table_button(
                            format!("sc-terms-table-{ix}-{side}"),
                            label,
                            table.clone(),
                            file,
                            busy,
                            cx,
                        ));
                    }
                }
                if result.up > 0 || result.down > 0 {
                    for (plot_ix, &plot) in result_plots(settings.choices.method).iter().enumerate()
                    {
                        let settings = settings.clone();
                        buttons = buttons.child(
                            Button::new(format!("sc-pathways-plot-{ix}-{plot_ix}"))
                                .small()
                                .label(plot_button(plot))
                                .disabled(busy)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.quick_draw_enrichment(plot, &settings, cx);
                                })),
                        );
                    }
                }
                group = group.child(
                    v_flex()
                        .gap(px(look::GAP_4))
                        .child(format!(
                            "{}: {} terms higher, {} lower",
                            comparison_label(&comparison.pair),
                            count(result.up),
                            count(result.down)
                        ))
                        .child(buttons),
                );
            }
            if any {
                body = body.child(group);
            }
        }
        body.child(continue_to(GuidedStepId::Report, busy, cx))
    }
}
