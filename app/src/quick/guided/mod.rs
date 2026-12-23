//! A guided analysis made by Start an Analysis (Juanjose, 2026-11-21;
//! `docs/design/guided-analysis-plan.md`, section 3): its record
//! (`.sandhill/analysis.json`), the checks of its samples, and its steps,
//! run as Explore templates in the project's R session. Each step first
//! loads its input again from the files in `data/` and `results/`, so what
//! the user does in the Console never changes what a step works on. The
//! Guide draws it (`view`). Ported from `app/src/quick/guided.rs`.

pub mod ai;
mod ai_requests;
pub(crate) mod ai_work;
pub mod atac_steps;
pub(crate) mod bench_runs;
pub mod blots;
pub(crate) mod copying;
pub mod design;
pub mod figure_options;
pub mod images;
pub mod links;
pub mod qpcr;
pub mod reads;
pub mod run;
pub mod running;
pub mod signal_figures;
pub mod stopped;
pub mod view;

#[cfg(test)]
mod notes_column_tests;
#[cfg(test)]
mod running_tests;
#[cfg(test)]
mod samples_page_tests;
#[cfg(test)]
mod state_tests;
#[cfg(test)]
mod whole_tables;

use sandhill_proto::{
    GEO_SYMBOL_COLUMN, GuidedAnalysis, GuidedCheck, GuidedInputRole, GuidedKind, GuidedLeftOut,
    GuidedOutcome, GuidedStatus, GuidedStep, GuidedStepId, Known, QuickCardTable, QuickComparison,
    QuickCutoffs, QuickFactor, QuickLowExpression, QuickPlot, QuickRequest, QuickTableKind,
    QuickValues,
};

use super::pathways::enrich_runs;
use super::{Quick, replay_symbols_request, settings};

/// The GEO annotation kept beside the ready count table, when available.
pub fn geo_annotation(analysis: &GuidedAnalysis) -> Option<&str> {
    analysis
        .inputs
        .iter()
        .find(|i| i.role == GuidedInputRole::GeneAnnotation)
        .map(|i| i.file.as_str())
}

pub fn load_geo_counts_request(
    file: String,
    name: String,
    annotation: Option<&str>,
    first_load_organism: Option<&str>,
) -> QuickRequest {
    let fallback_organism = first_load_organism
        .filter(|o| annotation.is_none() && sandhill_proto::symbols_package(o).is_some());
    QuickRequest::LoadGeoCounts {
        file,
        annotation: annotation.map(str::to_owned),
        name,
        fallback_organism: fallback_organism.map(str::to_owned),
    }
}

fn counts_requests(
    table: &QuickCardTable,
    analysis: &GuidedAnalysis,
    organism: Option<&str>,
) -> Vec<QuickRequest> {
    let geo = analysis
        .downloaded_counts()
        .filter(|(input, _)| input.file == table.file);
    let annotation = geo.and_then(|_| geo_annotation(analysis));
    let load = if geo.is_some() {
        load_geo_counts_request(table.file.clone(), table.name.clone(), annotation, None)
    } else {
        QuickRequest::Load {
            file: table.file.clone(),
            sheet: table.sheet.clone(),
            name: table.name.clone(),
        }
    };
    let symbols = replay_symbols_request(
        table,
        organism,
        geo.and(analysis.geo_symbol_package.as_deref()),
        |label| {
            label == GEO_SYMBOL_COLUMN
                && (annotation.is_some()
                    || geo
                        .and_then(|(_, download)| download.authors.as_ref())
                        .is_some_and(|authors| authors.gene_symbols))
        },
    );
    std::iter::once(load).chain(symbols).collect()
}

pub fn step(analysis: &GuidedAnalysis, id: GuidedStepId) -> Option<&GuidedStep> {
    analysis.steps.iter().find(|s| s.id == id)
}

pub fn step_mut(analysis: &mut GuidedAnalysis, id: GuidedStepId) -> Option<&mut GuidedStep> {
    analysis.steps.iter_mut().find(|s| s.id == id)
}

/// Done, with or without a warning.
pub fn finished(status: GuidedStatus) -> bool {
    matches!(status, GuidedStatus::Done | GuidedStatus::Warning)
}

#[derive(Clone, Copy)]
pub struct DirectionalCounts {
    pub up: u64,
    pub down: u64,
    pub total: u64,
}

impl DirectionalCounts {
    pub fn pair(up: u64, down: u64) -> Self {
        Self {
            up,
            down,
            total: up + down,
        }
    }
}

fn number(row: &serde_json::Value, key: &str) -> Option<u64> {
    row[key]
        .as_u64()
        .or_else(|| row[key].as_f64().map(|n| n.round() as u64))
}

fn directional(row: &serde_json::Value) -> Option<DirectionalCounts> {
    let mut counts = DirectionalCounts::pair(number(row, "up")?, number(row, "down")?);
    counts.total = number(row, "omnibus_changed").unwrap_or(counts.total);
    Some(counts)
}

pub fn bulk_counts(step: &GuidedStep, table: &str) -> Option<DirectionalCounts> {
    let row = step.facts["comparisons"]
        .as_array()?
        .iter()
        .find(|row| row["table"].as_str() == Some(table))?;
    directional(&row["counts"])
}

/// How many genes or regions a comparison tested, as its volcano counted.
pub fn bulk_tested(step: &GuidedStep, table: &str) -> Option<u64> {
    let row = step.facts["comparisons"]
        .as_array()?
        .iter()
        .find(|row| row["table"].as_str() == Some(table))?;
    number(&row["counts"], "tested")
}

pub fn count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + (digits.len() - 1) / 3);
    for (ix, digit) in digits.bytes().enumerate() {
        if ix > 0 && (digits.len() - ix).is_multiple_of(3) {
            out.push(',');
        }
        out.push(char::from(digit));
    }
    out
}

/// The compact result in the navigation rail. Samples can also show their
/// live assignment summary before they have been accepted.
pub fn step_summary(step: &GuidedStep, samples: Option<String>, purpose: &str) -> String {
    let labels = |n, one, many| format!("{} {}", count(n), if n == 1 { one } else { many });
    if step.status == GuidedStatus::OutOfDate {
        return "Out of date: run it again".into();
    }
    if let Some(mut samples) = samples {
        if let Some(end) = samples.find(" (") {
            samples.truncate(end);
        }
        return samples;
    }
    if step.status == GuidedStatus::Warning {
        let mut warnings = step
            .checks
            .iter()
            .filter(|check| check.outcome != GuidedOutcome::Pass);
        if let Some(first) = warnings.next() {
            let n = warnings.count() + 1;
            if n > 1 {
                return format!("{n} warnings");
            }
            if let Some((sample, _)) = first.text.split_once(" is more like the ") {
                return format!("1 warning: {sample} sits apart");
            }
            let short = first.text.split([':', '\n']).next().unwrap_or(&first.text);
            return format!("1 warning: {}", short.trim_end_matches('.'));
        }
    }
    if !finished(step.status) {
        return purpose.into();
    }
    let rows = |key: &str| step.facts[key].as_array().into_iter().flatten();
    match step.id {
        GuidedStepId::Quality if step.facts["samples"].is_array() => {
            let kept = rows("samples").filter_map(|row| number(row, "kept")).sum();
            return format!("{} kept", labels(kept, "cell", "cells"));
        }
        GuidedStepId::Quality => return "No warnings".into(),
        GuidedStepId::Clusters if step.facts["clusters"].is_array() => {
            let n = rows("clusters").count();
            return labels(n as u64, "cluster", "clusters");
        }
        GuidedStepId::Changed | GuidedStepId::Pathways | GuidedStepId::Compare => {
            let (total, comparisons) = if step.facts["comparisons"].is_array() {
                rows("comparisons")
                    .filter_map(|row| directional(&row["counts"]))
                    .fold((0, 0), |(total, n), row| (total + row.total, n + 1))
            } else if step.id == GuidedStepId::Compare {
                rows("cell_types")
                    .flat_map(|row| row["comparisons"].as_array().into_iter().flatten())
                    .filter_map(directional)
                    .fold((0, 0), |(total, n), row| (total + row.total, n + 1))
            } else {
                rows("pathways")
                    .filter_map(directional)
                    .fold((0, 0), |(total, n), row| (total + row.total, n + 1))
            };
            if comparisons > 0 {
                let result = if step.id == GuidedStepId::Pathways {
                    labels(total, "term found", "terms found")
                } else {
                    labels(total, "changed gene", "changed genes")
                };
                return if comparisons == 1 {
                    result
                } else {
                    format!("{} comparisons · {result}", count(comparisons))
                };
            }
        }
        GuidedStepId::Report => return "Report written".into(),
        _ => {}
    }
    step.sentence
        .as_deref()
        .and_then(|sentence| sentence.lines().next())
        .filter(|line| !line.is_empty())
        .unwrap_or(purpose)
        .to_string()
}

