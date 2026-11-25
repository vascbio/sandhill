//! The single-cell Guide's step bodies: the samples, the quality check,
//! clusters, markers, names, Compare conditions and Pathways
//! (`app/src/view/quick/single_cell.rs` and its `compare.rs` and
//! `pathways.rs`). They use the bulk Guide's rows, tiles and checks.

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedOutcome, GuidedStep, GuidedStepId, QuickDeMethod, QuickRequest, ScCutoffs, ScEnrichMethod,
};

use super::compare::{self, CompareEditor, SHARES, SHARES_FILE, SUMMARY, SUMMARY_FILE};
use super::pathways::{DATABASES, RERUN_COMPARE, results, source};
use super::{
    QualitySample, analysis, clusters, input_names, organism, quality_samples, read_samples,
    ready_before,
};
use crate::look;
use crate::quick::guided::view::{
    Shown, bold, column, number_tile, result_table, result_tiles, row, sample_checks, step_figures,
    t,
};
use crate::quick::guided::{DirectionalCounts, comparison_label, count, cutoffs_text, finished};
use crate::quick::view::{
    GUIDE_FORM_FIELD, GUIDE_NUMBER_FIELD, field, gp, line, pill, small_button,
};
use crate::welcome::widgets::{self, Kind};
use crate::workbench::Workbench;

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

fn quality_row(metric: &str, removed: String, cutoff: String) -> View {
    let p = gp();
    view()
        .flex_row()
        .gap(px(look::GAP_4))
        .child(t(metric.to_owned()).flex_1().min_w(px(0.0)))
        .child(line(removed, p.muted).flex_1().min_w(px(0.0)).text_right())
        .child(line(cutoff, p.muted).flex_1().min_w(px(0.0)).text_right())
}

fn above_cutoff(count_above: Option<u64>, cutoff: Option<f64>) -> String {
    match (count_above, cutoff) {
        (Some(n), Some(pct)) => format!("{} above {pct}%", count(n)),
        _ => String::new(),
    }
}

fn quality_table(row: QualitySample, doublets_checked: bool) -> View {
    let mito = row
        .max_mito
        .map(|_| count(row.high_mito))
        .unwrap_or_else(|| "Not measured".into());
    view()
        .gap(px(look::GAP_2))
        .child(bold(format!(
            "{} · {} of {} cells kept",
            row.sample,
            count(row.kept),
            count(row.cells)
        )))
        .child(quality_row("Reason", "Removed".into(), "Cutoff".into()))
        .child(quality_row(
            "Few genes",
            count(row.low_genes),
            displayed_cutoff(row.min_genes, ""),
        ))
        .children(row.high_genes.map(|n| {
            quality_row(
                "Too many genes",
                count(n),
                displayed_cutoff(row.max_genes, ""),
            )
        }))
        .child(quality_row(
            "Few counts",
            count(row.low_counts),
            displayed_cutoff(row.min_counts, ""),
        ))
        .children(row.high_counts.map(|n| {
            quality_row(
                "Too many counts",
                count(n),
                displayed_cutoff(row.max_counts, ""),
            )
        }))
        .child(quality_row(
            "High % mito.",
            mito,
            displayed_cutoff(row.max_mito, "%"),
        ))
        .child(quality_row(
            "Doublets",
            if doublets_checked {
                row.doublets.map_or_else(|| "Not measured".into(), count)
            } else {
                "Not checked".into()
            },
            if doublets_checked { "scDblFinder" } else { "" }.into(),
        ))
        .child(quality_row(
            "Read share",
            "Median".into(),
            "Cells above cutoff".into(),
        ))
        .child(quality_row(
            "% hemoglobin",
            displayed_cutoff(row.median_hb, "%"),
            above_cutoff(row.high_hb, row.max_hb),
        ))
        .child(quality_row(
            "% ribosomal",
            displayed_cutoff(row.median_ribo, "%"),
            above_cutoff(row.high_ribo, row.max_ribo),
        ))
}

