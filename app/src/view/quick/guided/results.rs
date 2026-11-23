//! Expected outputs and finished bulk steps: counts, saved figures and tables.

use sandhill_proto::QuickPlot;

use super::*;
use crate::quick::guided::{bulk_counts, comparison_label};
use crate::quick::pathways as pathway_choices;

pub(super) fn preview(q: &quick::Quick, id: GuidedStepId, single_cell: bool, p: &Palette) -> Div {
    use GuidedStepId as Step;
    type Outputs = &'static [(&'static str, &'static str)];
    let (plots, tables): (Outputs, Outputs) = match id {
        Step::Quality if single_cell => (
            &[
                (
                    "Cell quality metrics",
                    "See where the cutoffs fall for each sample.",
                ),
                (
                    "Quality check outcomes",
                    "See how many cells are kept or removed.",
                ),
            ],
            &[],
        ),
        Step::Quality => (
            &[
                (
                    "Library sizes",
                    "Compare the number of reads in each sample.",
                ),
                (
                    "Count distribution",
                    "Compare how counts are spread in each sample.",
                ),
                ("PCA", "See which samples look alike overall."),
                (
                    "Sample correlation",
                    "Check how closely each pair of samples agrees.",
                ),
            ],
            &[],
        ),
        Step::Changed => (
            &[
                (
                    "Volcano",
                    "See the size of each change and the evidence for it.",
                ),
                (
                    "MA plot",
                    "See how fold change varies with average expression.",
                ),
                (
                    "Heatmap",
                    "The 50 most changed genes each way across the samples.",
                ),
            ],
            &[
                (
                    "All results",
                    "Read the fold changes and adjusted p-values for every gene.",
                ),
                ("Changed genes", "See only the genes that pass the cutoffs."),
            ],
        ),
        Step::Clusters => (
            &[
                (
                    "PCA elbow plot",
                    "See how much variation each component explains.",
                ),
                ("UMAP by cluster", "See how the cells group by expression."),
            ],
            &[],
        ),
        Step::Markers => (
            &[(
                "Top cluster marker genes",
                "Compare the genes that stand out in each cluster.",
            )],
            &[("Marker genes", "Read the marker statistics by cluster.")],
        ),
        Step::Names => (
            &[(
                "UMAP by named cluster",
                "See the assigned cell types on the map.",
            )],
            &[(
                "Cluster names",
                "Read the names and cell counts for each cluster.",
            )],
        ),
        Step::Compare
            if sc::compare::design(q).is_some_and(|design| design.shares_only().is_some()) =>
        {
            (
                &[(
                    "Each sample's share of each cell type",
                    "Compare cell type proportions by sample.",
                )],
                &[(
                    "Comparison summary",
                    "See which cell types can be compared.",
                )],
            )
        }
        Step::Compare => (
            &[
                (
                    "Genes higher and lower by cell type",
                    "See where each condition changes more genes.",
                ),
                (
                    "Sample PCA by cell type",
                    "Check how closely the samples group within each cell type.",
                ),
                (
                    "Each sample's share of each cell type",
                    "Compare cell type proportions by sample.",
                ),
                (
                    "Cell type share changes",
                    "See the estimated change in proportion where it can be tested.",
                ),
                (
                    "Volcano",
                    "Read the size and evidence of changes within each cell type.",
                ),
            ],
            &[
                ("Comparison summary", "See which cell types were compared."),
                (
                    "Changed genes",
                    "Read the genes passing the cutoffs for each comparison.",
                ),
                (
                    "Changes in cell type shares",
                    "Read estimated changes and adjusted p-values where available.",
                ),
            ],
        ),
        Step::Pathways if single_cell => {
            if q.sc
                .pathways
                .as_ref()
                .is_some_and(|form| form.method == sandhill_proto::ScEnrichMethod::Gsea)
            {
                (
                    &[(
                        "Gene set enrichment",
                        "See which gene sets lie toward either end of the ranking.",
                    )],
                    &[(
                        "Gene sets",
                        "Read enrichment scores and adjusted p-values by cell type.",
                    )],
                )
            } else {
                (
                    &[(
                        "Pathway enrichment",
                        "See which terms stand out in each comparison.",
                    )],
                    TERM_TABLES,
                )
            }
        }
        Step::Pathways if q.card.enrichment.method.is_gsea() => (
            &[
                (
                    "Volcano plot",
                    "See which gene sets are enriched and how strongly.",
                ),
                (
                    "Ridge plot",
                    "See the fold changes of the genes driving enrichment.",
                ),
                ("Bar plot", "Compare normalized enrichment scores."),
            ],
            &[(
                "Gene sets",
                "Read the enrichment scores and adjusted p-values.",
            )],
        ),
        Step::Pathways => (
            &[
                (
                    "Dot plot",
                    "Compare the share of changed genes in each term.",
                ),
                (
                    "Bar plot",
                    "See terms associated with genes higher and lower.",
                ),
            ],
            TERM_TABLES,
        ),
        Step::Report => (
            &[],
            &[
                (
                    "Quarto report",
                    "Keep the analysis, figures and methods in one editable document.",
                ),
                (
                    "HTML report",
                    "Render a version you can open in a browser or share.",
                ),
            ],
        ),
        Step::Samples => return div(),
    };
    let group = |title, mark, rows: Outputs| {
        v_flex()
            .gap(px(look::GAP_4))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .children(rows.iter().map(|&(name, detail)| {
                h_flex()
                    .items_start()
                    .gap(px(look::GAP_6))
                    .child(icon(mark).size(px(look::ICON_SMALL)).text_color(p.muted))
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                            .child(
                                div()
                                    .max_w(px(look::GUIDE_PROSE))
                                    .text_color(p.muted)
                                    .child(detail),
                            ),
                    )
            }))
    };
    v_flex()
        .gap(px(look::GAP_8))
        .pt(px(look::GAP_6))
        .child(
            div()
                .text_size(px(look::tab_text()))
                .font_weight(FontWeight::SEMIBOLD)
                .child("What this step makes"),
        )
        .children((!plots.is_empty()).then(|| group("Plots", "file.image", plots)))
        .children((!tables.is_empty()).then(|| {
            group(
                if id == Step::Report {
                    "Files"
                } else {
                    "Tables"
                },
                if id == Step::Report {
                    "file.quarto"
                } else {
                    "table"
                },
                tables,
            )
        }))
}