/// The step the Guide opens: the one asked for, else the first applicable
/// step that has not finished.
pub fn open_step(analysis: &GuidedAnalysis, asked: Option<GuidedStepId>) -> Option<GuidedStepId> {
    let applies = |id| images::skipped(analysis, id).is_none();
    // Experiment design in an analysis made from data opens only when
    // pressed: the Guide opens where it did before the step (Q844).
    asked
        .filter(|id| applies(*id) && step(analysis, *id).is_some())
        .or_else(|| {
            let adopted = analysis
                .design
                .as_ref()
                .is_some_and(|d| d.start == sandhill_proto::DesignStart::Planned)
                && analysis
                    .reads
                    .as_ref()
                    .is_some_and(|r| r.counted_in.is_some());
            step(analysis, GuidedStepId::Samples)
                .filter(|samples| adopted && !finished(samples.status))
                .map(|samples| samples.id)
        })
        .or_else(|| {
            analysis
                .steps
                .iter()
                .find(|s| {
                    applies(s.id)
                        && !design::passed_over(analysis, s.id)
                        && !pathways_passed_over(analysis, s.id)
                        && !finished(s.status)
                })
                .map(|s| s.id)
        })
        .or_else(|| {
            step(analysis, GuidedStepId::ImageQuality)
                .filter(|_| images::is_images(analysis))
                .map(|s| s.id)
        })
        // RT-qPCR with its phase 1 steps done: their last.
        .or_else(|| {
            step(analysis, GuidedStepId::WellChecks)
                .filter(|_| qpcr::is_qpcr(analysis))
                .map(|s| s.id)
        })
        .or_else(|| analysis.steps.last().map(|step| step.id))
}

/// A step changed: the steps after it that ran are out of date.
pub fn outdate_after(analysis: &mut GuidedAnalysis, id: GuidedStepId) {
    let Some(at) = analysis.steps.iter().position(|s| s.id == id) else {
        return;
    };
    for later in &mut analysis.steps[at + 1..] {
        if finished(later.status) {
            later.status = GuidedStatus::OutOfDate;
        }
    }
}

/// The footer of a report that is out of date, beside Write Again.
pub(crate) const REPORT_AGAIN: &str = "Write the report again to finish.";

/// What the report is made of changed: once written, it is out of date.
pub(crate) fn report_out_of_date(analysis: &mut GuidedAnalysis) {
    if let Some(report) = step_mut(analysis, GuidedStepId::Report)
        && finished(report.status)
    {
        report.status = GuidedStatus::OutOfDate;
    }
}

/// The first applicable step that comes after `id`.
fn next_step(analysis: &GuidedAnalysis, id: GuidedStepId) -> Option<GuidedStepId> {
    let at = analysis.steps.iter().position(|s| s.id == id)?;
    analysis.steps[at + 1..]
        .iter()
        .find(|s| {
            images::skipped(analysis, s.id).is_none() && !pathways_passed_over(analysis, s.id)
        })
        .map(|s| s.id)
}

/// Pathways' page when passed over (Q1232): why, and how to test anyway
/// (Bulk RNA-seq's GSEA ranks every gene and needs none changed).
pub fn pathways_skipped_page(analysis: &GuidedAnalysis) -> String {
    let none = analysis.changed_count() == Some(0);
    if analysis.kind.peaks() {
        format!(
            "Skipped: {}. Loosen the cutoffs in Find changed regions to test the genes near them.",
            if none {
                "no region changed, so there are no nearby genes to test"
            } else {
                "fewer than 10 regions changed, too few to test the genes near them"
            }
        )
    } else {
        format!(
            "Skipped: {}. Loosen the cutoffs in Find changed genes, or choose GSEA under Change…, which ranks every gene.",
            if none {
                "no gene changed, so there is nothing to test"
            } else {
                "fewer than 10 genes changed, too few to test"
            }
        )
    }
}

/// Pathways in a bulk Guide whose Find changed found fewer than 10
/// (Q1232): passed over on the way to the Report; a press still opens it.
pub fn pathways_passed_over(analysis: &GuidedAnalysis, id: GuidedStepId) -> bool {
    id == GuidedStepId::Pathways && analysis.pathways_skipped().is_some()
}

pub fn check(outcome: GuidedOutcome, text: impl Into<String>) -> GuidedCheck {
    GuidedCheck {
        outcome,
        text: text.into(),
    }
}

/// The checks of the first step: raw counts, at least two samples in each
/// group of the first factor (the one compared), and no other factor the
/// same as the groups. `left_out` samples don't count.
pub fn sample_checks(
    counts: Option<&QuickCardTable>,
    factors: &[QuickFactor],
    left_out: &[String],
) -> Vec<GuidedCheck> {
    let Some(counts) = counts else {
        return Vec::new();
    };
    let mut checks = Vec::new();
    if counts.kind.usable() != Some(&QuickTableKind::Counts) {
        checks.push(check(
            GuidedOutcome::Fail,
            "This doesn't look like a count table: Sandhill expects a column of gene IDs, then a column of whole-number counts for each sample.",
        ));
        return checks;
    }
    if matches!(
        counts.values.as_ref().and_then(Known::usable),
        Some(QuickValues::Normalized | QuickValues::Logged)
    ) {
        checks.push(check(
            GuidedOutcome::Fail,
            "These look normalized. Finding changed genes needs the raw counts: ask your core facility for them.",
        ));
        return checks;
    }
    let samples: Vec<String> = usable(&counts.samples)
        .unwrap_or_default()
        .into_iter()
        .filter(|s| !left_out.contains(s))
        .collect();
    let Some(groups) = factors.first() else {
        checks.push(check(
            GuidedOutcome::Fail,
            "Tell Sandhill which group each sample is in: add a sample sheet, or make groups below.",
        ));
        return checks;
    };
    let level_of = |factor: &QuickFactor, sample: &str| {
        factor
            .assignments
            .iter()
            .find(|(s, _)| s == sample)
            .map(|(_, level)| level.clone())
    };
    let sizes: Vec<(String, usize)> = groups
        .levels
        .iter()
        .map(|level| {
            let n = samples
                .iter()
                .filter(|s| level_of(groups, s).as_deref() == Some(level))
                .count();
            (level.clone(), n)
        })
        .filter(|(_, n)| *n > 0)
        .collect();
    if sizes.len() < 2 {
        checks.push(check(
            GuidedOutcome::Fail,
            format!(
                "Finding changed genes needs at least two groups in {} to compare.",
                groups.name
            ),
        ));
    }
    for (level, n) in sizes.iter().filter(|(_, n)| *n < 2) {
        checks.push(check(
            GuidedOutcome::Fail,
            format!("Each group needs at least 2 samples to find changed genes: {level} has {n}."),
        ));
    }
    let ungrouped: Vec<&str> = samples
        .iter()
        .filter(|s| level_of(groups, s).is_none())
        .map(String::as_str)
        .collect();
    if !ungrouped.is_empty() {
        checks.push(check(
            GuidedOutcome::Warning,
            format!("Not in a group, so left out: {}.", ungrouped.join(", ")),
        ));
    }
    for other in &factors[1..] {
        // The same split of the samples, under other names: each level of
        // one goes with exactly one level of the other.
        let pairs: Vec<(String, String)> = samples
            .iter()
            .filter_map(|s| Some((level_of(groups, s)?, level_of(other, s)?)))
            .collect();
        let one_to_one = !pairs.is_empty()
            && pairs
                .iter()
                .all(|(g, o)| pairs.iter().all(|(g2, o2)| (g == g2) == (o == o2)));
        if one_to_one && sizes.len() > 1 {
            checks.push(check(
                GuidedOutcome::Warning,
                format!(
                    "The same samples are grouped together by {} and {}, so their effects can't be told apart.",
                    groups.name, other.name
                ),
            ));
        }
    }
    if !checks.iter().any(|c| c.outcome != GuidedOutcome::Pass) {
        // The groups in one line, the reference named in it (Juanjose,
        // 2026-12-14, Q1335); how to change it is said under it
        // (`REFERENCE_HINT`).
        let said: Vec<String> = sizes
            .iter()
            .enumerate()
            .map(|(at, (level, n))| {
                if at == 0 {
                    format!("{level} {n} (the reference)")
                } else {
                    format!("{level} {n}")
                }
            })
            .collect();
        let total: usize = sizes.iter().map(|(_, n)| n).sum();
        checks.push(check(
            GuidedOutcome::Pass,
            format!(
                "{total} samples in {} groups: {}.",
                sizes.len(),
                listed(&said),
            ),
        ));
    }
    checks
}