/// A labelled number field; `changed` runs as it is typed in.
fn number_field(
    label: &'static str,
    value: Signal<String>,
    disabled: bool,
    changed: impl Fn() + 'static,
) -> View {
    let input = field(value, "")
        .w(px(GUIDE_NUMBER_FIELD))
        .flex_shrink_0()
        .on_change(move |s: &str| {
            value.set(s.to_string());
            changed();
        });
    row().child(t(label)).child(if disabled {
        view().opacity(0.5).disabled(true).child(input)
    } else {
        view().child(input)
    })
}

fn switch(label: &'static str, on: bool, busy: bool, change: impl Fn(bool) + 'static) -> View {
    let s = widgets::switch(on, !busy, label, change);
    row().child(t(label)).child(s)
}

/// A table a step saved, opened in the data explorer (loaded first when
/// the project reopened).
pub fn table_button(wb: &Workbench, label: &str, table: String, file: String, busy: bool) -> View {
    let wb = wb.clone();
    small_button(label, Kind::Plain, !busy, move || {
        wb.sc_open_result_table(table.clone(), file.clone())
    })
}

/// Your samples of a single-cell analysis: Read Samples, then the checks,
/// each sample's cells and genes, and the organism the gene names show.
pub fn samples(s: &Shown, step: &GuidedStep, busy: bool) -> View {
    let p = gp();
    let read = read_samples(step);
    let mut body = column();
    if let Some(problem) = &s.sc.sheet_error {
        body = body.child(line(problem.clone(), p.warn));
    }
    if read.is_empty() {
        return if s.q.not_ready {
            body.child(line("Set up R to read the Cell Ranger samples.", p.muted))
        } else if busy || s.sc.sheet_loading {
            body.child(line("Reading the Cell Ranger samples...", p.muted))
        } else {
            let wb = s.wb.clone();
            body.child(
                row().child(
                    small_button("Read Samples", Kind::Primary, true, move || wb.sc_read())
                        .test_id("sc-read-samples"),
                ),
            )
        };
    }
    let checks = s.wb.sc_sample_checks();
    if !checks.is_empty() {
        body = body.child(sample_checks(&checks));
    }
    // Your samples' port (`quick::samples`) draws today's table of samples
    // and conditions here; until then each sample's cells and genes.
    let conditions = super::sample_condition_factor(crate::quick::factors(&s.q.card)).cloned();
    let mut list = view().gap(px(look::GAP_2)).test_id("sc-samples");
    for r in &read {
        let condition = conditions.as_ref().and_then(|f| {
            f.assignments
                .iter()
                .find(|(sample, _)| *sample == r.sample)
                .map(|(_, l)| l.clone())
        });
        list = list.child(
            row()
                .child(t(r.sample.clone()).w(px(160.0)))
                .child(line(
                    format!("{} cells · {} genes", count(r.cells), count(r.genes)),
                    p.muted,
                ))
                .children(condition.map(|c| line(c, p.text))),
        );
    }
    body.child(list)
        .child(line(organism(step, &read, &s.q.card), p.muted))
}

/// Why Pathways can't run yet, if it can't.
pub fn pathways_problem(s: &Shown) -> Option<&'static str> {
    let source = match source(&s.analysis, &s.q.card) {
        Ok(source) => source,
        Err(reason) => return Some(reason),
    };
    let form = s.sc.pathways.as_ref()?;
    source.blocked(form.method, &form.db).or_else(|| {
        form.value().is_none().then_some("Choose an adjusted p above 0 and at most 1, and whole gene set sizes from 1 with the smallest no larger than the largest.")
    })
}

