//! scop Pathways choices and tables, using the Guide's inline layout.

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use sandhill_proto::{GuidedAnalysis, GuidedStep, GuidedStepId, ScEnrichMethod};

use super::compare::{continue_to, table_button};
use super::{check_line, count, number_field};
use crate::look::{self, Palette};
use crate::quick::guided::{comparison_label, finished};
use crate::quick::single_cell::pathways::{DATABASES, RERUN_COMPARE, results, source};
use crate::workbench::Workbench;

impl Workbench {
    pub(super) fn render_sc_pathways(
        &self,
        analysis: &GuidedAnalysis,
        step: &GuidedStep,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut body = v_flex().gap(px(look::GAP_6));
        let source = match source(analysis) {
            Ok(source) => source,
            Err(reason) => {
                body = body.child(div().text_color(p.muted).child(reason));
                if reason == RERUN_COMPARE {
                    body = body.child(
                        h_flex().child(
                            Button::new("sc-pathways-rerun-compare")
                                .small()
                                .label("Open Compare Conditions")
                                .disabled(busy)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.guided_open(GuidedStepId::Compare, cx)
                                })),
                        ),
                    );
                }
                return body.child(continue_to(GuidedStepId::Report, busy, cx));
            }
        };
        let Some(form) = self.quick.as_ref().and_then(|q| q.sc.pathways.as_ref()) else {
            return body;
        };
        let ran = finished(step.status);
        let methods = [
            (ScEnrichMethod::Ora, "Over-representation"),
            (ScEnrichMethod::Gsea, "GSEA"),
        ];
        let method_buttons = h_flex().flex_wrap().gap(px(look::GAP_4)).children(
            methods
                .into_iter()
                .enumerate()
                .map(|(ix, (method, label))| {
                    let button = Button::new(("sc-pathways-method", ix)).small().label(label);
                    (if form.method == method {
                        button.primary()
                    } else {
                        button
                    })
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.sc_change_pathways(|form| form.method = method, cx)
                    }))
                }),
        );
        let db_buttons = h_flex().flex_wrap().gap(px(look::GAP_4)).children(
            DATABASES.into_iter().enumerate().map(|(ix, (db, label))| {
                let button = Button::new(("sc-pathways-db", ix)).small().label(label);
                (if form.db == db {
                    button.primary()
                } else {
                    button
                })
                .disabled(busy || db == "TRRUST" && source.organism != "human")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.sc_change_pathways(|form| form.db = db.into(), cx)
                }))
            }),
        );
        let can_simplify = form.can_simplify();
        let problem = source.blocked(form.method, &form.db).or_else(|| {
            form.value(cx).is_none().then_some("Choose an adjusted p above 0 and at most 1, and whole gene set sizes from 1 with the smallest no larger than the largest.")
        });
        body = body
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Method"))
            .child(method_buttons)
            .child(div().text_color(p.muted).child(match form.method {
                ScEnrichMethod::Ora => {
                    "Looks for gene sets among the changed genes, higher and lower apart."
                }
                ScEnrichMethod::Gsea => {
                    "Ranks all tested genes to find sets nearer the higher or lower end."
                }
            }))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Gene sets"))
            .child(db_buttons)
            .child(number_field("Term adjusted p below", &form.term_padj, busy))
            .child(number_field("Smallest gene set", &form.min_size, busy))
            .child(number_field("Largest gene set", &form.max_size, busy))
            .child(
                Checkbox::new("sc-pathways-simplify")
                    .label("Merge similar GO terms")
                    .checked(can_simplify && form.simplify)
                    .disabled(busy || !can_simplify)
                    .on_click(cx.listener(|this, yes: &bool, _, cx| {
                        this.sc_change_pathways(|form| form.simplify = *yes, cx)
                    })),
            )
            .children(problem.map(|reason| div().text_color(p.warn).child(reason)))
            .child(
                h_flex().child(
                    Button::new("sc-pathways-run")
                        .small()
                        .primary()
                        .label(if ran {
                            "Run Again"
                        } else {
                            "Find Enriched Pathways"
                        })
                        .disabled(busy || problem.is_some())
                        .on_click(cx.listener(|this, _, _, cx| this.sc_run_pathways(cx))),
                ),
            );
        if ran {
            body = body.children(step.sentence.clone());
            for (ix, row) in results(step).into_iter().enumerate() {
                let buttons = h_flex().flex_wrap().gap(px(look::GAP_4)).children(
                    row.tables.into_iter().enumerate().map(|(side, table)| {
                        let label = match table.direction.as_str() {
                            "up" => "Open Higher Terms",
                            "down" => "Open Lower Terms",
                            "gsea" => "Open Gene Sets",
                            _ => "Open Table",
                        };
                        table_button(
                            format!("sc-pathways-table-{ix}-{side}"),
                            label,
                            table.table,
                            table.file,
                            busy,
                            cx,
                        )
                    }),
                );
                body = body.child(
                    v_flex()
                        .gap(px(look::GAP_4))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(row.cell_type))
                        .child(format!(
                            "{}: {} terms higher, {} lower",
                            comparison_label(&row.pair),
                            count(row.up),
                            count(row.down)
                        ))
                        .child(buttons),
                );
            }
        }
        if step.status != sandhill_proto::GuidedStatus::OutOfDate {
            body = body.children(step.checks.iter().map(|check| check_line(check, p)));
        }
        if ran || problem.is_some() {
            body = body.child(continue_to(GuidedStepId::Report, busy, cx));
        }
        body
    }
}