/// The groups as the report gives them: `control: c1, c2; treated: t1, t2`,
/// then any other factor. Changing them makes the later steps out of date.
pub fn groups_text(factors: &[QuickFactor], left_out: &[String]) -> String {
    factors
        .iter()
        .map(|f| {
            let levels: Vec<String> = f
                .levels
                .iter()
                .map(|level| {
                    let samples: Vec<&str> = f
                        .assignments
                        .iter()
                        .filter(|(s, l)| l == level && !left_out.contains(s))
                        .map(|(s, _)| s.as_str())
                        .collect();
                    format!("{level}: {}", samples.join(", "))
                })
                .collect();
            format!("{} ({})", f.name, levels.join("; "))
        })
        .collect::<Vec<_>>()
        .join(". ")
}

/// The cutoffs line of Find Changed Genes: "Changed: adjusted p below 0.05
/// and more than 2-fold (|log2 fold change| above 1)." An omnibus test
/// uses the adjusted p only.
pub fn cutoffs_text(cutoffs: QuickCutoffs, omnibus: bool) -> String {
    if omnibus {
        return format!("Changed: adjusted p below {}.", cutoffs.padj);
    }
    if cutoffs.lfc <= 0. {
        return format!(
            "Changed: adjusted p below {} and |log2 fold change| above 0.",
            cutoffs.padj
        );
    }
    let fold = format!("{:.2}", 2f64.powf(cutoffs.lfc));
    let fold = fold.trim_end_matches('0').trim_end_matches('.');
    format!(
        "Changed: adjusted p below {} and more than {fold}-fold (|log2 fold change| above {}).",
        cutoffs.padj, cutoffs.lfc
    )
}

/// The Bulk Guides' cutoffs line, the fold change said once (Juanjose,
/// 2026-12-15, part 3 of `docs/design/find-changed-genes-plan.md`):
/// "Changed: adjusted p below 0.05 and more than 2-fold."
pub fn cutoffs_line(cutoffs: QuickCutoffs, omnibus: bool) -> String {
    if omnibus {
        return format!("Changed: adjusted p below {}.", cutoffs.padj);
    }
    if cutoffs.lfc <= 0. {
        return format!(
            "Changed: adjusted p below {}, whatever the fold change.",
            cutoffs.padj
        );
    }
    let fold = format!("{:.2}", 2f64.powf(cutoffs.lfc));
    let fold = fold.trim_end_matches('0').trim_end_matches('.');
    format!(
        "Changed: adjusted p below {} and more than {fold}-fold.",
        cutoffs.padj
    )
}

/// Find changed with nothing past its cutoffs (Juanjose, 2026-12-10,
/// Q1228, Q1231): the grey line in place of the heat map and, for regions,
/// the changed regions' signal.
pub fn nothing_changed_line(cutoffs: QuickCutoffs, omnibus: bool, regions: bool) -> String {
    let fold = format!("{:.2}", 2f64.powf(cutoffs.lfc));
    let fold = fold.trim_end_matches('0').trim_end_matches('.');
    let passed = if omnibus || cutoffs.lfc <= 0. {
        format!("adjusted p below {}", cutoffs.padj)
    } else {
        format!(
            "adjusted p below {} and more than {fold}-fold",
            cutoffs.padj
        )
    };
    if regions {
        format!(
            "No region passed the cutoffs ({passed}), so the heat map and the changed regions’ signal have nothing to show. Change… can loosen the cutoffs."
        )
    } else {
        format!(
            "No gene passed the cutoffs ({passed}), so the heat map has nothing to show. Change… can loosen the cutoffs."
        )
    }
}

/// The footer of a Find changed that found none (Q1231): "0 changed
/// regions. Ready to continue."
pub fn nothing_changed_footer(analysis: &GuidedAnalysis) -> Option<&'static str> {
    (analysis.changed_count() == Some(0)).then_some(if analysis.kind.peaks() {
        "0 changed regions. Ready to continue."
    } else {
        "0 changed genes. Ready to continue."
    })
}

/// New cutoffs once Find Changed Genes ran, without running DESeq2 again:
/// its recorded Differential and plot requests take them; returns the
/// plots to draw again. Pathways is out of date when it ran
/// over-representation (GSEA ranks every gene, cutoffs or not), and the
/// report when it was written.
pub fn recut(analysis: &mut GuidedAnalysis, cutoffs: QuickCutoffs) -> Vec<QuickRequest> {
    let Some(changed) = step_mut(analysis, GuidedStepId::Changed).filter(|s| finished(s.status))
    else {
        return Vec::new();
    };
    for request in &mut changed.requests {
        match request {
            QuickRequest::Differential { settings, .. } => settings.cutoffs = cutoffs,
            // The Signal's figures show the changed regions too.
            QuickRequest::Plot {
                plot:
                    QuickPlot::Volcano
                    | QuickPlot::Ma
                    | QuickPlot::ResultsHeatmap
                    | QuickPlot::SignalTop
                    | QuickPlot::SignalView,
                settings,
                ..
            } => settings.cutoffs = cutoffs,
            _ => {}
        }
    }
    // Every figure of the step is drawn again: they are put back together,
    // so one left out would be lost.
    let plots = changed
        .requests
        .iter()
        .filter(|r| {
            matches!(
                r,
                QuickRequest::Plot {
                    plot: QuickPlot::Volcano
                        | QuickPlot::Ma
                        | QuickPlot::ResultsHeatmap
                        | QuickPlot::SignalTop
                        | QuickPlot::SignalView,
                    ..
                }
            )
        })
        .cloned()
        .collect();
    if let Some(pathways) = step_mut(analysis, GuidedStepId::Pathways)
        && finished(pathways.status)
        && enrich_runs(&pathways.requests).any(|(_, s)| !s.choices.method.is_gsea())
    {
        pathways.status = GuidedStatus::OutOfDate;
    }
    report_out_of_date(analysis);
    plots
}

/// A step's `plot` requests become `requests`: drawn again, they replace
/// the ones recorded rather than add to them.
fn put_plots(step: &mut GuidedStep, requests: Vec<QuickRequest>) {
    step.requests
        .retain(|r| !matches!(r, QuickRequest::Plot { .. }));
    step.requests.extend(requests);
}

/// "GBM vs control": genes higher are higher in GBM.
pub fn comparison_label(c: &QuickComparison) -> String {
    format!("{} vs {}", c.higher, c.lower)
}

/// "a", "a and b", "a, b and c".
pub fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// What Find Changed Genes will compare, said before it runs (Juanjose,
/// 2026-11-21): "Compares metastasis vs control and GBM vs control."
pub fn comparisons_text(request: &QuickRequest) -> Option<String> {
    let QuickRequest::Differential { settings, .. } = request else {
        return None;
    };
    let pairs: Vec<String> = settings
        .outputs
        .iter()
        .map(|o| comparison_label(&o.comparison))
        .collect();
    if pairs.is_empty() {
        return None;
    }
    Some(if settings.reduced.is_some() {
        format!(
            "Tests for any difference among the groups, with fold changes for {}.",
            listed(&pairs)
        )
    } else {
        format!("Compares {}.", listed(&pairs))
    })
}