/// A single-cell step after the samples.
pub fn step(s: &Shown, step: &GuidedStep, busy: bool) -> View {
    let p = gp();
    let q = &s.q;
    let Some(analysis) = analysis(q) else {
        return view();
    };
    let mut body = column();
    if !ready_before(analysis, step.id) {
        return body.child(line("Finish the earlier steps first.", p.muted));
    }
    let Some(form) = s.sc.form.clone() else {
        return body;
    };
    let wb = s.wb.clone();
    let several = input_names(q).nth(1).is_some();
    let ran = finished(step.status);
    match step.id {
        GuidedStepId::Quality => {
            body = body.child(t(cutoff_text(form.cutoffs)));
            if let Some(fields) = &form.cutoff_fields {
                let (doublets, hb, cancel, apply) =
                    (wb.clone(), wb.clone(), wb.clone(), wb.clone());
                let valid = fields.value().is_some();
                body = body
                    .child(number_field(
                        "Deviations below the median",
                        fields.lower_mads,
                        busy,
                        || {},
                    ))
                    .child(number_field(
                        "Deviations above the median",
                        fields.upper_mads,
                        busy,
                        || {},
                    ))
                    .child(number_field(
                        "Most % mitochondrial",
                        fields.max_mito,
                        busy,
                        || {},
                    ))
                    .child(switch(
                        "Remove doublets",
                        fields.doublets,
                        busy,
                        move |on| doublets.sc_change_cutoff_switch(|f| f.doublets = on),
                    ))
                    .child(switch(
                        "Remove red blood cells",
                        fields.remove_hb,
                        busy,
                        move |on| hb.sc_change_cutoff_switch(|f| f.remove_hb = on),
                    ))
                    .child(number_field(
                        "Most % hemoglobin",
                        fields.max_hb,
                        busy,
                        || {},
                    ))
                    .child(number_field(
                        "Most % ribosomal",
                        fields.max_ribo,
                        busy,
                        || {},
                    ))
                    .child(line(
                        "Leave % ribosomal empty to show it without filtering.",
                        p.muted,
                    ))
                    .child(number_field("Fewest genes", fields.min_genes, busy, || {}))
                    .child(number_field(
                        "Fewest counts",
                        fields.min_counts,
                        busy,
                        || {},
                    ))
                    .child(
                        row()
                            .child(small_button("Cancel", Kind::Plain, true, move || {
                                cancel.sc_close_cutoffs(false)
                            }))
                            .child(
                                small_button(
                                    "Apply Cutoffs",
                                    Kind::Primary,
                                    !busy && valid,
                                    move || apply.sc_close_cutoffs(true),
                                )
                                .test_id("sc-cutoffs-apply"),
                            ),
                    );
            }
        }
        GuidedStepId::Clusters if !ran || q.guide_choices == Some(step.id) => {
            let (dims, res, harmony) = (wb.clone(), wb.clone(), wb.clone());
            body = body
                .child(number_field("PCA dimensions", form.dims, busy, move || {
                    dims.sc_cluster_settings_changed()
                }))
                .child(line(
                    "More dimensions keep finer differences; fewer keep the strongest.",
                    p.muted,
                ))
                .child(number_field("Resolution", form.resolution, busy, move || {
                    res.sc_cluster_settings_changed()
                }))
                .child(line(
                    "Higher resolution makes more, smaller clusters; lower makes fewer, larger ones.",
                    p.muted,
                ));
            if several {
                body = body
                    .child(widgets::enabled(
                        widgets::checkbox(
                            form.integrate,
                            "Correct for Sample Differences",
                            move |on| harmony.sc_set_integration(on),
                        ),
                        !busy,
                    ))
                    .child(line(
                        "Uses Harmony to join samples before clustering.",
                        p.muted,
                    ));
            }
        }
        GuidedStepId::Clusters => {}
        GuidedStepId::Markers => {
            body = body.child(line(
                "Markers describe clusters; they aren't evidence that a condition changed a gene.",
                p.muted,
            ));
        }
        GuidedStepId::Names if !ran || q.guide_choices == Some(step.id) => {
            let clusters = clusters(analysis);
            for c in &clusters {
                let Some(name) = s.sc.names.get(&c.cluster) else {
                    continue;
                };
                let markers = if c.genes.is_empty() {
                    "No top markers".into()
                } else {
                    c.genes.join(", ")
                };
                let input = field(name.input, "Unknown")
                    .w(px(GUIDE_FORM_FIELD))
                    .test_id(&format!("sc-name-{}", c.cluster));
                let mut r = view()
                    .gap(px(look::GAP_4))
                    .child(t(format!(
                        "Cluster {} · {} cells · {markers}",
                        c.cluster,
                        count(c.cells)
                    )))
                    .child(if busy {
                        view().opacity(0.5).disabled(true).child(input)
                    } else {
                        view().child(input)
                    });
                if let Some(suggestion) = s.sc.suggestions.get(&c.cluster) {
                    let (use_wb, cluster) = (wb.clone(), c.cluster.clone());
                    r = r.child(
                        row()
                            .gap(px(look::GAP_4))
                            .child(line(
                                format!(
                                    "AI suggests {}, from {}",
                                    suggestion.name,
                                    suggestion.markers.join(", ")
                                ),
                                p.muted,
                            ))
                            .child(small_button("Use", Kind::Plain, !busy, move || {
                                use_wb.sc_use_suggestion(&cluster)
                            })),
                    );
                }
                body = body.child(r);
            }
            if q.ai_ready {
                let ask = wb.clone();
                body = body.child(row().child(small_button(
                    "Suggest Names with AI",
                    Kind::Plain,
                    !busy && !clusters.is_empty(),
                    move || ask.sc_ask_for_names(),
                )));
            }
        }
        GuidedStepId::Names => {}
        GuidedStepId::Compare => return compare_body(s, step, busy),
        GuidedStepId::Pathways => return pathways_body(s, step, busy),
        _ => {}
    }
    if ran {
        let mut tiles = row().gap(px(look::GAP_6));
        let mut quality = None;
        match step.id {
            GuidedStepId::Quality => {
                let samples = quality_samples(step);
                let (cells, kept) = samples.iter().fold((0, 0), |(cells, kept), row| {
                    (cells + row.cells, kept + row.kept)
                });
                tiles = tiles
                    .child(number_tile("Cells read", cells, p.text))
                    .child(number_tile("Cells kept", kept, p.ok))
                    .child(number_tile(
                        "Cells removed",
                        cells.saturating_sub(kept),
                        p.text,
                    ));
                quality = Some(samples);
            }
            GuidedStepId::Clusters => {
                if let Some(clusters) = step.facts["clusters"].as_array() {
                    let cells: u64 = clusters
                        .iter()
                        .filter_map(|row| row["cells"].as_u64())
                        .sum();
                    tiles = tiles
                        .child(number_tile("Clusters", clusters.len() as u64, p.text))
                        .child(number_tile("Cells", cells, p.text));
                }
            }
            GuidedStepId::Markers => {
                if let Some(table) = q.tables.iter().find(|t| step.outputs.contains(&t.file)) {
                    tiles = tiles.child(number_tile("Marker rows", table.rows, p.text));
                }
            }
            _ => {}
        }
        body = body
            .child(tiles)
            .children(step.sentence.clone().map(|text| t(text).max_w(px(480.0))))
            .children(step_figures(s, step, true));
        for file in step.outputs.iter().filter(|file| file.ends_with(".csv")) {
            let known = q.card.tables.iter().find(|table| &table.file == file);
            let Some(name) = known
                .map(|table| table.name.as_str())
                .or_else(|| sandhill_proto::quick_table_stem(file))
            else {
                continue;
            };
            let label = if step.id == GuidedStepId::Markers {
                "Marker genes"
            } else {
                "Cluster names"
            };
            body = body.child(result_table(
                label,
                table_button(&wb, "Open Table", name.into(), file.clone(), busy),
            ));
        }
        if let Some(samples) = quality {
            let doublets_checked = matches!(
                step.requests.last(),
                Some(QuickRequest::ScQuality { cutoffs, .. }) if cutoffs.doublets
            );
            for r in samples {
                body = body.child(quality_table(r, doublets_checked));
            }
            body = body.child(line(
                "A cell can be counted under more than one reason.",
                p.muted,
            ));
        }
        for check in &step.checks {
            if step.id == GuidedStepId::Clusters
                && several
                && !form.integrate
                && check.outcome == GuidedOutcome::Warning
                && check.text.contains("Correct for Sample Differences")
            {
                let fix = wb.clone();
                body = body.child(row().child(small_button(
                    "Correct for Sample Differences",
                    Kind::Plain,
                    !busy && form.cluster_settings().is_some(),
                    move || {
                        fix.sc_set_integration(true);
                        fix.sc_run_clusters();
                    },
                )));
            }
        }
    }
    body
}

