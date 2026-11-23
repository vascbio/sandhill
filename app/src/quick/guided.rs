//! A guided analysis made by Start an Analysis (Juanjose, 2026-11-21;
//! `docs/design/guided-analysis-plan.md`, section 3): its record
//! (`.sandhill/analysis.json`), the checks of its samples, and its steps,
//! run as Explore templates in the project's R session. Each step first
//! loads its input again from the files in `data/` and `results/`, so what
//! the user does in the Console never changes what a step works on. The
//! Guide draws it (`view::quick::guided`).

use gpui_kit::*;
use sandhill_proto::{
    Call, GEO_SYMBOL_COLUMN, GuidedAnalysis, GuidedCheck, GuidedInputRole, GuidedLeftOut,
    GuidedOutcome, GuidedReportWritten, GuidedStatus, GuidedStep, GuidedStepId, Known,
    QuickCardTable, QuickComparison, QuickCutoffs, QuickFactor, QuickPlot, QuickRequest,
    QuickResult, QuickTableKind, QuickValues,
};

use super::links;
use super::pathways::{enrich_runs, found_any, plot_request, result_plots};
use super::{add_differential_table, factors, merge, replay_symbols_request, settings, usable};
use crate::workbench::Workbench;

/// The GEO annotation kept beside the ready count table, when available.
pub(super) fn geo_annotation(analysis: &GuidedAnalysis) -> Option<&str> {
    analysis
        .inputs
        .iter()
        .find(|i| i.role == GuidedInputRole::GeneAnnotation)
        .map(|i| i.file.as_str())
}