/// The comparisons line of the Bulk Guides (part 3, said once): as
/// [`comparisons_text`] for one or two, and past two the count and the
/// design's name ("4 comparisons: dexamethasone vs untreated within each
/// cell_line."), with the whole list to show on request.
pub fn comparisons_line(
    request: &QuickRequest,
    design: Option<&str>,
) -> Option<(String, Option<String>)> {
    let all = comparisons_text(request)?;
    let QuickRequest::Differential { settings, .. } = request else {
        return None;
    };
    let n = settings.outputs.len();
    match design {
        Some(design) if n > 2 && settings.reduced.is_none() => {
            Some((format!("{n} comparisons: {design}."), Some(all)))
        }
        _ => Some((all, None)),
    }
}

/// What a pathway step runs for, said once before it runs (Juanjose,
/// 2026-12-16, pathways-plan): "For metastasis vs control and GBM vs
/// control."; comparisons against one group as "For N052611, N080611 and
/// N061011, each against N61311."; more than three otherwise as "For 4
/// comparisons." with the list to show.
pub fn pathways_comparisons(
    results: &[(QuickCardTable, QuickComparison)],
) -> Option<(String, Option<String>)> {
    let pairs: Vec<String> = results.iter().map(|(_, c)| comparison_label(c)).collect();
    let all = format!("For {}.", listed(&pairs));
    match results {
        [] => None,
        [_] => Some((all, None)),
        [(_, first), rest @ ..] if rest.iter().all(|(_, c)| c.lower == first.lower) => {
            let higher: Vec<String> = results.iter().map(|(_, c)| c.higher.clone()).collect();
            Some((
                format!("For {}, each against {}.", listed(&higher), first.lower),
                None,
            ))
        }
        _ if pairs.len() > 3 => Some((format!("For {} comparisons.", pairs.len()), Some(all))),
        _ => Some((all, None)),
    }
}

/// Whether a request reads one of the original inputs, not a saved result.
fn reads_input(analysis: &GuidedAnalysis, request: &QuickRequest) -> bool {
    match request {
        QuickRequest::Load { file, .. } | QuickRequest::Sheets { file } => {
            analysis.inputs.iter().any(|input| input.file == *file)
        }
        QuickRequest::LoadGeoCounts { .. } => true,
        QuickRequest::ScRead { .. }
        | QuickRequest::ScQuality { .. }
        | QuickRequest::ScQualityPython { .. } => true,
        _ => false,
    }
}

fn left_out_after_quality(analysis: &GuidedAnalysis) -> Vec<String> {
    let mut samples = Vec::new();
    for entry in [GuidedStepId::Samples, GuidedStepId::Quality]
        .into_iter()
        .filter_map(|id| step(analysis, id))
        .flat_map(|step| &step.left_out)
    {
        if !samples.contains(&entry.sample) {
            samples.push(entry.sample.clone());
        }
    }
    samples
}

fn set_samples_kept(
    analysis: &mut GuidedAnalysis,
    samples: Vec<String>,
    kept: bool,
) -> Vec<String> {
    let Some(step) = step_mut(analysis, GuidedStepId::Samples) else {
        return Vec::new();
    };
    let mut excluded = Vec::new();
    let count = step.left_out.len();
    if kept {
        step.left_out.retain(|left| !samples.contains(&left.sample));
    } else {
        for sample in samples {
            if !step.left_out.iter().any(|left| left.sample == sample) {
                excluded.push(sample.clone());
                step.left_out.push(GuidedLeftOut {
                    sample,
                    reason: String::new(),
                });
            }
        }
    }
    if step.left_out.len() != count {
        outdate_after(analysis, GuidedStepId::Samples);
    }
    excluded
}

fn quality_requests(quick: &Quick, table: &QuickCardTable) -> [QuickRequest; 6] {
    let mut settings = settings(&quick.card, table, "");
    if let Some(analysis) = quick.analysis.as_ref().filter(|a| atac_steps::is_atac(a)) {
        atac_steps::quality_settings(&mut settings, analysis);
    }
    let left_out = samples_left_out(quick);
    let kept = |sample: &str| !left_out.iter().any(|left| left.sample == sample);
    settings.samples.retain(|sample| kept(sample));
    settings.groups.retain(|(sample, _)| kept(sample));
    let plot = |plot| QuickRequest::Plot {
        plot,
        table: table.name.clone(),
        settings: Box::new(settings.clone()),
        output: None,
    };
    [
        plot(QuickPlot::LibrarySizes),
        plot(QuickPlot::CountDistribution),
        plot(QuickPlot::Pca),
        plot(QuickPlot::Correlation),
        plot(QuickPlot::VariableHeatmap),
        QuickRequest::Quality {
            table: table.name.clone(),
            settings: Box::new(settings),
        },
    ]
}

fn changed_request(
    quick: &Quick,
    table: &QuickCardTable,
    formula: &str,
    reduced: &str,
    left_out: &[String],
    taken: &mut Vec<String>,
) -> Option<QuickRequest> {
    let mut request = quick
        .de
        .request(&quick.card, table, formula, reduced, taken)?;
    if let QuickRequest::Differential { settings, .. } = &mut request {
        settings.samples.retain(|sample| !left_out.contains(sample));
        settings.low_expression = low_expression_filter(quick, settings.samples.len()).ok()?;
        if let Some(analysis) = quick.analysis.as_ref().filter(|a| atac_steps::is_atac(a)) {
            atac_steps::changed_settings(
                settings,
                atac_steps::normalise(quick.de.normalise, analysis),
                atac_steps::nearby_ran(analysis),
                analysis,
            );
        }
    }
    Some(request)
}

/// Validate against the samples in the fit, after the Guide's exclusions.
fn low_expression_filter(
    quick: &Quick,
    included: usize,
) -> Result<Option<QuickLowExpression>, &'static str> {
    if !quick.de.custom_low_expression
        || !quick
            .analysis
            .as_ref()
            .is_some_and(|a| a.kind == GuidedKind::BulkRnaseq)
    {
        return Ok(None);
    }
    let inputs = quick
        .inputs
        .ok_or("Enter a count and a number of samples.")?;
    let positive = |value: String| value.trim().parse::<u32>().ok().filter(|n| *n > 0);
    let min_count = positive(inputs.filter_min_count.get_untracked())
        .ok_or("Enter a minimum count of 1 or more.")?;
    let min_samples = positive(inputs.filter_min_samples.get_untracked())
        .filter(|n| *n as usize <= included)
        .ok_or("Enter at least 1 sample and no more than the number included.")?;
    Ok(Some(QuickLowExpression {
        min_count,
        min_samples,
    }))
}

/// What the card says, when the user or Sandhill settled it.
fn usable<T: Clone>(known: &Option<Known<T>>) -> Option<T> {
    known.as_ref().and_then(|k| k.usable().cloned())
}

/// The samples the user left out at the first step, with their reasons.
pub fn samples_left_out(quick: &Quick) -> &[GuidedLeftOut] {
    quick
        .analysis
        .as_ref()
        .and_then(|analysis| step(analysis, GuidedStepId::Samples))
        .map_or(&[], |step| step.left_out.as_slice())
}

/// The count table on the card: the input in `data/`.
pub fn counts_table(quick: &Quick) -> Option<&QuickCardTable> {
    let analysis = quick.analysis.as_ref()?;
    let file = &analysis.inputs.iter().find(|i| i.role.is_counts())?.file;
    quick.card.tables.iter().find(|t| &t.file == file)
}

/// Samples left out at the first step or after the quality check.
pub fn left_out(quick: &Quick) -> Vec<String> {
    quick
        .analysis
        .as_ref()
        .map(left_out_after_quality)
        .unwrap_or_default()
}

/// Said under the groups' line in Your samples, in the muted colour: how to
/// compare against another group (Juanjose, 2026-12-14, Q1335).
pub fn reference_hint(factor: &str) -> String {
    format!(
        "To compare against another group, open Levels… in {factor}’s menu and move it to the top."
    )
}

