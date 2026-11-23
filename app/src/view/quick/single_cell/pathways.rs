//! scop Pathways choices and tables, using the Guide's inline layout.

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use sandhill_proto::{GuidedAnalysis, GuidedStep, GuidedStepId, ScEnrichMethod};

use super::compare::table_button;
use super::number_field;
use crate::look::{self, Palette};
use crate::quick::guided::{DirectionalCounts, comparison_label, finished};
use crate::quick::single_cell::pathways::{DATABASES, RERUN_COMPARE, results, source};
use crate::view::quick::guided::{result_table, result_tiles};
use crate::workbench::Workbench;

impl Workbench {
    pub(in crate::view::quick) fn sc_pathways_problem(
        &self,
        analysis: &GuidedAnalysis,
        cx: &App,
    ) -> Option<&'static str> {
        let source = match source(analysis) {
            Ok(source) => source,
            Err(reason) => return Some(reason),
        };
        let form = self.quick.as_ref()?.sc.pathways.as_ref()?;
        source.blocked(form.method, &form.db).or_else(|| {
            form.value(cx).is_none().then_some("Choose an adjusted p above 0 and at most 1, and whole gene set sizes from 1 with the smallest no larger than the largest.")
        })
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
                return body;
            }
        };
        let Some(q) = &self.quick else { return body };
        let Some(form) = &q.sc.pathways else {
            return body;
        };
        let ran = finished(step.status);
        let editing = q.guide_choices == Some(GuidedStepId::Pathways);
        if editing {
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
                );
        }
        let problem = self.sc_pathways_problem(analysis, cx);
        if !ran || editing {
            body = body.child(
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
        }
        if ran {
            body = body.children(step.sentence.clone());
            let results = results(step);
            if results.iter().any(|row| !row.tables.is_empty()) {
                body = body.child(h_flex().child(self.guide_plot_history_button(cx)));
            }
            for (ix, row) in results.into_iter().enumerate() {
                let tables = row.tables.into_iter().enumerate().map(|(side, table)| {
                    let label = match table.direction.as_str() {
                        "up" => "Higher terms",
                        "down" => "Lower terms",
                        _ => "Gene sets",
                    };
                    result_table(
                        label,
                        table_button(
                            format!("sc-pathways-table-{ix}-{side}"),
                            "Open Table",
                            table.table,
                            table.file,
                            busy,
                            cx,
                        ),
                    )
                });
                body = body.child(
                    v_flex()
                        .gap(px(look::GAP_4))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(row.cell_type))
                        .child(div().text_color(p.muted).child(comparison_label(&row.pair)))
                        .child(result_tiles(
                            DirectionalCounts::pair(row.up, row.down),
                            "Term hits",
                            p,
                        ))
                        .children(tables),
                );
            }
        }
        body
    }
}