pub(super) fn load_geo_counts_request(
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

pub(crate) fn step(analysis: &GuidedAnalysis, id: GuidedStepId) -> Option<&GuidedStep> {
    analysis.steps.iter().find(|s| s.id == id)
}

pub(super) fn step_mut(analysis: &mut GuidedAnalysis, id: GuidedStepId) -> Option<&mut GuidedStep> {
    analysis.steps.iter_mut().find(|s| s.id == id)
}

/// Done, with or without a warning.
pub(crate) fn finished(status: GuidedStatus) -> bool {
    matches!(status, GuidedStatus::Done | GuidedStatus::Warning)
}

#[derive(Clone, Copy)]
pub(crate) struct DirectionalCounts {
    pub up: u64,
    pub down: u64,
    pub total: u64,
}

impl DirectionalCounts {
    pub(crate) fn pair(up: u64, down: u64) -> Self {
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

pub(crate) fn bulk_counts(step: &GuidedStep, table: &str) -> Option<DirectionalCounts> {
    let row = step.facts["comparisons"]
        .as_array()?
        .iter()
        .find(|row| row["table"].as_str() == Some(table))?;
    directional(&row["counts"])
}

pub(crate) fn count(n: u64) -> String {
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
pub(crate) fn step_summary(step: &GuidedStep, samples: Option<String>, purpose: &str) -> String {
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

/// The step the Guide opens: the one asked for, else the first not done.
pub(crate) fn open_step(
    analysis: &GuidedAnalysis,
    asked: Option<GuidedStepId>,
) -> Option<GuidedStepId> {
    asked
        .filter(|id| analysis.steps.iter().any(|s| s.id == *id))
        .or_else(|| {
            analysis
                .steps
                .iter()
                .find(|s| !finished(s.status))
                .map(|s| s.id)
        })
        .or_else(|| analysis.steps.last().map(|step| step.id))
}

/// A step changed: the steps after it that ran are out of date.
pub(crate) fn outdate_after(analysis: &mut GuidedAnalysis, id: GuidedStepId) {
    let Some(at) = analysis.steps.iter().position(|s| s.id == id) else {
        return;
    };
    for later in &mut analysis.steps[at + 1..] {
        if finished(later.status) {
            later.status = GuidedStatus::OutOfDate;
        }
    }
}

/// The step that comes after `id`.
fn next_step(analysis: &GuidedAnalysis, id: GuidedStepId) -> Option<GuidedStepId> {
    let at = analysis.steps.iter().position(|s| s.id == id)?;
    analysis.steps.get(at + 1).map(|s| s.id)
}

pub(super) fn check(outcome: GuidedOutcome, text: impl Into<String>) -> GuidedCheck {
    GuidedCheck {
        outcome,
        text: text.into(),
    }
}

/// The checks of the first step: raw counts, at least two samples in each
/// group of the first factor (the one compared), and no other factor the
/// same as the groups. `left_out` samples don't count.
pub(crate) fn sample_checks(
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
        let listed: Vec<String> = sizes
            .iter()
            .map(|(level, n)| format!("{level} ({n})"))
            .collect();
        checks.push(check(
            GuidedOutcome::Pass,
            format!(
                "{} groups: {}. {} is the reference, the group the others are compared with; move another group to the top to change it.",
                sizes.len(),
                listed.join(", "),
                groups.levels[0]
            ),
        ));
    }
    checks
}

/// The groups as the report gives them: `control: c1, c2; treated: t1, t2`,
/// then any other factor. Changing them makes the later steps out of date.
pub(crate) fn groups_text(factors: &[QuickFactor], left_out: &[String]) -> String {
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
pub(crate) fn cutoffs_text(cutoffs: QuickCutoffs, omnibus: bool) -> String {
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

/// New cutoffs once Find Changed Genes ran, without running DESeq2 again:
/// its recorded Differential and plot requests take them; returns the
/// plots to draw again. Pathways is out of date when it ran
/// over-representation (GSEA ranks every gene, cutoffs or not), and the
/// report when it was written.
pub(crate) fn recut(analysis: &mut GuidedAnalysis, cutoffs: QuickCutoffs) -> Vec<QuickRequest> {
    let Some(changed) = step_mut(analysis, GuidedStepId::Changed).filter(|s| finished(s.status))
    else {
        return Vec::new();
    };
    for request in &mut changed.requests {
        match request {
            QuickRequest::Differential { settings, .. } => settings.cutoffs = cutoffs,
            QuickRequest::Plot {
                plot: QuickPlot::Volcano | QuickPlot::Ma | QuickPlot::ResultsHeatmap,
                settings,
                ..
            } => settings.cutoffs = cutoffs,
            _ => {}
        }
    }
    let plots = changed
        .requests
        .iter()
        .filter(|r| {
            matches!(
                r,
                QuickRequest::Plot {
                    plot: QuickPlot::Volcano | QuickPlot::Ma | QuickPlot::ResultsHeatmap,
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
    if let Some(report) = step_mut(analysis, GuidedStepId::Report)
        && finished(report.status)
    {
        report.status = GuidedStatus::OutOfDate;
    }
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
pub(crate) fn comparison_label(c: &QuickComparison) -> String {
    format!("{} vs {}", c.higher, c.lower)
}

/// "a", "a and b", "a, b and c".
pub(super) fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// What Find Changed Genes will compare, said before it runs (Juanjose,
/// 2026-11-21): "Compares metastasis vs control and GBM vs control."
pub(crate) fn comparisons_text(request: &QuickRequest) -> Option<String> {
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

/// What a pathway step runs for: "For metastasis vs control and GBM vs
/// control."
pub(crate) fn pathways_text(results: &[(QuickCardTable, QuickComparison)]) -> Option<String> {
    let pairs: Vec<String> = results.iter().map(|(_, c)| comparison_label(c)).collect();
    (!pairs.is_empty()).then(|| format!("For {}.", listed(&pairs)))
}

/// Whether a request reads one of the original inputs, not a saved result.
fn reads_input(analysis: &GuidedAnalysis, request: &QuickRequest) -> bool {
    match request {
        QuickRequest::Load { file, .. } | QuickRequest::Sheets { file } => {
            analysis.inputs.iter().any(|input| input.file == *file)
        }
        QuickRequest::LoadGeoCounts { .. } => true,
        QuickRequest::ScRead { .. } | QuickRequest::ScQuality { .. } => true,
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

fn quality_requests(quick: &super::Quick, table: &QuickCardTable) -> [QuickRequest; 5] {
    let mut settings = settings(&quick.card, table, "");
    let left_out = super::samples::left_out(quick);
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
        QuickRequest::Quality {
            table: table.name.clone(),
            settings: Box::new(settings),
        },
    ]
}

fn changed_request(
    quick: &super::Quick,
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
    }
    Some(request)
}

impl Workbench {
    /// The count table on the card: the input in `data/`.
    pub(crate) fn guided_counts(&self) -> Option<&QuickCardTable> {
        let quick = self.quick.as_ref()?;
        let analysis = quick.analysis.as_ref()?;
        let file = &analysis.inputs.iter().find(|i| i.role.is_counts())?.file;
        quick.card.tables.iter().find(|t| &t.file == file)
    }

    /// Samples the user left out, with their reasons in the record.
    pub(crate) fn guided_left_out(&self) -> Vec<String> {
        self.quick
            .as_ref()
            .and_then(|q| q.analysis.as_ref())
            .map(left_out_after_quality)
            .unwrap_or_default()
    }

    pub(crate) fn guided_set_samples_kept(
        &mut self,
        samples: Vec<String>,
        kept: bool,
        cx: &mut Context<Self>,
    ) -> Vec<String> {
        let mut excluded = Vec::new();
        self.guided_update(
            |analysis| excluded = set_samples_kept(analysis, samples, kept),
            cx,
        );
        excluded
    }

    pub(crate) fn quick_finish_sample_reason(&mut self, cx: &mut Context<Self>) {
        let Some(quick) = &mut self.quick else { return };
        if !matches!(
            quick.sample_edit,
            Some(super::samples::SampleEdit::Reason(_))
        ) {
            return;
        }
        let Some(super::samples::SampleEdit::Reason(samples)) = quick.sample_edit.take() else {
            return;
        };
        let reason = self.quick_input(|inputs| &inputs.factor, cx);
        let reason = reason.trim();
        cx.notify();
        if reason.is_empty() {
            return;
        }
        self.guided_update(
            |analysis| {
                if let Some(step) = step_mut(analysis, GuidedStepId::Samples) {
                    for left in &mut step.left_out {
                        if samples.contains(&left.sample) {
                            left.reason = reason.to_owned();
                        }
                    }
                }
            },
            cx,
        );
    }

    pub(crate) fn guided_sample_checks(&self) -> Vec<GuidedCheck> {
        let Some(quick) = &self.quick else {
            return Vec::new();
        };
        sample_checks(
            self.guided_counts(),
            factors(&quick.card),
            &self.guided_left_out(),
        )
    }

    /// Opens a step in the Guide.
    pub(crate) fn guided_open(&mut self, id: GuidedStepId, cx: &mut Context<Self>) {
        if let Some(quick) = self.quick_mut() {
            quick.step_open = Some(id);
            quick.guide_choices = None;
            quick.error = None;
        }
        if id == GuidedStepId::Samples {
            self.sc_maybe_read(cx);
        }
        cx.notify();
    }

    pub(super) fn guided_update(
        &mut self,
        f: impl FnOnce(&mut GuidedAnalysis),
        cx: &mut Context<Self>,
    ) {
        let Some(analysis) = self.quick_mut().and_then(|q| q.analysis.as_mut()) else {
            return;
        };
        f(analysis);
        self.guided_save(cx);
    }

    fn guided_save(&mut self, cx: &mut Context<Self>) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project.clone()) else {
            return;
        };
        let Some(analysis) = self.quick.as_ref().and_then(|q| q.analysis.clone()) else {
            return;
        };
        let saved =
            daemon.call_in_order::<serde_json::Value>(Call::GuidedSave { project, analysis });
        cx.spawn(async move |this, cx| {
            if let Err(err) = saved.await {
                this.update(cx, |this, cx| {
                    if let Some(quick) = this.quick_mut() {
                        quick.error = Some(format!("The analysis can't be saved: {err:#}"));
                    }
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    /// Runs `requests` one after another in the project's R session, then
    /// `done` with what each returned. The first failure stops them and
    /// shows in the Guide.
    pub(super) fn guided_run(
        &mut self,
        step_id: Option<GuidedStepId>,
        busy: &str,
        requests: Vec<QuickRequest>,
        done: impl FnOnce(
            &mut Workbench,
            Vec<QuickRequest>,
            Vec<QuickResult>,
            &mut Window,
            &mut Context<Workbench>,
        ) + 'static,
        cx: &mut Context<Self>,
    ) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project.clone()) else {
            return;
        };
        let Some(quick) = self.quick_mut() else {
            return;
        };
        if quick.links.locating.is_some() {
            return;
        }
        let check_inputs = quick.analysis.as_ref().is_some_and(|analysis| {
            requests
                .iter()
                .any(|request| reads_input(analysis, request))
        });
        let (Some(session), None) = (quick.loaded_in.clone(), &quick.busy) else {
            if quick.loaded_in.is_none() {
                quick.error = Some("R isn't ready yet. Wait for the tables to load.".into());
                cx.notify();
            }
            return;
        };
        quick.busy = Some(busy.into());
        quick.error = None;
        quick.sentence = None;
        let handle = self.window_handle;
        let generation = self.generation;
        let started = std::time::Instant::now();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let inputs = if check_inputs {
                Some(links::check(&daemon, &project).await)
            } else {
                None
            };
            let blocked = inputs.as_ref().is_some_and(links::blocked);
            let mut results = Vec::new();
            let mut failed = None;
            if !blocked {
                for request in &requests {
                    let run = daemon.call::<QuickResult>(Call::QuickRun {
                        session: session.clone(),
                        project: project.clone(),
                        request: request.clone(),
                        guided_step: step_id,
                    });
                    match run.await {
                        Ok(result) => results.push(result),
                        Err(err) => {
                            failed = Some(format!("{err:#}"));
                            break;
                        }
                    }
                }
            }
            cx.update_window(handle, |_, window, cx| {
                this.update(cx, |this, cx| {
                    if this.generation != generation || this.project.as_deref() != Some(&project) {
                        return;
                    }
                    let Some(quick) = this.quick_mut() else {
                        return;
                    };
                    if quick.loaded_in.as_deref() != Some(&session) {
                        return;
                    }
                    quick.busy = None;
                    if let Some(inputs) = inputs {
                        quick.links.update(inputs);
                    }
                    if blocked {
                        cx.notify();
                        return;
                    }
                    quick.made = true;
                    if let Some(id) = step_id {
                        this.invalidate_guide_figures(id, cx);
                        if failed.is_none() {
                            this.remember_guide_figure_runs(id, &results);
                        }
                    }
                    match failed {
                        Some(err) => {
                            if let Some(quick) = this.quick_mut() {
                                quick.error = Some(err);
                            }
                        }
                        None => {
                            done(this, requests, results, window, cx);
                            if let Some(id) = step_id
                                && this.quick.as_ref().is_some_and(|quick| {
                                    quick.error.is_none()
                                        && quick
                                            .analysis
                                            .as_ref()
                                            .and_then(|a| step(a, id))
                                            .is_some_and(|step| finished(step.status))
                                })
                            {
                                let seconds = started.elapsed().as_secs_f64().round().max(1.);
                                this.post_notice(
                                    format!("{} finished in {seconds:.0} s", id.label()),
                                    cx,
                                );
                            }
                        }
                    }
                    cx.notify();
                })
                .ok();
            })
            .ok();
        })
        .detach();
    }

    /// Loads the count table again from `data/`, so a step never works on
    /// what the Console changed, and restores the labels saved on the card.
    fn guided_load_counts(&self) -> Option<(Vec<QuickRequest>, QuickCardTable)> {
        let table = self.guided_counts()?.clone();
        let quick = self.quick.as_ref()?;
        let analysis = quick.analysis.as_ref()?;
        let organism = quick.card.organism.as_ref().and_then(Known::usable);
        let requests = counts_requests(&table, analysis, organism.map(String::as_str));
        Some((requests, table))
    }

    /// Replay one quality plot without changing the recorded result.
    pub(crate) fn guided_draw_quality_plot(&mut self, plot: QuickPlot, cx: &mut Context<Self>) {
        let Some(quality) = self
            .quick
            .as_ref()
            .and_then(|q| q.analysis.as_ref())
            .and_then(|analysis| step(analysis, GuidedStepId::Quality))
        else {
            return;
        };
        let Some(request) = quality
            .requests
            .iter()
            .find(
                |request| matches!(request, QuickRequest::Plot { plot: kind, .. } if *kind == plot),
            )
            .cloned()
        else {
            return;
        };
        let Some((mut requests, _)) = self.guided_load_counts() else {
            return self.guided_fail("The count table hasn't loaded yet.", cx);
        };
        requests.push(request);
        self.guided_run(
            None,
            "Drawing the plot...",
            requests,
            |_, _, _, _, _| {},
            cx,
        );
    }

    /// Gene symbols added to or taken from the count table: the steps that
    /// name genes (changed genes onward) are out of date.
    pub(crate) fn guided_labels_changed(&mut self, table: &str, cx: &mut Context<Self>) {
        if self.guided_counts().is_some_and(|t| t.name == table) {
            self.guided_update(
                |analysis| outdate_after(analysis, GuidedStepId::Quality),
                cx,
            );
        }
    }

    pub(super) fn guided_fail(&mut self, message: &str, cx: &mut Context<Self>) {
        if let Some(quick) = self.quick_mut() {
            quick.error = Some(message.into());
        }
        cx.notify();
    }

    /// Step 1's Continue: the groups as they are now, checked.
    pub(crate) fn guided_continue_samples(&mut self, cx: &mut Context<Self>) {
        let checks = self.guided_sample_checks();
        if checks.is_empty() || checks.iter().any(|c| c.outcome == GuidedOutcome::Fail) {
            return;
        }
        self.quick_finish_sample_reason(cx);
        let Some(quick) = &self.quick else {
            return;
        };
        let groups = groups_text(factors(&quick.card), &self.guided_left_out());
        let warning = checks.iter().any(|c| c.outcome == GuidedOutcome::Warning);
        self.guided_update(
            |analysis| {
                let changed = step(analysis, GuidedStepId::Samples)
                    .is_some_and(|s| s.methods.as_deref() != Some(groups.as_str()));
                if let Some(samples) = step_mut(analysis, GuidedStepId::Samples) {
                    samples.status = if warning {
                        GuidedStatus::Warning
                    } else {
                        GuidedStatus::Done
                    };
                    samples.sentence = checks
                        .iter()
                        .find(|c| c.outcome == GuidedOutcome::Pass)
                        .map(|c| c.text.clone());
                    samples.checks = checks;
                    samples.methods = Some(groups);
                }
                if changed {
                    outdate_after(analysis, GuidedStepId::Samples);
                }
            },
            cx,
        );
        self.guided_open_next(GuidedStepId::Samples, cx);
    }

    pub(crate) fn guided_open_next(&mut self, id: GuidedStepId, cx: &mut Context<Self>) {
        let Some(quick) = self.quick_mut() else {
            return;
        };
        let next = quick.analysis.as_ref().and_then(|a| next_step(a, id));
        quick.step_open = next;
        quick.guide_choices = None;
        cx.notify();
    }

    /// Step 2: library sizes, count distribution, PCA, sample correlation, and their checks.
    pub(crate) fn guided_run_quality(&mut self, cx: &mut Context<Self>) {
        let Some((mut requests, table)) = self.guided_load_counts() else {
            return self.guided_fail("The count table hasn't loaded yet.", cx);
        };
        let Some(quick) = &self.quick else {
            return;
        };
        requests.extend(quality_requests(quick, &table));
        self.guided_run(
            Some(GuidedStepId::Quality),
            "Checking the samples…",
            requests,
            |this, requests, mut results, _, cx| {
                let quality = results.pop().unwrap_or_default();
                let checks: Vec<GuidedCheck> =
                    serde_json::from_value(quality.facts["checks"].clone()).unwrap_or_default();
                let warning = checks.iter().any(|c| c.outcome != GuidedOutcome::Pass);
                let figures = results
                    .into_iter()
                    .flat_map(|result| result.figures)
                    .collect();
                this.guided_update(
                    |analysis| {
                        if let Some(step) = step_mut(analysis, GuidedStepId::Quality) {
                            step.status = if warning {
                                GuidedStatus::Warning
                            } else {
                                GuidedStatus::Done
                            };
                            step.requests = requests;
                            step.set_figures(figures);
                            step.checks = checks;
                            step.sentence = quality.sentence;
                            step.methods = quality.facts["methods"].as_str().map(str::to_string);
                            step.facts = quality.facts;
                        }
                        outdate_after(analysis, GuidedStepId::Quality);
                    },
                    cx,
                );
            },
            cx,
        );
    }

    /// Leaves a sample out of the steps after the quality check, with the
    /// user's reason, which the report gives.
    pub(crate) fn guided_leave_out(
        &mut self,
        sample: String,
        reason: String,
        cx: &mut Context<Self>,
    ) {
        let reason = reason.trim().to_string();
        if reason.is_empty() {
            return self.guided_fail("Say why it is left out: the report gives the reason.", cx);
        }
        if self.quick.as_ref().is_some_and(|quick| {
            super::samples::left_out(quick)
                .iter()
                .any(|left| left.sample == sample)
        }) {
            return;
        }
        self.guided_update(
            |analysis| {
                if let Some(step) = step_mut(analysis, GuidedStepId::Quality) {
                    step.left_out.retain(|l| l.sample != sample);
                    step.left_out.push(GuidedLeftOut { sample, reason });
                }
                outdate_after(analysis, GuidedStepId::Quality);
            },
            cx,
        );
    }

    pub(crate) fn guided_put_back(&mut self, sample: String, cx: &mut Context<Self>) {
        self.guided_update(
            |analysis| {
                if let Some(step) = step_mut(analysis, GuidedStepId::Quality) {
                    step.left_out.retain(|l| l.sample != sample);
                }
                outdate_after(analysis, GuidedStepId::Quality);
            },
            cx,
        );
    }

    /// What Find Changed Genes runs: the card's design (DESeq2 at first),
    /// without the samples left out; `None` until the choices are complete.
    pub(crate) fn guided_changed_request(
        &self,
        table: &QuickCardTable,
        taken: &mut Vec<String>,
        cx: &App,
    ) -> Option<QuickRequest> {
        let quick = self.quick.as_ref()?;
        let formula = self.quick_input(|i| &i.formula, cx);
        let reduced = self.quick_input(|i| &i.reduced, cx);
        changed_request(
            quick,
            table,
            &formula,
            &reduced,
            &self.guided_left_out(),
            taken,
        )
    }

    /// Step 3: Find Changed Genes, then draw the plots for each comparison.
    pub(crate) fn guided_run_changed(&mut self, cx: &mut Context<Self>) {
        let Some((mut requests, table)) = self.guided_load_counts() else {
            return self.guided_fail("The count table hasn't loaded yet.", cx);
        };
        let Some(quick) = &self.quick else {
            return;
        };
        let mut taken: Vec<String> = quick
            .card
            .tables
            .iter()
            .map(|t| t.name.clone())
            .chain(quick.outputs.iter().map(|(n, _)| n.clone()))
            .collect();
        let Some(request) = self.guided_changed_request(&table, &mut taken, cx) else {
            return self.guided_fail("Choose which groups to compare under Change… first.", cx);
        };
        requests.push(request);
        let gene_ids = usable(&table.gene_ids);
        self.guided_run(
            Some(GuidedStepId::Changed),
            "Finding changed genes…",
            requests,
            move |this, requests, mut results, _, cx| {
                let result = results.pop().unwrap_or_default();
                let outputs: Vec<String> = result
                    .differential
                    .iter()
                    .map(|d| d.table.file.clone())
                    .collect();
                // The results tables, one per comparison; not the normalized one.
                let compared: Vec<(String, String)> = result
                    .differential
                    .iter()
                    .filter_map(|d| {
                        let c = d.info.comparison.as_ref()?.usable()?;
                        Some((d.table.name.clone(), comparison_label(c)))
                    })
                    .collect();
                if let Some(quick) = this.quick_mut() {
                    for output in result.differential {
                        add_differential_table(quick, output, gene_ids);
                    }
                }
                this.quick_save_card(cx);
                let methods = result.facts["methods"].as_str().map(str::to_string);
                let checks = this.guided_sample_checks();
                this.guided_update(
                    |analysis| {
                        if let Some(step) = step_mut(analysis, GuidedStepId::Changed) {
                            step.status = GuidedStatus::Done;
                            step.requests = requests;
                            step.outputs = outputs;
                            step.set_figures(Vec::new());
                            step.sentence = result.sentence;
                            step.methods = methods;
                            step.facts = result.facts;
                            step.checks = checks;
                        }
                        outdate_after(analysis, GuidedStepId::Changed);
                    },
                    cx,
                );
                let plots = this.guided_changed_plots(compared);
                this.guided_plots_into(GuidedStepId::Changed, plots, false, cx);
            },
            cx,
        );
    }

    /// Plot requests for each results table that was made.
    fn guided_changed_plots(&self, tables: Vec<(String, String)>) -> Vec<(QuickRequest, String)> {
        let Some(quick) = &self.quick else {
            return Vec::new();
        };
        let mut plots = Vec::new();
        for (table, label) in tables {
            let Some(card_table) = quick.card.tables.iter().find(|t| t.name == table) else {
                continue;
            };
            let settings = settings(&quick.card, card_table, "");
            for plot in [QuickPlot::Volcano, QuickPlot::Ma, QuickPlot::ResultsHeatmap] {
                if plot == QuickPlot::Ma && settings.mean.is_none() {
                    continue;
                }
                plots.push((
                    QuickRequest::Plot {
                        plot,
                        settings: Box::new(settings.clone()),
                        table: table.clone(),
                        output: None,
                    },
                    label.clone(),
                ));
            }
        }
        plots
    }

    /// Draws each `(plot request, what it shows)` and records them as the
    /// step's `plot` requests, so the report draws them too; with
    /// `step_sentence`, what they say becomes the step's sentence. One run
    /// for them all: a second can't start while the first draws.
    fn guided_plots_into(
        &mut self,
        id: GuidedStepId,
        plots: Vec<(QuickRequest, String)>,
        step_sentence: bool,
        cx: &mut Context<Self>,
    ) {
        let (requests, labels): (Vec<QuickRequest>, Vec<String>) = plots.into_iter().unzip();
        if requests.is_empty() {
            return;
        }
        self.guided_run(
            Some(id),
            "Drawing the plots…",
            requests,
            move |this, requests, results, _, cx| {
                let mut said = Vec::new();
                let mut facts = Vec::new();
                let mut figures = Vec::new();
                for ((request, label), result) in requests.iter().zip(labels).zip(results) {
                    figures.extend(result.figures);
                    let QuickRequest::Plot { plot, table, .. } = request else {
                        continue;
                    };
                    if id != GuidedStepId::Changed || *plot == QuickPlot::Volcano {
                        if let Some(sentence) = result.sentence {
                            said.push(format!("{label}: {sentence}"));
                        }
                        if id == GuidedStepId::Changed {
                            facts.push(serde_json::json!({"table": table, "counts": result.facts}));
                        }
                    }
                }
                let said = (!said.is_empty()).then(|| said.join(" "));
                if let Some(quick) = this.quick_mut() {
                    quick.sentence.clone_from(&said);
                }
                this.guided_update(
                    |analysis| {
                        if let Some(step) = step_mut(analysis, id) {
                            put_plots(step, requests);
                            step.set_figures(figures);
                            if id == GuidedStepId::Changed {
                                step.facts["comparisons"] = serde_json::Value::Array(facts);
                            }
                            if step_sentence && said.is_some() {
                                step.sentence = said;
                            }
                        }
                    },
                    cx,
                );
            },
            cx,
        );
    }

    /// New cutoffs from the Changed genes step: kept on the card for the
    /// next run. Once the step ran, DESeq2 isn't run again: its recorded
    /// requests take the cutoffs, the plots are drawn again and say
    /// the step's sentence, and the steps that used them are out of date.
    pub(crate) fn guided_change_cutoffs(&mut self, cutoffs: QuickCutoffs, cx: &mut Context<Self>) {
        let Some(quick) = self.quick_mut() else {
            return;
        };
        quick.open = None;
        if quick.card.cutoffs == cutoffs {
            return cx.notify();
        }
        quick.card.cutoffs = cutoffs;
        let requests = quick
            .analysis
            .as_mut()
            .map(|analysis| recut(analysis, cutoffs))
            .unwrap_or_default();
        self.quick_save_card(cx);
        self.guided_save(cx);
        let plots = requests
            .into_iter()
            .map(|request| {
                let label = match &request {
                    QuickRequest::Plot {
                        table, settings, ..
                    } => settings
                        .comparison
                        .as_ref()
                        .map_or_else(|| table.clone(), comparison_label),
                    _ => String::new(),
                };
                (request, label)
            })
            .collect();
        self.guided_plots_into(GuidedStepId::Changed, plots, true, cx);
    }

    /// The results tables step 3 wrote, one per comparison in its order, as
    /// loaded on the card, with what each compares.
    pub(crate) fn guided_results(&self) -> Vec<(QuickCardTable, QuickComparison)> {
        let Some(quick) = &self.quick else {
            return Vec::new();
        };
        let Some(changed) = quick
            .analysis
            .as_ref()
            .and_then(|a| step(a, GuidedStepId::Changed))
            .filter(|s| finished(s.status))
        else {
            return Vec::new();
        };
        changed
            .outputs
            .iter()
            .filter_map(|file| {
                let table = quick.card.tables.iter().find(|t| &t.file == file)?;
                let c = table.differential.as_ref()?.comparison.as_ref()?.usable()?;
                Some((table.clone(), c.clone()))
            })
            .collect()
    }

    /// Step 4: Find Enriched Pathways for each comparison's results, with
    /// the choices on the card, then draw each result's plots.
    pub(crate) fn guided_run_pathways(&mut self, cx: &mut Context<Self>) {
        let results = self.guided_results();
        if results.is_empty() {
            return self.guided_fail("Find changed genes first.", cx);
        }
        let mut taken = self.quick_enrich_taken();
        let mut requests = Vec::new();
        for (table, _) in &results {
            let enrich = match self.quick_enrich_request(table, &taken, cx) {
                Ok(request) => request,
                Err(message) => return self.guided_fail(message, cx),
            };
            if let QuickRequest::Enrich { settings, .. } = &enrich {
                taken.push(settings.object.clone());
                taken.extend(settings.tables.iter().cloned());
            }
            // Each comparison's table loads again from results/ first.
            requests.push(QuickRequest::Load {
                file: table.file.clone(),
                sheet: None,
                name: table.name.clone(),
            });
            requests.push(enrich);
        }
        let comparisons: Vec<QuickComparison> = results.into_iter().map(|(_, c)| c).collect();
        self.guided_run(
            Some(GuidedStepId::Pathways),
            "Finding enriched pathways…",
            requests,
            move |this, requests, results, _, cx| {
                let mut said = Vec::new();
                let mut outputs = Vec::new();
                let mut facts = Vec::new();
                let mut plots = Vec::new();
                let mut methods = None;
                let enriched = requests
                    .iter()
                    .zip(results)
                    .filter_map(|(request, result)| match request {
                        QuickRequest::Enrich { settings, .. } => Some((settings, result)),
                        _ => None,
                    });
                for ((settings, result), c) in enriched.zip(&comparisons) {
                    let label = comparison_label(c);
                    if let Some(sentence) = &result.sentence {
                        said.push(format!("{label}: {sentence}"));
                    }
                    outputs.extend(result.tables.iter().map(|t| t.file.clone()));
                    outputs.push(format!("{}/{}.rds", settings.directory, settings.object));
                    if methods.is_none() {
                        methods = result.facts["methods"].as_str().map(str::to_string);
                    }
                    this.quick_keep_gmt(&result);
                    if found_any(&result) {
                        plots.extend(
                            result_plots(settings.choices.method)
                                .iter()
                                .map(|&plot| (plot_request(plot, settings), label.clone())),
                        );
                    }
                    facts.push(
                        serde_json::json!({"table": settings.object, "counts": result.facts}),
                    );
                    this.guided_add_tables(result.tables, cx);
                }
                this.guided_update(
                    |analysis| {
                        if let Some(step) = step_mut(analysis, GuidedStepId::Pathways) {
                            step.status = GuidedStatus::Done;
                            step.requests = requests;
                            step.outputs = outputs;
                            step.set_figures(Vec::new());
                            step.sentence = (!said.is_empty()).then(|| said.join(" "));
                            step.methods = methods;
                            step.facts = serde_json::json!({"comparisons": facts});
                        }
                        outdate_after(analysis, GuidedStepId::Pathways);
                    },
                    cx,
                );
                this.guided_plots_into(GuidedStepId::Pathways, plots, false, cx);
            },
            cx,
        );
    }

    /// Puts the tables a run made on the card; returns those with rows.
    pub(super) fn guided_add_tables(
        &mut self,
        tables: impl IntoIterator<Item = sandhill_proto::QuickTable>,
        cx: &mut Context<Self>,
    ) -> Vec<String> {
        let Some(quick) = self.quick_mut() else {
            return Vec::new();
        };
        let mut made = Vec::new();
        for table in tables {
            merge(&mut quick.card, &table);
            quick.tables.retain(|t| t.name != table.name);
            if table.rows > 0 {
                made.push(table.name.clone());
            }
            quick.tables.push(table);
        }
        self.quick_save_card(cx);
        made
    }

    /// Step 5: writes `report.qmd`, and with `render` its HTML.
    pub(crate) fn guided_report(&mut self, render: bool, cx: &mut Context<Self>) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project.clone()) else {
            return;
        };
        let Some(quick) = self.quick_mut() else {
            return;
        };
        if quick.busy.is_some() || quick.links.locating.is_some() {
            return;
        }
        quick.busy = Some(
            if render {
                "Making the report with Quarto…"
            } else {
                "Writing the report…"
            }
            .into(),
        );
        quick.error = None;
        let check_inputs = render && quick.analysis.is_some();
        let generation = self.generation;
        cx.notify();
        cx.spawn(async move |this, cx| {
            // Writing the source does not read the inputs; making HTML runs
            // the report's recorded steps again.
            let inputs = if check_inputs {
                Some(links::check(&daemon, &project).await)
            } else {
                None
            };
            let written = if inputs.as_ref().is_some_and(links::blocked) {
                None
            } else {
                Some(
                    daemon
                        .call::<GuidedReportWritten>(Call::GuidedReport {
                            project: project.clone(),
                            render,
                        })
                        .await,
                )
            };
            let read = match &written {
                Some(Ok(_)) => Some(
                    daemon
                        .call::<GuidedAnalysis>(Call::GuidedRead {
                            project: project.clone(),
                        })
                        .await,
                ),
                _ => None,
            };
            this.update(cx, |this, cx| {
                if this.generation != generation || this.project.as_deref() != Some(&project) {
                    return;
                }
                let Some(quick) = this.quick_mut() else {
                    return;
                };
                quick.busy = None;
                if let Some(inputs) = inputs {
                    quick.links.update(inputs);
                }
                match written {
                    Some(Ok(written)) => quick.report = Some(written),
                    Some(Err(err)) => quick.error = Some(format!("{err:#}")),
                    None => {}
                }
                if let Some(Ok(mut analysis)) = read {
                    analysis.add_missing_steps();
                    super::single_cell::pathways::outdate_legacy(&mut analysis);
                    quick.analysis = Some(analysis);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: gpui's own `test` macro would replace `#[test]`.
    use super::super::{Quick, differential::DeForm};
    use super::{
        changed_request, comparisons_text, counts_requests, cutoffs_text, groups_text,
        left_out_after_quality, load_geo_counts_request, open_step, outdate_after, put_plots,
        quality_requests, reads_input, recut, sample_checks, set_samples_kept, step, step_mut,
        step_summary,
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

    #[test]
    fn two_groups_of_three_raw_counts_pass() {
        let checks = sample_checks(Some(&counts(QuickValues::Counts)), &[groups()], &[]);
        assert_eq!(outcomes(&checks), [GuidedOutcome::Pass]);
        assert_eq!(
            checks[0].text,
            "2 groups: control (3), treated (3). control is the reference, the group the others are compared with; move another group to the top to change it."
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
            version: 1,
            kind: GuidedKind::BulkRnaseq,
            name: "Treated vs control".into(),
            inputs: Vec::new(),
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
                .starts_with("2 groups: control (2), treated (2).")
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
            version: 1,
            kind: GuidedKind::BulkRnaseq,
            name: "Treated vs control".into(),
            inputs: Vec::new(),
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
            }),
        };
        let mut analysis = GuidedAnalysis {
            version: 1,
            kind: GuidedKind::BulkRnaseq,
            name: "Treated vs control".into(),
            inputs: Vec::new(),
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
}