/// The guided sample checks, as the card has them now.
pub fn quick_sample_checks(quick: &Quick) -> Vec<GuidedCheck> {
    let mut checks = sample_checks(
        counts_table(quick),
        super::factors(&quick.card),
        &left_out(quick),
    );
    if quick.analysis.as_ref().is_some_and(|a| a.kind.peaks()) {
        said_as_regions(&mut checks);
    }
    checks
}

/// A peaks Guide's step is Find changed regions.
fn said_as_regions(checks: &mut [GuidedCheck]) {
    for check in checks {
        check.text = check
            .text
            .replace("Finding changed genes", "Finding changed regions")
            .replace("find changed genes", "find changed regions");
    }
}

/// The Guides whose Report makes slides and scripts beside report.qmd and
/// its page, from what the steps saved: Bulk RNA-seq and ATAC-seq in R
/// (`docs/design/report-slides-plan.md`), and RT-qPCR
/// (`docs/design/western-qpcr-plan.md`, section 15).
pub(crate) fn slides_report(analysis: &sandhill_proto::GuidedAnalysis) -> bool {
    analysis.language == sandhill_proto::GuidedLanguage::R
        && matches!(
            analysis.kind,
            sandhill_proto::GuidedKind::BulkRnaseq
                | sandhill_proto::GuidedKind::BulkAtacseq
                | sandhill_proto::GuidedKind::ChipCut
                | sandhill_proto::GuidedKind::Rtqpcr
                | sandhill_proto::GuidedKind::WesternBlot
        )
}

#[cfg(test)]
mod tests {
    use super::super::{Quick, differential::DeForm};
    use super::{
        changed_request, check, comparisons_line, comparisons_text, counts_requests, cutoffs_line,
        cutoffs_text, groups_text, left_out_after_quality, load_geo_counts_request, open_step,
        outdate_after, pathways_comparisons, put_plots, quality_requests, reads_input, recut,
        reference_hint, sample_checks, set_samples_kept, step, step_mut, step_summary,
    };
    use sandhill_proto::{
        GEO_SYMBOL_COLUMN, GeneIds, GuidedAnalysis, GuidedAuthorCounts, GuidedCheck,
        GuidedDownload, GuidedInput, GuidedInputRole, GuidedKind, GuidedLeftOut, GuidedOutcome,
        GuidedStatus, GuidedStep, GuidedStepId, Known, QuickCard, QuickCardTable, QuickCutoffs,
        QuickEnrichChoices, QuickEnrichMethod, QuickEnrichSettings, QuickFactor, QuickPlot,
        QuickRequest, QuickSettings, QuickTableKind, QuickValues,
    };

    #[test]
    fn rail_summaries_use_recorded_results() {
        let mut samples = GuidedStep::new(GuidedStepId::Samples);
        assert_eq!(
            step_summary(
                &samples,
                Some("17 samples · 3 conditions (control 6)".into()),
                "assign"
            ),
            "17 samples · 3 conditions"
        );
        samples.status = GuidedStatus::OutOfDate;
        assert_eq!(
            step_summary(&samples, None, "assign"),
            "Out of date: run it again"
        );

        let mut qc = GuidedStep::new(GuidedStepId::Quality);
        qc.status = GuidedStatus::Warning;
        qc.checks.push(GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: "trt_2 is more like the control samples than the other treated samples.".into(),
        });
        assert_eq!(
            step_summary(&qc, None, "check"),
            "1 warning: trt_2 sits apart"
        );

