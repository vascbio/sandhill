//! The single-cell Guide uses the same rows, inputs and checks as the bulk Guide.

use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::InputState;
use gpui_kit::component::switch::Switch;
use sandhill_proto::{GuidedOutcome, GuidedStatus, GuidedStep, GuidedStepId, ScCutoffs};

use super::guided::check_line;
use super::*;
use crate::quick::{Quick, samples, single_cell as sc};

mod compare;
mod pathways;

fn count(n: u64) -> String {
    let mut text = n.to_string();
    let mut i = text.len();
    while i > 3 {
        i -= 3;
        text.insert(i, ',');
    }
    text
}

fn cutoff_text(cutoffs: ScCutoffs) -> String {
    let doublets = if cutoffs.doublets {
        "doublets found with scDblFinder"
    } else {
        "doublets not checked"
    };
    let mut text = format!(
        "scop's rules: outliers {} deviations below or {} above each sample's median counts and genes; more than {}% mitochondrial; {doublets}.",
        cutoffs.lower_mads, cutoffs.upper_mads, cutoffs.max_mito,
    );
    if cutoffs.remove_hb {
        text.push_str(&format!(
            " Cells above {}% hemoglobin removed (red blood cells).",
            cutoffs.max_hb
        ));
    }
    if let Some(n) = cutoffs.max_ribo {
        text.push_str(&format!(" Cells above {n}% ribosomal removed."));
    }
    let mut overrides = Vec::new();
    if let Some(n) = cutoffs.min_genes {
        overrides.push(format!("minimum {n} genes"));
    }
    if let Some(n) = cutoffs.min_counts {
        overrides.push(format!("minimum {n} counts"));
    }
    if !overrides.is_empty() {
        text.push_str(&format!(" Also: {}.", overrides.join(", ")));
    }
    text
}

fn displayed_cutoff(value: Option<f64>, suffix: &str) -> String {
    match value {
        Some(n) if n > 0.0 && n < 0.01 => format!("<0.01{suffix}"),
        Some(n) => {
            format!("{n:.2}")
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
                + suffix
        }
        None => "Not measured".into(),
    }
}

fn quality_row(metric: &str, removed: String, cutoff: String, p: &Palette) -> Div {
    h_flex()
        .gap(px(look::GAP_4))
        .child(div().flex_1().min_w_0().child(metric.to_owned()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_right()
                .text_color(p.muted)
                .child(removed),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_right()
                .text_color(p.muted)
                .child(cutoff),
        )
}

fn above_cutoff(count_above: Option<u64>, cutoff: Option<f64>) -> String {
    match (count_above, cutoff) {
        (Some(n), Some(pct)) => format!("{} above {pct}%", count(n)),
        _ => String::new(),
    }
}

fn quality_table(row: sc::QualitySample, doublets_checked: bool, p: &Palette) -> Div {
    let mito = row
        .max_mito
        .map(|_| count(row.high_mito))
        .unwrap_or_else(|| "Not measured".into());
    v_flex()
        .gap(px(look::GAP_2))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(format!(
            "{} · {} of {} cells kept",
            row.sample,
            count(row.kept),
            count(row.cells)
        )))
        .child(quality_row("Reason", "Removed".into(), "Cutoff".into(), p))
        .child(quality_row(
            "Few genes",
            count(row.low_genes),
            displayed_cutoff(row.min_genes, ""),
            p,
        ))
        .children(row.high_genes.map(|n| {
            quality_row(
                "Too many genes",
                count(n),
                displayed_cutoff(row.max_genes, ""),
                p,
            )
        }))
        .child(quality_row(
            "Few counts",
            count(row.low_counts),
            displayed_cutoff(row.min_counts, ""),
            p,
        ))
        .children(row.high_counts.map(|n| {
            quality_row(
                "Too many counts",
                count(n),
                displayed_cutoff(row.max_counts, ""),
                p,
            )
        }))
        .child(quality_row(
            "High % mito.",
            mito,
            displayed_cutoff(row.max_mito, "%"),
            p,
        ))
        .child(quality_row(
            "Doublets",
            if doublets_checked {
                row.doublets.map_or_else(|| "Not measured".into(), count)
            } else {
                "Not checked".into()
            },
            if doublets_checked { "scDblFinder" } else { "" }.into(),
            p,
        ))
        .child(quality_row(
            "Read share",
            "Median".into(),
            "Cells above cutoff".into(),
            p,
        ))
        .child(quality_row(
            "% hemoglobin",
            displayed_cutoff(row.median_hb, "%"),
            above_cutoff(row.high_hb, row.max_hb),
            p,
        ))
        .child(quality_row(
            "% ribosomal",
            displayed_cutoff(row.median_ribo, "%"),
            above_cutoff(row.high_ribo, row.max_ribo),
            p,
        ))
}