fn compare_editor(
    wb: &Workbench,
    q: &crate::quick::Quick,
    editor: &CompareEditor,
    busy: bool,
) -> View {
    let _ = q;
    let settings = editor.settings;
    let mut methods = row().gap(px(look::GAP_4));
    for method in [
        QuickDeMethod::Deseq2,
        QuickDeMethod::Edger,
        QuickDeMethod::Limma,
    ] {
        let pick = wb.clone();
        methods = methods.child(pill(method.label(), settings.method == method, move || {
            if !busy {
                pick.sc_change_compare_choice(|s| s.method = method)
            }
        }));
    }
    let (cancel, apply) = (wb.clone(), wb.clone());
    let valid = editor.value().is_some();
    column()
        .child(methods)
        .child(
            row()
                .gap(px(look::GAP_4))
                .child(t("Adjusted p below"))
                .child(field(editor.padj, "").w(px(GUIDE_NUMBER_FIELD)))
                .child(t("|log2 fold change| above"))
                .child(field(editor.lfc, "").w(px(GUIDE_NUMBER_FIELD))),
        )
        .child(number_field(
            "Fewest cells of a cell type in a sample",
            editor.min_cells,
            busy,
            || {},
        ))
        .child(
            row()
                .child(small_button("Cancel", Kind::Plain, !busy, move || {
                    cancel.sc_close_compare_choices(false)
                }))
                .child(small_button(
                    "Apply",
                    Kind::Primary,
                    !busy && valid,
                    move || apply.sc_close_compare_choices(true),
                )),
        )
}

