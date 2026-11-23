//! Finished bulk steps: recorded counts and the existing plot and table actions.

use sandhill_proto::QuickPlot;

use super::*;
use crate::quick::guided::{bulk_counts, comparison_label};

impl Workbench {
    pub(super) fn guided_quality_plots(
        &self,
        step: &GuidedStep,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        h_flex().flex_wrap().gap(px(look::GAP_6)).children(
            step.requests
                .iter()
                .enumerate()
                .filter_map(|(ix, request)| {
                    let QuickRequest::Plot { plot, .. } = request else {
                        return None;
                    };
                    let plot = *plot;
                    Some(
                        Button::new(("guided-qc-plot", ix))
                            .small()
                            .label(quick::plot_label(plot))
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.guided_draw_quality_plot(plot, cx);
                                this.guide_show_plots(cx);
                            })),
                    )
                }),
        )
    }

    pub(super) fn guided_changed_results(
        &self,
        step: &GuidedStep,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let method = step.requests.iter().find_map(|request| match request {
            QuickRequest::Differential { settings, .. } => Some(settings.method.label()),
            _ => None,
        });
        let results = self.guided_results();
        let mut body = v_flex().gap(px(look::GAP_8));
        if !results
            .iter()
            .any(|(table, _)| bulk_counts(step, &table.name).is_some())
        {
            body = body.children(
                step.sentence
                    .as_ref()
                    .map(|text| div().text_color(p.muted).child(text.clone())),
            );
        }
        for (ix, (table, comparison)) in results.into_iter().enumerate() {
            let table_name = table.name;
            let name = table_name.clone();
            let counts = bulk_counts(step, &table_name);
            let comparison = format!("{} compared with {}", comparison.higher, comparison.lower);
            let subtitle = method.map_or_else(
                || comparison.clone(),
                |method| format!("{method} · {comparison}"),
            );
            let plot_button = |plot, label| {
                let name = table_name.clone();
                Button::new(format!("guided-de-{ix}-{plot:?}"))
                    .small()
                    .label(label)
                    .disabled(busy)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.guided_draw_result(plot, &name, cx)),
                    )
            };
            let mut plots = h_flex()
                .flex_wrap()
                .gap(px(look::GAP_6))
                .child(plot_button(QuickPlot::Volcano, "Volcano"));
            if table.mean.as_ref().and_then(Known::usable).is_some() {
                plots = plots.child(plot_button(QuickPlot::Ma, "MA plot"));
            }
            let visuals = v_flex()
                .items_start()
                .gap(px(look::GAP_6))
                .children(counts.map(|counts| result_tiles(counts, "In all", p)))
                .child(plots);
            let details = v_flex()
                .flex_1()
                .min_w(px(look::GUIDE_TILE * 2.))
                .max_w_full()
                .gap(px(look::GAP_4))
                .child(result_table(
                    "All results",
                    Button::new(("guided-de-table", ix))
                        .small()
                        .label("Open Table")
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.quick_view_output(name.clone(), window, cx)
                        })),
                ))
                .child(result_table(
                    "Changed genes",
                    plot_button(QuickPlot::TopGenes, "Open Table")
                        .disabled(busy || counts.is_some_and(|counts| counts.total == 0)),
                ))
                .children(look_at(step, false).map(|text| look_at_note(text, p)))
                .children(
                    step.checks
                        .iter()
                        .filter(|check| check.outcome == GuidedOutcome::Pass)
                        .map(|check| check_line(check, p)),
                );
            body = body.child(div().text_color(p.muted).child(subtitle)).child(
                h_flex()
                    .items_start()
                    .flex_wrap()
                    .gap(px(look::GAP_12))
                    .child(visuals)
                    .child(details),
            );
        }
        body
    }

    fn guided_draw_result(&mut self, plot: QuickPlot, table: &str, cx: &mut Context<Self>) {
        match self.quick_run_plot(plot, Some(table), "", None, cx) {
            Ok(()) if plot != QuickPlot::TopGenes => self.guide_show_plots(cx),
            Err(error) => {
                if let Some(q) = &mut self.quick {
                    q.error = Some(error.to_string());
                }
                cx.notify();
            }
            Ok(()) => {}
        }
    }

    pub(super) fn guided_pathway_results(
        &self,
        step: &GuidedStep,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(q) = &self.quick else { return div() };
        let mut body = v_flex().gap(px(look::GAP_8));
        if !step.facts["comparisons"].is_array() {
            body = body.children(step.sentence.clone());
        }
        for (ix, (from, settings)) in enrich_runs(&step.requests).enumerate() {
            let label = settings
                .comparison
                .as_ref()
                .map_or_else(|| from.clone(), comparison_label);
            let counts = bulk_counts(step, &settings.object);
            let tables = settings
                .tables
                .iter()
                .enumerate()
                .filter_map(|(side, name)| {
                    let table =
                        q.card.tables.iter().find(|table| {
                            &table.name == name && step.outputs.contains(&table.file)
                        })?;
                    let name = table.name.clone();
                    let file = table.file.clone();
                    let label = if settings.choices.method.is_gsea() {
                        "Gene sets"
                    } else if side == 0 {
                        "Higher terms"
                    } else {
                        "Lower terms"
                    };
                    Some(result_table(
                        label,
                        Button::new(format!("guided-pathway-{ix}-{side}"))
                            .small()
                            .label("Open Table")
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.sc_open_result_table(name.clone(), file.clone(), window, cx)
                            })),
                    ))
                });
            body = body.child(
                v_flex()
                    .items_start()
                    .gap(px(look::GAP_6))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
                    .children(counts.map(|counts| result_tiles(counts, "Term hits", p)))
                    .when(counts.is_none_or(|n| n.total > 0), |d| {
                        d.child(self.render_pathway_plot_buttons(ix, settings, busy, cx))
                    })
                    .children(tables),
            );
        }
        body
    }
}