fn number_field(label: &'static str, input: &Entity<InputState>, disabled: bool) -> Div {
    h_flex()
        .gap(px(look::GAP_8))
        .child(div().flex_1().min_w_0().child(label))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(Input::new(input).small().disabled(disabled)),
        )
}

impl Workbench {
    pub(super) fn render_sc_step(
        &self,
        q: &Quick,
        step: &GuidedStep,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(analysis) = sc::analysis(q) else {
            return div();
        };
        let mut body = v_flex().gap(px(look::GAP_6));
        if !sc::ready_before(analysis, step.id) {
            return body.child(
                div()
                    .text_color(p.muted)
                    .child("Finish the earlier steps first."),
            );
        }
        let Some(form) = &q.sc.form else { return body };
        let several = sc::input_names(q).nth(1).is_some();
        match step.id {
            GuidedStepId::Samples => {
                let read = sc::read_samples(step);
                if read.is_empty() {
                    return if q.not_ready {
                        body.child(
                            div()
                                .text_color(p.muted)
                                .child("Set up R to read the Cell Ranger samples."),
                        )
                    } else if busy || q.sc.sheet_loading {
                        body.child(
                            div()
                                .text_color(p.muted)
                                .child("Reading the Cell Ranger samples…"),
                        )
                    } else {
                        body.child(
                            h_flex().child(
                                Button::new("sc-read-samples")
                                    .small()
                                    .primary()
                                    .label("Read Samples")
                                    .on_click(cx.listener(|this, _, _, cx| this.sc_read(cx))),
                            ),
                        )
                    };
                }
                let checks = self.sc_sample_checks();
                let blocked =
                    checks.is_empty() || checks.iter().any(|c| c.outcome == GuidedOutcome::Fail);
                let waiting = busy || q.sc.sheet_loading;
                body = body
                    .child(samples::summary(
                        q,
                        read.iter().map(|row| row.sample.as_str()),
                    ))
                    .child(h_flex().child(self.guided_samples_table_button(waiting, cx)))
                    .child(self.render_guided_samples(
                        read.iter().map(|row| {
                            (
                                row.sample.as_str(),
                                format!(
                                    "{}: {} cells, {} genes",
                                    row.sample,
                                    count(row.cells),
                                    count(row.genes)
                                ),
                            )
                        }),
                        !blocked && !waiting,
                        cx,
                    ))
                    .child(div().text_color(p.muted).child(sc::organism(step, &read)));
                body = body.children(
                    q.sc.sheet_error
                        .iter()
                        .map(|problem| div().text_color(p.warn).child(problem.clone())),
                );
                return body
                    .children(checks.iter().map(|check| check_line(check, p)))
                    .child(
                        h_flex().child(
                            Button::new("sc-samples-continue")
                                .small()
                                .primary()
                                .label("Continue")
                                .disabled(blocked || waiting)
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.sc_continue_samples(cx)),
                                ),
                        ),
                    );
            }
            GuidedStepId::Quality => {
                body = body.child(cutoff_text(form.cutoffs));
                if let Some(fields) = &form.cutoff_fields {
                    body = body
                        .child(number_field(
                            "Deviations below the median",
                            &fields.lower_mads,
                            busy,
                        ))
                        .child(number_field(
                            "Deviations above the median",
                            &fields.upper_mads,
                            busy,
                        ))
                        .child(number_field("Most % mitochondrial", &fields.max_mito, busy))
                        .child(
                            h_flex()
                                .gap(px(look::GAP_8))
                                .child("Remove doublets")
                                .child(
                                    Switch::new("sc-remove-doublets")
                                        .small()
                                        .color(p.accent)
                                        .accessibility_label("Remove doublets")
                                        .checked(fields.doublets)
                                        .disabled(busy)
                                        .on_change(cx.listener(|this, enabled: &bool, _, cx| {
                                            this.sc_change_cutoff_switch(
                                                |fields| fields.doublets = *enabled,
                                                cx,
                                            );
                                        })),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(look::GAP_8))
                                .child("Remove red blood cells")
                                .child(
                                    Switch::new("sc-remove-red-blood-cells")
                                        .small()
                                        .color(p.accent)
                                        .accessibility_label("Remove red blood cells")
                                        .checked(fields.remove_hb)
                                        .disabled(busy)
                                        .on_change(cx.listener(|this, enabled: &bool, _, cx| {
                                            this.sc_change_cutoff_switch(
                                                |fields| fields.remove_hb = *enabled,
                                                cx,
                                            );
                                        })),
                                ),
                        )
                        .child(number_field("Most % hemoglobin", &fields.max_hb, busy))
                        .child(number_field("Most % ribosomal", &fields.max_ribo, busy))
                        .child(
                            div()
                                .text_color(p.muted)
                                .child("Leave % ribosomal empty to show it without filtering."),
                        )
                        .child(number_field("Fewest genes", &fields.min_genes, busy))
                        .child(number_field("Fewest counts", &fields.min_counts, busy))
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap(px(look::GAP_8))
                                .child(
                                    Button::new("sc-cutoffs-cancel")
                                        .small()
                                        .label("Cancel")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.sc_close_cutoffs(false, cx)
                                        })),
                                )
                                .child(
                                    Button::new("sc-cutoffs-apply")
                                        .small()
                                        .primary()
                                        .label("Apply Cutoffs")
                                        .disabled(busy || fields.value(cx).is_none())
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.sc_close_cutoffs(true, cx)
                                        })),
                                ),
                        );
                } else {
                    body = body.child(
                        h_flex()
                            .flex_wrap()
                            .gap(px(look::GAP_8))
                            .child(
                                Button::new("sc-quality-cutoffs")
                                    .small()
                                    .label("Change Cutoffs…")
                                    .disabled(busy)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.sc_open_cutoffs(window, cx)
                                    })),
                            )
                            .child(
                                Button::new("sc-quality-run")
                                    .small()
                                    .primary()
                                    .label("Run the Quality Check")
                                    .disabled(busy)
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.sc_run_quality(cx)),
                                    ),
                            ),
                    );
                }
            }
            GuidedStepId::Clusters => {
                body = body
                    .child(number_field("PCA dimensions", &form.dims, busy))
                    .child(div().text_color(p.muted).child("More dimensions keep finer differences; fewer keep the strongest."))
                    .child(number_field("Resolution", &form.resolution, busy))
                    .child(div().text_color(p.muted).child("Higher resolution makes more, smaller clusters; lower makes fewer, larger ones."));
                if several {
                    body = body
                        .child(
                            Checkbox::new("sc-cluster-harmony")
                                .label("Correct for Sample Differences")
                                .checked(form.integrate)
                                .disabled(busy)
                                .on_click(cx.listener(|this, enabled: &bool, _, cx| {
                                    this.sc_set_integration(*enabled, cx)
                                })),
                        )
                        .child(
                            div()
                                .text_color(p.muted)
                                .child("Uses Harmony to join samples before clustering."),
                        );
                }
                body = body.child(
                    h_flex().child(
                        Button::new("sc-cluster-run")
                            .small()
                            .primary()
                            .label("Find Clusters")
                            .disabled(busy || form.cluster_settings(cx).is_none())
                            .on_click(cx.listener(|this, _, _, cx| this.sc_run_clusters(cx))),
                    ),
                );
            }
            GuidedStepId::Markers => {
                body = body.child(div().text_color(p.muted).child(
                    "Markers describe clusters; they aren't evidence that a condition changed a gene."
                )).child(h_flex().child(Button::new("sc-marker-run").small().primary()
                    .label("Find Marker Genes").disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.sc_run_markers(cx)))));
            }
            GuidedStepId::Names => {
                let clusters = sc::clusters(analysis);
                body = body
                    .children(clusters.iter().enumerate().filter_map(|(ix, c)| {
                        let field = q.sc.names.get(&c.cluster)?;
                        let markers = if c.genes.is_empty() {
                            "No top markers".into()
                        } else {
                            c.genes.join(", ")
                        };
                        let mut row = v_flex()
                            .gap(px(look::GAP_4))
                            .child(div().child(format!(
                                "Cluster {} · {} cells · {markers}",
                                c.cluster,
                                count(c.cells)
                            )))
                            .child(Input::new(&field.input).small().disabled(busy));
                        if let Some(suggestion) = q.sc.suggestions.get(&c.cluster) {
                            let cluster = c.cluster.clone();
                            row = row.child(
                                h_flex()
                                    .flex_wrap()
                                    .gap(px(look::GAP_4))
                                    .child(div().text_color(p.muted).child(format!(
                                        "AI suggests {}, from {}",
                                        suggestion.name,
                                        suggestion.markers.join(", ")
                                    )))
                                    .child(
                                        Button::new(("sc-use-name", ix))
                                            .small()
                                            .label("Use")
                                            .disabled(busy)
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.sc_use_suggestion(&cluster, window, cx)
                                            })),
                                    ),
                            );
                        }
                        Some(row)
                    }))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(px(look::GAP_8))
                            .child(
                                Button::new("sc-save-names")
                                    .small()
                                    .primary()
                                    .label("Save Names")
                                    .disabled(busy || clusters.is_empty())
                                    .on_click(cx.listener(|this, _, _, cx| this.sc_run_names(cx))),
                            )
                            .children(q.ai_ready.then(|| {
                                Button::new("sc-ask-names")
                                    .small()
                                    .label("Suggest Names with AI")
                                    .disabled(busy || clusters.is_empty())
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.sc_ask_for_names(window, cx)
                                    }))
                            })),
                    );
            }
            GuidedStepId::Compare => return self.render_sc_compare(q, step, busy, p, cx),
            GuidedStepId::Pathways => return self.render_sc_pathways(analysis, step, busy, p, cx),
            _ => unreachable!("not a single-cell template step"),
        }
        if step.status != GuidedStatus::OutOfDate {
            body = body.children(step.sentence.clone());
            if step.id == GuidedStepId::Quality {
                let doublets_checked = matches!(
                    step.requests.last(),
                    Some(sandhill_proto::QuickRequest::ScQuality { cutoffs, .. }) if cutoffs.doublets
                );
                body = body.children(
                    sc::quality_samples(step)
                        .into_iter()
                        .map(|row| quality_table(row, doublets_checked, p)),
                );
                if !step.facts.is_null() {
                    body = body.child(
                        div()
                            .text_color(p.muted)
                            .child("A cell can be counted under more than one reason."),
                    );
                }
            }
            body = body.children(step.checks.iter().enumerate().map(|(ix, check)| {
                let line = check_line(check, p);
                if step.id == GuidedStepId::Clusters
                    && several
                    && !form.integrate
                    && check.outcome == GuidedOutcome::Warning
                    && check.text.contains("Correct for Sample Differences")
                {
                    v_flex().gap(px(look::GAP_4)).child(line).child(
                        h_flex().child(
                            Button::new(("sc-try-harmony", ix))
                                .small()
                                .label("Correct for Sample Differences")
                                .disabled(busy || form.cluster_settings(cx).is_none())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.sc_set_integration(true, cx);
                                    this.sc_run_clusters(cx);
                                })),
                        ),
                    )
                } else {
                    line
                }
            }));
        }
        body
    }
}