const TERM_TABLES: &[(&str, &str)] = &[
    (
        "Higher terms",
        "Read the terms found among genes with higher expression.",
    ),
    (
        "Lower terms",
        "Read the terms found among genes with lower expression.",
    ),
];

/// The grid sizes thumbnails; redraw buttons still keep their natural width.
fn plot_cell(thumbnail: Option<Button>, draw: impl FnOnce() -> Button) -> Div {
    h_flex().min_w_0().child(thumbnail.unwrap_or_else(draw))
}

impl Workbench {
    fn guided_plot_thumbnail(
        &self,
        step: &GuidedStep,
        plot: QuickPlot,
        table: &str,
        p: &Palette,
        cx: &Context<Self>,
    ) -> Option<Button> {
        let figure = step
            .figures
            .iter()
            .find(|figure| figure.plot == Some(plot) && figure.table.as_deref() == Some(table))?;
        self.guide_thumbnail(step.id, figure, p, cx)
    }

    pub(super) fn guided_quality_plots(
        &self,
        step: &GuidedStep,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        guide_plot_grid().children(
            step.requests
                .iter()
                .enumerate()
                .filter_map(|(ix, request)| {
                    let QuickRequest::Plot { plot, table, .. } = request else {
                        return None;
                    };
                    let plot = *plot;
                    let thumbnail = self.guided_plot_thumbnail(step, plot, table, p, cx);
                    Some(plot_cell(thumbnail, || {
                        Button::new(("guided-qc-plot", ix))
                            .small()
                            .label(quick::plot_label(plot))
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.guided_draw_quality_plot(plot, cx);
                                this.guide_show_plots(cx);
                            }))
                    }))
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
            body = body.children(step.sentence.as_ref().map(|text| {
                div()
                    .max_w(px(look::GUIDE_PROSE))
                    .text_color(p.muted)
                    .child(text.clone())
            }));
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
            let plot_card = |plot, label| {
                let thumbnail = self.guided_plot_thumbnail(step, plot, &table_name, p, cx);
                plot_cell(thumbnail, || plot_button(plot, label))
            };
            let mut plots = guide_plot_grid().child(plot_card(QuickPlot::Volcano, "Volcano"));
            if table.mean.as_ref().and_then(Known::usable).is_some() {
                plots = plots.child(plot_card(QuickPlot::Ma, "MA plot"));
            }
            plots = plots.child(plot_card(QuickPlot::ResultsHeatmap, "Heatmap"));
            let visuals = v_flex()
                .gap(px(look::GAP_6))
                .children(counts.map(|counts| result_tiles(counts, "In all", p)))
                .child(plots)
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
                ));
            body = body
                .child(div().text_color(p.muted).child(subtitle))
                .child(visuals);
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
            body = body.children(
                step.sentence
                    .as_ref()
                    .map(|text| div().max_w(px(look::GUIDE_PROSE)).child(text.clone())),
            );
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
                        let plots = pathway_choices::result_plots(settings.choices.method)
                            .iter()
                            .map(|&plot| {
                                let thumbnail =
                                    self.guided_plot_thumbnail(step, plot, &settings.object, p, cx);
                                plot_cell(thumbnail, || {
                                    let settings = settings.clone();
                                    Button::new(format!("pathways-plot-{ix}-{plot:?}"))
                                        .small()
                                        .label(pathway_choices::plot_button(plot))
                                        .disabled(busy)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.quick_draw_enrichment(plot, &settings, cx);
                                            this.guide_show_plots(cx);
                                        }))
                                })
                            });
                        d.child(guide_plot_grid().children(plots))
                    })
                    .children(tables),
            );
        }
        body
    }
}