fn compare_body(s: &Shown, step: &GuidedStep, busy: bool) -> View {
    let p = gp();
    let q = &s.q;
    let wb = &s.wb;
    let mut body = column();
    let Some(design) = compare::design(q) else {
        return body;
    };
    let description = match design.description() {
        Ok(description) => description,
        Err(reason) => return body.child(line(reason, p.muted)),
    };
    let Some(form) = s.sc.compare.clone() else {
        return body;
    };
    let ran = finished(step.status);
    let shares_only = design.shares_only();
    body = body.child(t(description).max_w(px(480.0)));
    if !ran && let Some(reason) = &shares_only {
        body = body.child(line(reason.clone(), p.warn));
    }
    if shares_only.is_none() {
        body = body.child(t(cutoffs_text(form.settings.cutoffs, false)));
        body = match &form.editor {
            Some(editor) => body.child(compare_editor(wb, q, editor, busy)),
            None => body.child(line(
                format!(
                    "{}; at least {} cells of a cell type in each sample used.",
                    form.settings.method.label(),
                    form.settings.min_cells,
                ),
                p.muted,
            )),
        };
    }
    if !ran {
        return body;
    }
    body = body
        .children(step.sentence.clone().map(|text| t(text).max_w(px(480.0))))
        .children(step_figures(s, step, true));
    if step.outputs.iter().any(|file| file == SUMMARY_FILE) {
        body = body.child(result_table(
            "Comparison summary",
            table_button(wb, "Open Table", SUMMARY.into(), SUMMARY_FILE.into(), busy),
        ));
    }
    for cell_type in compare::cell_types(step) {
        let mut group = view().gap(px(look::GAP_4)).child(bold(cell_type.cell_type));
        if cell_type.compared {
            for c in cell_type.comparisons {
                group = group.child(
                    view()
                        .gap(px(look::GAP_4))
                        .child(line(comparison_label(&c.pair), p.muted))
                        .child(result_tiles(
                            DirectionalCounts::pair(c.up, c.down),
                            "In all",
                        ))
                        .child(result_table(
                            "Changed genes",
                            table_button(wb, "Open Table", c.table, c.file, busy),
                        )),
                );
            }
        } else {
            group = group.child(line(
                cell_type.reason.unwrap_or_else(|| "Not compared.".into()),
                p.muted,
            ));
        }
        body = body.child(group);
    }
    let shares = compare::share_changes(step);
    if !shares.is_empty() {
        let mut results = view()
            .gap(px(look::GAP_4))
            .child(bold("Changes in cell type shares"))
            .child(line(
                "propeller tests whether each cell type's share changed between conditions, using the samples as replicates.",
                p.muted,
            ));
        for r in shares {
            let ratio = r
                .log2_ratio
                .map_or_else(|| "not available".into(), |n| format!("{n:+.2}"));
            let padj = r
                .padj
                .map_or_else(|| "not available".into(), |n| format!("{n:.3e}"));
            results = results.child(
                view()
                    .child(t(format!("{}: {}", r.cell_type, comparison_label(&r.pair))))
                    .child(line(
                        format!("Log2 ratio {ratio} · Adjusted p {padj}"),
                        p.muted,
                    )),
            );
        }
        if step.outputs.iter().any(|file| file == SHARES_FILE) {
            results = results.child(result_table(
                "Changes in cell type shares",
                table_button(wb, "Open Table", SHARES.into(), SHARES_FILE.into(), busy),
            ));
        }
        body = body.child(results);
    }
    body
}