        let mut changed = GuidedStep::new(GuidedStepId::Changed);
        assert_eq!(step_summary(&changed, None, "compare"), "compare");
        changed.status = GuidedStatus::Done;
        changed.facts = serde_json::json!({"comparisons":[{"counts":{"up":610,"down":624}}]});
        assert_eq!(
            step_summary(&changed, None, "compare"),
            "1,234 changed genes"
        );
        changed.facts =
            serde_json::json!({"comparisons":[{"counts":{"up":6,"down":4,"omnibus_changed":12}}]});
        assert_eq!(step_summary(&changed, None, "compare"), "12 changed genes");
        changed.facts = serde_json::json!({"comparisons": [
            {"counts": {"up": 688, "down": 194}},
            {"counts": {"up": 1487, "down": 375}},
        ]});
        assert_eq!(
            step_summary(&changed, None, "compare"),
            "2 comparisons · 2,744 changed genes"
        );
    }
    fn counts(values: QuickValues) -> QuickCardTable {
        let samples = ["c1", "c2", "c3", "t1", "t2", "t3"]
            .map(String::from)
            .to_vec();
        QuickCardTable {
            name: "counts".into(),
            file: "data/counts.csv".into(),
            sheet: None,
            kind: Known::found(QuickTableKind::Counts),
            measure: None,
            gene: None,
            gene_ids: None,
            fc: None,
            padj: None,
            mean: None,
            mean_log: false,
            samples: Some(Known::found(samples)),
            values: Some(Known::found(values)),
            term: None,
            count: None,
            ratio: None,
            labels: None,
            differential: None,
            dates: 0,
            question: None,
        }
    }

    fn factor(name: &str, pairs: &[(&str, &str)]) -> QuickFactor {
        QuickFactor::from_pairs(
            name.into(),
            pairs
                .iter()
                .map(|(s, l)| (s.to_string(), l.to_string()))
                .collect(),
        )
    }

    fn groups() -> QuickFactor {
        factor(
            "condition",
            &[
                ("c1", "control"),
                ("c2", "control"),
                ("c3", "control"),
                ("t1", "treated"),
                ("t2", "treated"),
                ("t3", "treated"),
            ],
        )
    }

    fn outcomes(checks: &[GuidedCheck]) -> Vec<GuidedOutcome> {
        checks.iter().map(|c| c.outcome).collect()
    }

    /// Juanjose, 2026-12-14, Q1335: the groups in one line with the
    /// reference named in it ("8 samples · 2 conditions (…)" and "2
    /// groups: … is the reference, …" said it twice).
    #[test]
    fn three_groups_are_said_in_one_line_with_the_reference() {
        let three = factor(
            "condition",
            &[
                ("c1", "control"),
                ("c2", "control"),
                ("t1", "treated"),
                ("t2", "treated"),
                ("c3", "high"),
                ("t3", "high"),
            ],
        );
        let checks = sample_checks(Some(&counts(QuickValues::Counts)), &[three], &[]);
        let groups = checks.last().expect("the groups' line");
        assert_eq!(groups.outcome, GuidedOutcome::Pass, "{checks:?}");
        assert_eq!(
            groups.text,
            "6 samples in 3 groups: control 2 (the reference), treated 2 and high 2."
        );
        assert_eq!(
            reference_hint("condition"),
            "To compare against another group, open Levels… in condition’s menu and move it to the top."
        );
    }

    /// A step with warnings says them in its footer, counting warnings
    /// only, in the right number (Q1335; its tile read "1 Warnings").
    #[test]
    fn a_step_with_warnings_says_so_in_its_footer() {
        use super::view::warnings_footer;
        let mut step = GuidedStep::new(GuidedStepId::Quality);
        step.status = GuidedStatus::Warning;
        step.checks = vec![
            check(GuidedOutcome::Pass, "Library sizes are similar."),
            check(GuidedOutcome::Warning, "GSM1275863 sits apart."),
        ];
        assert_eq!(
            warnings_footer(&step).as_deref(),
            Some("1 warning · you can still continue")
        );
        step.checks.push(check(GuidedOutcome::Warning, "Another."));
        step.checks.push(check(
            GuidedOutcome::Fail,
            "A failed check keeps its own way.",
        ));
        assert_eq!(
            warnings_footer(&step).as_deref(),
            Some("2 warnings · you can still continue")
        );
        step.checks.retain(|c| c.outcome == GuidedOutcome::Pass);
        assert_eq!(warnings_footer(&step), None);
        step.status = GuidedStatus::NotRun;
        step.checks
            .push(check(GuidedOutcome::Warning, "Before it ran."));
        assert_eq!(warnings_footer(&step), None, "only a finished step");
    }

    #[test]
    fn two_groups_of_three_raw_counts_pass() {
        let checks = sample_checks(Some(&counts(QuickValues::Counts)), &[groups()], &[]);
        assert_eq!(outcomes(&checks), [GuidedOutcome::Pass]);
        assert_eq!(
            checks[0].text,
            "6 samples in 2 groups: control 3 (the reference) and treated 3."
        );
    }

    #[test]
    fn normalized_values_and_missing_groups_stop_the_analysis() {
        let checks = sample_checks(Some(&counts(QuickValues::Normalized)), &[groups()], &[]);
        assert_eq!(outcomes(&checks), [GuidedOutcome::Fail]);
        assert!(checks[0].text.contains("raw counts"));
        let checks = sample_checks(Some(&counts(QuickValues::Counts)), &[], &[]);
        assert_eq!(outcomes(&checks), [GuidedOutcome::Fail]);
    }

    #[test]
    fn a_group_left_with_one_sample_stops_and_says_which() {
        let left_out = ["t2".to_string(), "t3".to_string()];
        let checks = sample_checks(Some(&counts(QuickValues::Counts)), &[groups()], &left_out);
        assert_eq!(outcomes(&checks), [GuidedOutcome::Fail]);
        assert!(checks[0].text.ends_with("treated has 1."), "{checks:?}");
    }

    #[test]
    fn samples_and_quality_exclusions_apply_at_their_own_steps() {
        let mut analysis = GuidedAnalysis {
            figure_colours: None,
            reads: None,
            language: Default::default(),
            version: 1,
            kind: GuidedKind::BulkRnaseq,
            name: "Treated vs control".into(),
            inputs: Vec::new(),
            imaging: None,
            qpcr: None,
            blots: None,
            geo_symbol_package: None,
            steps: GuidedKind::BulkRnaseq
                .steps()
                .iter()
                .map(|id| GuidedStep {
                    status: GuidedStatus::Done,
                    ..GuidedStep::new(*id)
                })
                .collect(),
            report_file: None,
            report_sha256: None,
            design: None,
        };
        assert_eq!(
            set_samples_kept(&mut analysis, vec!["c3".into()], false),
            ["c3"]
        );
        assert_eq!(
            step(&analysis, GuidedStepId::Samples).unwrap().status,
            GuidedStatus::Done
        );
        assert_eq!(
            step(&analysis, GuidedStepId::Quality).unwrap().status,
            GuidedStatus::OutOfDate
        );
        assert_eq!(
            step(&analysis, GuidedStepId::Changed).unwrap().status,
            GuidedStatus::OutOfDate
        );
        assert!(
            step(&analysis, GuidedStepId::Samples).unwrap().left_out[0]
                .reason
                .is_empty()
        );
        step_mut(&mut analysis, GuidedStepId::Quality)
            .unwrap()
            .left_out = vec![GuidedLeftOut {
            sample: "t3".into(),
            reason: "Small library".into(),
        }];

        let mut table = counts(QuickValues::Counts);
        table.gene = Some(Known::found("gene".into()));
        let quick = Quick {
            analysis: Some(analysis),
            card: QuickCard {
                factors: Some(Known::told(vec![groups()])),
                ..QuickCard::default()
            },
            ..Quick::default()
        };
        for request in quality_requests(&quick, &table) {
            let settings = match request {
                QuickRequest::Plot { settings, .. } | QuickRequest::Quality { settings, .. } => {
                    settings
                }
                _ => panic!("expected a quality request"),
            };
            assert_eq!(settings.samples, ["c1", "c2", "t1", "t2", "t3"]);
            assert_eq!(settings.groups.len(), 5);
            assert!(!settings.groups.iter().any(|(sample, _)| sample == "c3"));
        }

        let left_out = left_out_after_quality(quick.analysis.as_ref().unwrap());
        let request = changed_request(&quick, &table, "", "", &left_out, &mut Vec::new()).unwrap();
        let QuickRequest::Differential { settings, .. } = request else {
            panic!("expected a differential request");
        };
        assert_eq!(settings.samples, ["c1", "c2", "t1", "t2"]);
        let checks = sample_checks(Some(&table), &[groups()], &left_out);
        assert!(
            checks[0]
                .text
                .starts_with("4 samples in 2 groups: control 2 (the reference) and treated 2.")
        );
        assert_eq!(
            groups_text(&[groups()], &left_out),
            "condition (control: c1, c2; treated: t1, t2)"
        );

        let mut analysis = quick.analysis.unwrap();
        set_samples_kept(&mut analysis, vec!["c3".into()], true);
        assert_eq!(left_out_after_quality(&analysis), ["t3"]);
    }

    #[test]
    fn a_batch_the_same_as_the_groups_is_a_warning_but_a_mixed_one_is_not() {
        let same = factor(
            "batch",
            &[
                ("c1", "1"),
                ("c2", "1"),
                ("c3", "1"),
                ("t1", "2"),
                ("t2", "2"),
                ("t3", "2"),
            ],
        );
        let checks = sample_checks(Some(&counts(QuickValues::Counts)), &[groups(), same], &[]);
        assert_eq!(outcomes(&checks), [GuidedOutcome::Warning]);
        assert_eq!(
            checks[0].text,
            "The same samples are grouped together by condition and batch, so their effects can't be told apart."
        );
        let mixed = factor(
            "batch",
            &[
                ("c1", "1"),
                ("c2", "2"),
                ("c3", "1"),
                ("t1", "2"),
                ("t2", "1"),
                ("t3", "2"),
            ],
        );
        let checks = sample_checks(Some(&counts(QuickValues::Counts)), &[groups(), mixed], &[]);
        assert_eq!(outcomes(&checks), [GuidedOutcome::Pass]);
    }

    #[test]
    fn a_changed_step_puts_the_steps_after_it_out_of_date_and_opens_the_first_not_done() {
        let mut analysis = GuidedAnalysis {
            figure_colours: None,
            reads: None,
            language: Default::default(),
            version: 1,
            kind: GuidedKind::BulkRnaseq,
            name: "Treated vs control".into(),
            inputs: Vec::new(),
            imaging: None,
            qpcr: None,
            blots: None,
            geo_symbol_package: None,
            steps: GuidedKind::BulkRnaseq
                .steps()
                .iter()
                .map(|id| GuidedStep {
                    status: GuidedStatus::Done,
                    ..GuidedStep::new(*id)
                })
                .collect(),
            report_file: None,
            report_sha256: None,
            design: None,
        };
        step_mut(&mut analysis, GuidedStepId::Pathways)
            .unwrap()
            .status = GuidedStatus::NotRun;
        outdate_after(&mut analysis, GuidedStepId::Quality);
        let statuses: Vec<GuidedStatus> = analysis.steps.iter().map(|s| s.status).collect();
        assert_eq!(
            statuses,
            [
                GuidedStatus::Done,
                GuidedStatus::Done,
                GuidedStatus::OutOfDate,
                GuidedStatus::NotRun,
                GuidedStatus::OutOfDate,
            ]
        );
        assert_eq!(open_step(&analysis, None), Some(GuidedStepId::Changed));
        assert_eq!(
            open_step(&analysis, Some(GuidedStepId::Samples)),
            Some(GuidedStepId::Samples)
        );
    }

    #[test]
    fn three_groups_are_each_compared_with_the_reference_in_a_guided_analysis() {
        let mut table = counts(QuickValues::Counts);
        table.gene = Some(Known::found("gene".to_string()));
        let card = QuickCard {
            factors: Some(Known::told(vec![factor(
                "group",
                &[
                    ("c1", "control"),
                    ("c2", "control"),
                    ("t1", "GBM"),
                    ("t2", "GBM"),
                    ("c3", "metastasis"),
                    ("t3", "metastasis"),
                ],
            )])),
            ..QuickCard::default()
        };
        let said = |each_by_default| {
            let form = DeForm {
                each_by_default,
                ..DeForm::default()
            };
            form.request(&card, &table, "", "", &mut Vec::new())
                .as_ref()
                .and_then(comparisons_text)
        };
        assert_eq!(
            said(true).as_deref(),
            Some("Compares GBM vs control and metastasis vs control.")
        );
        // Explore a Table keeps its one comparison at first.
        assert_eq!(said(false).as_deref(), Some("Compares GBM vs control."));
    }

    /// Every step done: Find Changed Genes with volcano and MA plots,
    /// then Pathways with `method`.
    fn ran_with(method: QuickEnrichMethod) -> GuidedAnalysis {
        let mut table = counts(QuickValues::Counts);
        table.gene = Some(Known::found("gene".to_string()));
        let card = QuickCard {
            factors: Some(Known::told(vec![groups()])),
            ..QuickCard::default()
        };
        let differential = DeForm::default()
            .request(&card, &table, "", "", &mut Vec::new())
            .expect("a comparison");
        let plot = |table: &str, plot| QuickRequest::Plot {
            plot,
            table: table.into(),
            settings: Box::new(QuickSettings::default()),
            output: None,
        };
        let enrich = QuickRequest::Enrich {
            table: "de".into(),
            settings: Box::new(QuickEnrichSettings {
                gene: "gene".into(),
                ids: GeneIds::Ensembl,
                organism: "human".into(),
                fc: "log2FoldChange".into(),
                padj: "padj".into(),
                pvalue: Some("pvalue".into()),
                cutoffs: QuickCutoffs::default(),
                choices: QuickEnrichChoices {
                    method,
                    ..QuickEnrichChoices::default()
                },
                comparison: None,
                object: "de_go_bp".into(),
                tables: vec!["de_go_bp_gsea".into()],
                directory: "results".into(),
                regions: None,
            }),
        };
        let mut analysis = GuidedAnalysis {
            figure_colours: None,
            reads: None,
            language: Default::default(),
            version: 1,
            kind: GuidedKind::BulkRnaseq,
            name: "Treated vs control".into(),
            inputs: Vec::new(),
            imaging: None,
            qpcr: None,
            blots: None,
            geo_symbol_package: None,
            steps: GuidedKind::BulkRnaseq
                .steps()
                .iter()
                .map(|id| GuidedStep {
                    status: GuidedStatus::Done,
                    ..GuidedStep::new(*id)
                })
                .collect(),
            report_file: None,
            report_sha256: None,
            design: None,
        };
        step_mut(&mut analysis, GuidedStepId::Changed)
            .unwrap()
            .requests = vec![
            differential,
            plot("de_a", QuickPlot::Volcano),
            plot("de_a", QuickPlot::Ma),
            plot("de_a", QuickPlot::ResultsHeatmap),
            plot("de_b", QuickPlot::Volcano),
        ];
        step_mut(&mut analysis, GuidedStepId::Pathways)
            .unwrap()
            .requests = vec![enrich];
        analysis
    }

    #[test]
    fn input_checks_distinguish_originals_from_saved_results() {
        let mut analysis = ran_with(QuickEnrichMethod::ClusterProfiler);
        analysis.inputs.push(GuidedInput {
            bytes: None,
            file: "data/counts.csv".into(),
            role: GuidedInputRole::Counts,
            sha256: String::new(),
            source: "/raw/counts.csv".into(),
            downloaded: None,
            sample: None,
        });
        let load = |file: &str| QuickRequest::Load {
            file: file.into(),
            sheet: None,
            name: "counts".into(),
        };
        assert!(reads_input(&analysis, &load("data/counts.csv")));
        assert!(!reads_input(&analysis, &load("results/changed.csv")));
        assert!(reads_input(
            &analysis,
            &QuickRequest::ScRead {
                samples: Vec::new(),
            },
        ));
        assert!(!reads_input(
            &analysis,
            &QuickRequest::ScMarkers {
                input: "results/sc_clustered.rds".into(),
                table: "markers".into(),
            },
        ));
    }

    #[test]
    fn first_geo_load_prefers_annotation_to_opportunistic_symbols() {
        let load = |annotation| {
            load_geo_counts_request(
                "counts.tsv.gz".into(),
                "counts".into(),
                annotation,
                Some("mouse"),
            )
        };
        assert!(matches!(
            load(None),
            QuickRequest::LoadGeoCounts { annotation: None, fallback_organism: Some(organism), .. }
                if organism == "mouse"
        ));
        assert!(matches!(
            load(Some("annotation.tsv.gz")),
            QuickRequest::LoadGeoCounts { annotation: Some(file), fallback_organism: None, .. }
                if file == "annotation.tsv.gz"
        ));
    }

    #[test]
    fn geo_replay_loads_annotations_and_rebuilds_only_selected_package_labels() {
        let mut table = counts(QuickValues::Counts);
        table.gene = Some(Known::found("GeneID".into()));
        table.gene_ids = Some(Known::found(GeneIds::Entrez));
        let mut analysis = ran_with(QuickEnrichMethod::ClusterProfiler);
        analysis.geo_symbol_package = Some("org.Mm.eg.db".into());
        analysis.inputs.push(GuidedInput {
            bytes: None,
            file: table.file.clone(),
            role: GuidedInputRole::Counts,
            sha256: String::new(),
            source: "https://example.com/counts.tsv.gz".into(),
            downloaded: Some(GuidedDownload {
                accession: "GSE1".into(),
                genome: "GRCm39".into(),
                date: "2026-11-22".into(),
                sha256: String::new(),
                authors: None,
            }),
            sample: None,
        });
        let requests = |table: &QuickCardTable, analysis: &GuidedAnalysis| {
            counts_requests(table, analysis, Some("human"))
        };
        assert!(matches!(
            requests(&table, &analysis).as_slice(),
            [QuickRequest::LoadGeoCounts {
                annotation: None,
                fallback_organism: None,
                ..
            }]
        ));
        table.labels = Some(Known::found(GEO_SYMBOL_COLUMN.into()));
        assert!(matches!(
            requests(&table, &analysis).as_slice(),
            [
                QuickRequest::LoadGeoCounts { annotation: None, fallback_organism: None, .. },
                QuickRequest::Symbols { ids: GeneIds::Entrez, organism, output: Some(column), .. },
            ] if organism == "mouse" && column == GEO_SYMBOL_COLUMN
        ));

        analysis.inputs.push(GuidedInput {
            bytes: None,
            file: "data/annotation.tsv.gz".into(),
            role: GuidedInputRole::GeneAnnotation,
            sha256: String::new(),
            source: "https://example.com/annotation.tsv.gz".into(),
            downloaded: analysis.inputs[0].downloaded.clone(),
            sample: None,
        });
        assert!(matches!(
            requests(&table, &analysis).as_slice(),
            [QuickRequest::LoadGeoCounts { annotation: Some(file), fallback_organism: None, .. }]
                if file == "data/annotation.tsv.gz"
        ));
        table.labels = Some(Known::told("symbol".into()));
        assert!(matches!(
            requests(&table, &analysis).as_slice(),
            [
                QuickRequest::LoadGeoCounts { annotation: Some(_), fallback_organism: None, .. },
                QuickRequest::Symbols { output: Some(column), .. },
            ] if column == "symbol"
        ));
    }

    #[test]
    fn author_replay_uses_inline_symbols_or_rebuilds_package_symbols() {
        let mut table = counts(QuickValues::Counts);
        table.gene = Some(Known::found("EnsemblID".into()));
        table.gene_ids = Some(Known::found(GeneIds::Ensembl));
        table.labels = Some(Known::found(GEO_SYMBOL_COLUMN.into()));
        let mut analysis = ran_with(QuickEnrichMethod::ClusterProfiler);
        analysis.inputs.push(GuidedInput {
            bytes: None,
            file: table.file.clone(),
            role: GuidedInputRole::AuthorCounts,
            sha256: String::new(),
            source: "https://example.com/counts.tsv".into(),
            downloaded: Some(GuidedDownload {
                accession: "GSE1".into(),
                genome: String::new(),
                date: "2026-11-23".into(),
                sha256: String::new(),
                authors: Some(GuidedAuthorCounts {
                    files: Vec::new(),
                    matches: Vec::new(),
                    rounded_from: None,
                    gene_symbols: true,
                }),
            }),
            sample: None,
        });
        assert!(matches!(
            counts_requests(&table, &analysis, Some("mouse")).as_slice(),
            [QuickRequest::LoadGeoCounts {
                annotation: None,
                fallback_organism: None,
                ..
            }]
        ));

        analysis.inputs[0]
            .downloaded
            .as_mut()
            .unwrap()
            .authors
            .as_mut()
            .unwrap()
            .gene_symbols = false;
        analysis.geo_symbol_package = Some("org.Mm.eg.db".into());
        assert!(matches!(
            counts_requests(&table, &analysis, Some("human")).as_slice(),
            [
                QuickRequest::LoadGeoCounts { annotation: None, fallback_organism: None, .. },
                QuickRequest::Symbols { ids: GeneIds::Ensembl, organism, output: Some(column), .. },
            ] if organism == "mouse" && column == GEO_SYMBOL_COLUMN
        ));
    }

    fn status(analysis: &GuidedAnalysis, id: GuidedStepId) -> GuidedStatus {
        step(analysis, id).unwrap().status
    }

    #[test]
    fn new_cutoffs_replace_the_recorded_ones_and_outdate_over_representation_only() {
        let cutoffs = QuickCutoffs {
            padj: 0.01,
            lfc: 2.,
        };
        let mut ora = ran_with(QuickEnrichMethod::ClusterProfiler);
        let recorded = step(&ora, GuidedStepId::Changed).unwrap().requests.len();
        let plots = recut(&mut ora, cutoffs);
        assert_eq!(plots.len(), 4);
        for request in &step(&ora, GuidedStepId::Changed).unwrap().requests {
            let now = match request {
                QuickRequest::Differential { settings, .. } => settings.cutoffs,
                QuickRequest::Plot { settings, .. } => settings.cutoffs,
                other => unreachable!("{other:?}"),
            };
            assert_eq!(now, cutoffs);
        }
        // Drawn again, the plots replace the recorded ones.
        let changed = step_mut(&mut ora, GuidedStepId::Changed).unwrap();
        put_plots(changed, plots);
        assert_eq!(changed.requests.len(), recorded);
        assert_eq!(status(&ora, GuidedStepId::Changed), GuidedStatus::Done);
        assert_eq!(
            status(&ora, GuidedStepId::Pathways),
            GuidedStatus::OutOfDate
        );
        assert_eq!(status(&ora, GuidedStepId::Report), GuidedStatus::OutOfDate);

        // GSEA ranks every gene: the cutoffs don't change it.
        let mut gsea = ran_with(QuickEnrichMethod::Fgsea);
        recut(&mut gsea, cutoffs);
        assert_eq!(status(&gsea, GuidedStepId::Pathways), GuidedStatus::Done);
        assert_eq!(status(&gsea, GuidedStepId::Report), GuidedStatus::OutOfDate);

        assert_eq!(
            cutoffs_text(QuickCutoffs::default(), false),
            "Changed: adjusted p below 0.05 and more than 2-fold (|log2 fold change| above 1)."
        );
        assert_eq!(
            cutoffs_text(
                QuickCutoffs {
                    padj: 0.1,
                    lfc: 0.585
                },
                false
            ),
            "Changed: adjusted p below 0.1 and more than 1.5-fold (|log2 fold change| above 0.585)."
        );
    }

    /// Pathways says its comparisons once, before a run (Juanjose,
    /// 2026-12-16, pathways-plan): against one group as one line, more
    /// than three otherwise as a count with the list to show.
    #[test]
    fn pathways_say_their_comparisons_once() {
        use sandhill_proto::QuickComparison;
        let against = |pairs: &[(&str, &str)]| -> Vec<(QuickCardTable, QuickComparison)> {
            pairs
                .iter()
                .map(|(higher, lower)| {
                    (
                        counts(QuickValues::Counts),
                        QuickComparison {
                            higher: higher.to_string(),
                            lower: lower.to_string(),
                        },
                    )
                })
                .collect()
        };
        assert_eq!(pathways_comparisons(&[]), None);
        assert_eq!(
            pathways_comparisons(&against(&[("dexamethasone", "untreated")])),
            Some(("For dexamethasone vs untreated.".into(), None))
        );
        assert_eq!(
            pathways_comparisons(&against(&[
                ("N052611", "N61311"),
                ("N080611", "N61311"),
                ("N061011", "N61311")
            ])),
            Some((
                "For N052611, N080611 and N061011, each against N61311.".into(),
                None
            ))
        );
        let mixed = against(&[("a", "b"), ("c", "d"), ("e", "f"), ("g", "h")]);
        assert_eq!(
            pathways_comparisons(&mixed),
            Some((
                "For 4 comparisons.".into(),
                Some("For a vs b, c vs d, e vs f and g vs h.".into())
            ))
        );
    }

    /// The Bulk Guides' lines say each thing once (Juanjose, 2026-12-15,
    /// part 3 of `docs/design/find-changed-genes-plan.md`): the fold change
    /// once, and past two comparisons their count and the design's name,
    /// the whole list kept for Show all.
    #[test]
    fn the_bulk_lines_say_the_comparisons_and_cutoffs_once() {
        use crate::quick::differential::summary_title;
        assert_eq!(
            cutoffs_line(QuickCutoffs::default(), false),
            "Changed: adjusted p below 0.05 and more than 2-fold."
        );
        assert_eq!(
            cutoffs_line(
                QuickCutoffs {
                    padj: 0.1,
                    lfc: 0.585
                },
                false
            ),
            "Changed: adjusted p below 0.1 and more than 1.5-fold."
        );
        assert_eq!(
            cutoffs_line(QuickCutoffs::default(), true),
            "Changed: adjusted p below 0.05."
        );

        let mut table = counts(QuickValues::Counts);
        table.gene = Some(Known::found("gene".to_string()));
        let lines = ["A", "B", "C"];
        let mut treatment = Vec::new();
        let mut cell_line = Vec::new();
        let mut samples = Vec::new();
        for (group, prefix) in [("untreated", "u"), ("dexamethasone", "d")] {
            for line in lines {
                for rep in 1..=2 {
                    let sample = format!("{prefix}{line}{rep}");
                    samples.push(sample.clone());
                    treatment.push((sample.clone(), group.to_string()));
                    cell_line.push((sample, line.to_string()));
                }
            }
        }
        table.samples = Some(Known::found(samples));
        let card = QuickCard {
            factors: Some(Known::told(vec![
                QuickFactor::from_pairs("treatment".into(), treatment),
                QuickFactor::from_pairs("cell_line".into(), cell_line),
            ])),
            ..QuickCard::default()
        };
        let form = DeForm {
            second: Some("cell_line".into()),
            ..DeForm::default()
        };
        let request = form
            .request(&card, &table, "", "", &mut Vec::new())
            .expect("the first design runs");
        let title = summary_title(&form, &card, &table);
        assert_eq!(
            title.as_deref(),
            Some("dexamethasone vs untreated within each cell_line")
        );
        let (said, all) = comparisons_line(&request, title.as_deref()).unwrap();
        assert_eq!(
            said,
            "3 comparisons: dexamethasone vs untreated within each cell_line."
        );
        assert_eq!(
            all.as_deref(),
            Some(
                "Compares dexamethasone_A vs untreated_A, dexamethasone_B vs untreated_B and dexamethasone_C vs untreated_C."
            )
        );
        // One comparison: the list is the line.
        let one = DeForm::default()
            .request(&card, &table, "", "", &mut Vec::new())
            .unwrap();
        assert_eq!(
            comparisons_line(&one, None),
            Some(("Compares dexamethasone vs untreated.".to_string(), None))
        );
    }

    #[test]
    fn a_peaks_guide_says_find_changed_regions_in_its_sample_checks() {
        let one = QuickFactor {
            name: "Group".into(),
            levels: vec!["GM12878".into()],
            assignments: ["c1", "c2", "c3", "t1", "t2", "t3"]
                .map(|s| (s.to_owned(), "GM12878".to_owned()))
                .to_vec(),
        };
        let mut checks = sample_checks(Some(&counts(QuickValues::Counts)), &[one], &[]);
        super::said_as_regions(&mut checks);
        assert!(
            checks.iter().any(|c| c.text
                == "Finding changed regions needs at least two groups in Group to compare."),
            "{checks:?}"
        );
        assert!(
            checks.iter().all(|c| !c.text.contains("genes")),
            "{checks:?}"
        );
    }
}
