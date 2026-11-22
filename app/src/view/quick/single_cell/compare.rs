//! Compare conditions and Pathways use the Guide's inline choices and result rows.

use sandhill_proto::{GuidedStep, GuidedStepId, QuickDeMethod};

use super::super::cutoff_inputs;
use super::super::differential::note;
use super::{check_line, count, number_field};
use crate::look::{self, Palette};
use crate::quick::Quick;
use crate::quick::guided::{comparison_label, cutoffs_text, finished};
use crate::quick::single_cell::compare::{
    self, CompareEditor, SHARES, SHARES_FILE, SUMMARY, SUMMARY_FILE,
};
use crate::workbench::Workbench;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;

pub(super) fn continue_to(id: GuidedStepId, busy: bool, cx: &mut Context<Workbench>) -> Div {
    h_flex().child(
        Button::new("sc-compare-continue")
            .small()
            .label("Continue")
            .disabled(busy)
            .on_click(cx.listener(move |this, _, _, cx| this.guided_open(id, cx))),
    )
}

pub(super) fn table_button(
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
        let shares = compare::share_changes(step);
        if !shares.is_empty() {
            let mut results = v_flex().gap(px(look::GAP_4))
                .child(div().font_weight(FontWeight::SEMIBOLD).child("Changes in cell type shares"))
                .child(note(p, "propeller tests whether each cell type's share changed between conditions, using the samples as replicates."));
            for row in shares {
                let ratio = row
                    .log2_ratio
                    .map_or_else(|| "not available".into(), |n| format!("{n:+.2}"));
                let padj = row
                    .padj
                    .map_or_else(|| "not available".into(), |n| format!("{n:.3e}"));
                results = results.child(
                    v_flex()
                        .child(format!(
                            "{}: {}",
                            row.cell_type,
                            comparison_label(&row.pair)
                        ))
                        .child(note(p, format!("Log2 ratio {ratio} · Adjusted p {padj}"))),
                );
            }
            if step.outputs.iter().any(|file| file == SHARES_FILE) {
                results = results.child(h_flex().child(table_button(
                    "sc-compare-shares",
                    "Open Shares Table",
                    SHARES.into(),
                    SHARES_FILE.into(),
                    busy,
                    cx,
                )));
            }
            body = body.child(results);
        }
        body = body.children(step.checks.iter().map(|check| check_line(check, p)));
        if form.editor.is_none() {
            body = body.child(continue_to(GuidedStepId::Pathways, busy, cx));
        }
        body
    }
}