fn pathways_body(s: &Shown, step: &GuidedStep, busy: bool) -> View {
    let p = gp();
    let q = &s.q;
    let wb = &s.wb;
    let mut body = column();
    let source = match source(&s.analysis, &q.card) {
        Ok(source) => source,
        Err(reason) => {
            body = body.child(line(reason, p.muted));
            if reason == RERUN_COMPARE {
                let open = wb.clone();
                body = body.child(row().child(small_button(
                    "Open Compare Conditions",
                    Kind::Plain,
                    !busy,
                    move || open.guided_open(GuidedStepId::Compare),
                )));
            }
            return body;
        }
    };
    let Some(form) = s.sc.pathways.clone() else {
        return body;
    };
    let ran = finished(step.status);
    if q.guide_choices == Some(GuidedStepId::Pathways) {
        let mut methods = row().gap(px(look::GAP_4));
        for (method, label) in [
            (ScEnrichMethod::Ora, "Over-representation"),
            (ScEnrichMethod::Gsea, "GSEA"),
        ] {
            let pick = wb.clone();
            methods = methods.child(pill(label, form.method == method, move || {
                if !busy {
                    pick.sc_change_pathways(|f| f.method = method)
                }
            }));
        }
        let mut dbs = row().gap(px(look::GAP_4));
        for (db, label) in DATABASES {
            let pick = wb.clone();
            let usable = !busy && !(db == "TRRUST" && source.organism != "human");
            let chip = pill(label, form.db == db, move || {
                if usable {
                    pick.sc_change_pathways(|f| f.db = db.into())
                }
            });
            dbs = dbs.child(if usable { chip } else { chip.opacity(0.5) });
        }
        let can_simplify = form.can_simplify();
        let changed = || {
            let wb = wb.clone();
            move || wb.sc_pathways_choice_changed()
        };
        let simplify = wb.clone();
        body = body
            .child(bold("Method"))
            .child(methods)
            .child(line(
                match form.method {
                    ScEnrichMethod::Ora => {
                        "Looks for gene sets among the changed genes, higher and lower apart."
                    }
                    ScEnrichMethod::Gsea => {
                        "Ranks all tested genes to find sets nearer the higher or lower end."
                    }
                },
                p.muted,
            ))
            .child(bold("Gene sets"))
            .child(dbs)
            .child(number_field(
                "Term adjusted p below",
                form.term_padj,
                busy,
                changed(),
            ))
            .child(number_field(
                "Smallest gene set",
                form.min_size,
                busy,
                changed(),
            ))
            .child(number_field(
                "Largest gene set",
                form.max_size,
                busy,
                changed(),
            ))
            .child(widgets::enabled(
                widgets::checkbox(
                    can_simplify && form.simplify,
                    "Merge similar GO terms",
                    move |yes| simplify.sc_change_pathways(|f| f.simplify = yes),
                ),
                !busy && can_simplify,
            ));
    }
    if ran {
        body = body.children(step.sentence.clone().map(|text| t(text).max_w(px(480.0))));
        let results = results(step);
        let had_plots = results.iter().any(|r| !r.tables.is_empty());
        body = body.children(step_figures(s, step, had_plots));
        for r in results {
            let mut group = view()
                .gap(px(look::GAP_4))
                .child(bold(r.cell_type))
                .child(line(comparison_label(&r.pair), p.muted))
                .child(result_tiles(
                    DirectionalCounts::pair(r.up, r.down),
                    "Term hits",
                ));
            for table in r.tables {
                let label = match table.direction.as_str() {
                    "up" => "Higher terms",
                    "down" => "Lower terms",
                    _ => "Gene sets",
                };
                group = group.child(result_table(
                    label,
                    table_button(wb, "Open Table", table.table, table.file, busy),
                ));
            }
            body = body.child(group);
        }
    }
    body
}
