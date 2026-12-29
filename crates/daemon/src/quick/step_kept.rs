//! What a run of the bulk, peaks and bench Guides' steps with one result
//! leaves in the project's record (Juanjose, 2026-12-23, phase 3 of
//! `docs/design/done/guide-background-plan.md`): the same whoever writes it, the
//! background program for the steps it carries, or a window.
//! `step_result.rs` has single-cell's.

use std::collections::BTreeSet;

use sandhill_proto::bench_samples::{BenchSample, GroupNow, group_now};
use sandhill_proto::{
    ATAC_NEARBY_FILE, BLOT_DISPLAY_WARNING, BLOTS_COMPARE, GuidedAnalysis, GuidedCheck,
    GuidedFigure, GuidedKind, GuidedOutcome, GuidedStatus, GuidedStep, GuidedStepId,
    ImageComparison, QPCR_FOLD_CHANGES, QuickComparison, QuickCutoffs, QuickDeSettings,
    QuickDifferentialTable, QuickEnrichSettings, QuickPlot, QuickRequest, QuickResult,
    draws_figure, qpcr_lasting_warnings,
};
use serde_json::Value;

use super::figure_choices::same_request;
use super::step_figures::shows;
use super::step_result::{check, facts_list, finished, outdate, outdate_after, step_mut};

/// "GBM vs control": genes higher are higher in GBM.
pub fn comparison_label(c: &QuickComparison) -> String {
    format!("{} vs {}", c.higher, c.lower)
}

/// The Guides from counts: Bulk RNA-seq and the two of peaks.
pub fn bulk(kind: GuidedKind) -> bool {
    kind == GuidedKind::BulkRnaseq || kind.peaks()
}

/// The step of a bench Guide of which only the figures are R's: its numbers
/// are the background program's, from what the analyst confirmed.
pub fn figures_only(kind: GuidedKind, id: GuidedStepId) -> bool {
    matches!(
        (kind, id),
        (GuidedKind::Rtqpcr, GuidedStepId::ReferenceGenes)
            | (GuidedKind::WesternBlot, GuidedStepId::Normalise)
    )
}

/// A bench Guide's Compare groups, which is all R's.
pub fn compares(kind: GuidedKind, id: GuidedStepId) -> bool {
    kind.bench() && id == GuidedStepId::CompareGroups
}

/// The steps of the Guides from counts with tables first, and then the
/// figures drawn from them.
pub fn two_parts(kind: GuidedKind, id: GuidedStepId) -> bool {
    bulk(kind) && matches!(id, GuidedStepId::Changed | GuidedStepId::Pathways)
}

/// The settings that these requests find changed genes or regions with.
pub fn ran_with(requests: &[QuickRequest]) -> Option<&QuickDeSettings> {
    requests.iter().find_map(|request| match request {
        QuickRequest::Differential { settings, .. } => Some(&**settings),
        _ => None,
    })
}

/// The comparison that these requests of a bench Guide's Compare groups
/// ask for.
pub fn compared(requests: &[QuickRequest]) -> Option<&ImageComparison> {
    requests.iter().find_map(|request| match request {
        QuickRequest::QpcrCompare { settings, .. } => Some(&settings.comparison),
        _ => None,
    })
}

/// Whether [`keep`] keeps this step's results.
pub fn keeps(kind: GuidedKind, id: GuidedStepId) -> bool {
    match id {
        GuidedStepId::Quality => bulk(kind) || kind == GuidedKind::SampleSize,
        GuidedStepId::NearbyGenes | GuidedStepId::Motifs => kind.peaks(),
        _ => figures_only(kind, id) || compares(kind, id),
    }
}

fn status(checks: &[GuidedCheck]) -> GuidedStatus {
    if checks.iter().any(|c| c.outcome != GuidedOutcome::Pass) {
        GuidedStatus::Warning
    } else {
        GuidedStatus::Done
    }
}

/// The results of a run of `id`, one for each of `requests`, put into the
/// record, with the steps after it out of date. `false`, and nothing
/// changed, for a step that keeps its results another way.
pub fn keep(
    analysis: &mut GuidedAnalysis,
    id: GuidedStepId,
    requests: Vec<QuickRequest>,
    results: Vec<QuickResult>,
) -> bool {
    if !keeps(analysis.kind, id) {
        return false;
    }
    match id {
        GuidedStepId::Quality => keep_quality(analysis, requests, results),
        GuidedStepId::NearbyGenes => keep_nearby(analysis, requests, results),
        GuidedStepId::Motifs => keep_motifs(analysis, requests, results),
        GuidedStepId::CompareGroups => keep_compared(analysis, requests, results),
        _ => {
            keep_figures(analysis, id, requests, results);
            return true;
        }
    }
    outdate_after(analysis, id);
    true
}

/// Quality check: its figures, then the last result's checks and words.
fn keep_quality(
    analysis: &mut GuidedAnalysis,
    requests: Vec<QuickRequest>,
    mut results: Vec<QuickResult>,
) {
    let quality = results.pop().unwrap_or_default();
    let checks: Vec<GuidedCheck> = facts_list(&quality.facts["checks"]);
    if let Some(step) = step_mut(analysis, GuidedStepId::Quality) {
        step.status = status(&checks);
        step.requests = requests;
        step.set_figures(results.into_iter().flat_map(|r| r.figures).collect());
        step.checks = checks;
        step.sentence = quality.sentence;
        step.methods = quality.facts["methods"].as_str().map(str::to_owned);
        step.facts = quality.facts;
    }
}

fn keep_nearby(
    analysis: &mut GuidedAnalysis,
    requests: Vec<QuickRequest>,
    mut results: Vec<QuickResult>,
) {
    let found = results.pop().unwrap_or_default();
    if let Some(step) = step_mut(analysis, GuidedStepId::NearbyGenes) {
        step.status = GuidedStatus::Done;
        step.requests = requests;
        step.outputs = vec![ATAC_NEARBY_FILE.into()];
        step.set_figures(found.figures);
        step.sentence = found.sentence;
        step.methods = found.facts["methods"].as_str().map(str::to_owned);
        step.facts = found.facts;
    }
}

/// Motifs: a result for each comparison, after the reading of its table.
fn keep_motifs(
    analysis: &mut GuidedAnalysis,
    requests: Vec<QuickRequest>,
    results: Vec<QuickResult>,
) {
    let mut facts = Vec::new();
    let mut figures = Vec::new();
    let mut outputs = Vec::new();
    let mut sentence = None;
    let mut methods = None;
    for (request, result) in requests.iter().zip(results) {
        let QuickRequest::AtacMotifs { settings, .. } = request else {
            continue;
        };
        // The bins' table; none when only the genome was compared (fewer
        // than 10 changed, Q1232).
        let main = result.table.map(|table| table.file);
        // Motifs against the genome's table (Q903-Q908).
        let genome: Vec<String> = result.tables.into_iter().map(|table| table.file).collect();
        outputs.extend(main.clone());
        outputs.extend(genome.iter().cloned());
        figures.extend(result.figures);
        sentence = sentence.or(result.sentence);
        if methods.is_none() {
            methods = result.facts["methods"].as_str().map(str::to_owned);
        }
        let mut entry = result.facts;
        entry["table"] = Value::String(settings.output.clone());
        if let Some(c) = &settings.comparison {
            entry["comparison"] = Value::String(comparison_label(c));
        }
        if let Some(file) = main {
            entry["file"] = Value::String(file);
        }
        if let Some(file) = genome.into_iter().next() {
            entry["genome_file"] = Value::String(file);
        }
        facts.push(entry);
    }
    if let Some(step) = step_mut(analysis, GuidedStepId::Motifs) {
        step.status = GuidedStatus::Done;
        step.requests = requests;
        step.outputs = outputs;
        step.set_figures(figures);
        step.sentence = sentence;
        step.methods = methods;
        step.facts = serde_json::json!({ "comparisons": facts });
    }
}

/// The figures of a step whose numbers stand whatever R does: they change
/// no step after it.
fn keep_figures(
    analysis: &mut GuidedAnalysis,
    id: GuidedStepId,
    requests: Vec<QuickRequest>,
    results: Vec<QuickResult>,
) {
    if let Some(step) = step_mut(analysis, id) {
        step.requests = requests;
        step.set_figures(results.into_iter().flat_map(|r| r.figures).collect());
    }
}

/// Compare groups: the table read, the tests, then the figures.
fn keep_compared(
    analysis: &mut GuidedAnalysis,
    requests: Vec<QuickRequest>,
    results: Vec<QuickResult>,
) {
    let mut results = results.into_iter().skip(1);
    let compared = results.next().unwrap_or_default();
    let figures = results.flat_map(|r| r.figures).collect();
    let mut checks = compare_checks(analysis, facts_list(&compared.facts["checks"]));
    checks.splice(0..0, other_control(analysis, &requests));
    let output = if analysis.kind == GuidedKind::Rtqpcr {
        // Its input, samples.tsv, is Reference genes'.
        QPCR_FOLD_CHANGES
    } else {
        BLOTS_COMPARE
    };
    remember_compared(analysis, &requests);
    let efficiency = analysis
        .qpcr
        .as_deref()
        .and_then(|q| q.efficiency_caption());
    if let Some(step) = step_mut(analysis, GuidedStepId::CompareGroups) {
        step.status = status(&checks);
        step.requests = requests;
        step.checks = checks;
        step.sentence = compared.sentence;
        step.methods = compared.facts["methods"].as_str().map(str::to_owned);
        if let (Some(words), Some(note)) = (&mut step.methods, efficiency) {
            words.push(' ');
            words.push_str(&note);
        }
        step.facts = compared.facts;
        step.outputs = vec![output.into()];
        step.figures.clear();
        step.set_figures(figures);
    }
}

/// Said with RT-qPCR's comparison when its control group isn't the samples
/// that the one before was against: Reference genes' Continue runs it at
/// once, so no page before it could say so. Western blot's Normalise does.
fn other_control(analysis: &GuidedAnalysis, requests: &[QuickRequest]) -> Option<GuidedCheck> {
    let qpcr = analysis.qpcr.as_deref()?;
    let step = analysis.steps.iter();
    let mut step = step.filter(|step| step.id == GuidedStepId::CompareGroups);
    let was = compared(&step.next()?.requests)?.reference.as_deref()?;
    let now = compared(requests)?.reference.as_deref()?;
    let samples = qpcr.bench_samples();
    if let GroupNow::Renamed(_) = group_now(&qpcr.compared, &samples, was) {
        return None;
    }
    Some(GuidedCheck {
        outcome: GuidedOutcome::Warning,
        text: control_moved(&qpcr.compared, &samples, was, now)?,
    })
}

/// What became of the group an earlier comparison was against, `was`, for
/// the page: `now` is what the groups are compared with. None when it is the
/// same.
pub fn control_moved(
    of: &[BenchSample],
    samples: &[BenchSample],
    was: &str,
    now: &str,
) -> Option<String> {
    match group_now(of, samples, was) {
        GroupNow::There => None,
        GroupNow::Renamed(name) => Some(format!("{was}, the control group, is called {name} now.")),
        GroupNow::Others(names) => Some(format!(
            "The control group is still {was}, which has other samples now: those it had are in {}.",
            names.join(", ")
        )),
        GroupNow::Gone => Some(format!(
            "{was}, the control group before, is not a group any more: the groups are compared with {now}."
        )),
    }
}

/// The samples that a comparison was made of, kept with their wells or
/// lanes: its control and its pairs stay those groups under other names
/// (Juanjose, 2026-12-26). None when the groups are no longer the ones it
/// asked for.
fn remember_compared(analysis: &mut GuidedAnalysis, requests: &[QuickRequest]) {
    let asked: BTreeSet<&str> = requests
        .iter()
        .find_map(|request| match request {
            QuickRequest::QpcrCompare { settings, .. } => Some(&settings.group_levels),
            _ => None,
        })
        .into_iter()
        .flatten()
        .map(String::as_str)
        .collect();
    let made_of = |samples: Vec<BenchSample>| {
        let kept = samples.iter().filter(|s| s.keep);
        let groups: BTreeSet<&str> = kept.map(|s| s.group.as_str()).collect();
        if groups == asked { samples } else { Vec::new() }
    };
    if let Some(qpcr) = analysis.qpcr.as_deref_mut() {
        qpcr.efficiency_review = None;
        qpcr.compared = made_of(qpcr.bench_samples());
    }
    if let Some(blots) = analysis.blots.as_deref_mut() {
        blots.compared = made_of(blots.bench_samples());
    }
}

/// Find changed genes' or regions' tables, before the figures drawn from
/// them: `result` is the last request's, and `checks` are the samples'.
pub fn keep_changed(
    analysis: &mut GuidedAnalysis,
    requests: Vec<QuickRequest>,
    result: QuickResult,
    checks: Vec<GuidedCheck>,
) {
    if let Some(step) = step_mut(analysis, GuidedStepId::Changed) {
        step.requests = requests;
        step.outputs = result
            .differential
            .iter()
            .map(|d| d.table.file.clone())
            .collect();
        step.set_figures(Vec::new());
        step.sentence = result.sentence;
        step.methods = result.facts["methods"].as_str().map(str::to_owned);
        step.facts = result.facts;
        step.checks = checks;
    }
    outdate_after(analysis, GuidedStepId::Changed);
}

/// The results tables of Find changed genes, one per comparison; not the
/// normalized one.
pub fn compared_tables(result: &QuickResult) -> Vec<String> {
    let compared = |d: &&QuickDifferentialTable| {
        let comparison = d.info.comparison.as_ref();
        comparison.is_some_and(|c| c.usable().is_some())
    };
    let tables = result.differential.iter().filter(compared);
    tables.map(|d| d.table.name.clone()).collect()
}

/// Pathways' results, a comparison after the other, before their figures.
pub fn keep_enriched(
    analysis: &mut GuidedAnalysis,
    requests: Vec<QuickRequest>,
    results: &[QuickResult],
) {
    let mut said = Vec::new();
    let mut outputs = Vec::new();
    let mut facts = Vec::new();
    let mut methods = None;
    for (request, result) in requests.iter().zip(results) {
        let QuickRequest::Enrich { table, settings } = request else {
            continue;
        };
        if let Some(sentence) = &result.sentence {
            let comparison = settings.comparison.as_ref();
            let label = comparison.map_or_else(|| table.clone(), comparison_label);
            said.push(format!("{label}: {sentence}"));
        }
        outputs.extend(result.tables.iter().map(|t| t.file.clone()));
        outputs.push(format!("{}/{}.rds", settings.directory, settings.object));
        if methods.is_none() {
            methods = result.facts["methods"].as_str().map(str::to_owned);
        }
        facts.push(serde_json::json!({"table": settings.object, "counts": result.facts}));
    }
    if let Some(step) = step_mut(analysis, GuidedStepId::Pathways) {
        step.requests = requests;
        step.outputs = outputs;
        step.set_figures(Vec::new());
        step.sentence = (!said.is_empty()).then(|| said.join(" "));
        step.methods = methods;
        step.facts = serde_json::json!({ "comparisons": facts });
    }
    outdate_after(analysis, GuidedStepId::Pathways);
}

/// The results among `requests`: each Find Enriched Pathways run's table
/// and settings.
pub fn enrich_runs(
    requests: &[QuickRequest],
) -> impl Iterator<Item = (&String, &QuickEnrichSettings)> {
    requests.iter().filter_map(|request| match request {
        QuickRequest::Enrich { table, settings } => Some((table, &**settings)),
        _ => None,
    })
}

/// A step's figures drawn from its tables, and what they count.
pub struct Drawn {
    requests: Vec<QuickRequest>,
    figures: Vec<GuidedFigure>,
    /// Find changed genes' counts at the cutoffs, by its results tables.
    counts: Vec<Value>,
    /// What they say in words.
    pub said: Option<String>,
}

impl Drawn {
    pub fn of(id: GuidedStepId, requests: Vec<QuickRequest>, results: Vec<QuickResult>) -> Self {
        let mut said = Vec::new();
        let mut counts = Vec::new();
        let mut figures = Vec::new();
        let changed = id == GuidedStepId::Changed;
        for (request, result) in requests.iter().zip(results) {
            figures.extend(result.figures);
            let QuickRequest::Plot { plot, table, .. } = request else {
                continue;
            };
            if changed && *plot != QuickPlot::Volcano {
                continue;
            }
            if let Some(sentence) = result.sentence {
                said.push(format!("{}: {sentence}", shows(request)));
            }
            if changed {
                counts.push(serde_json::json!({"table": table, "counts": result.facts}));
            }
        }
        Self {
            requests,
            figures,
            counts,
            said: (!said.is_empty()).then(|| said.join(" ")),
        }
    }

    fn put(self, step: &mut GuidedStep) {
        let changed = step.id == GuidedStepId::Changed;
        put_plots(step, self.requests);
        step.set_figures(self.figures);
        if changed {
            step.facts["comparisons"] = Value::Array(self.counts);
        }
    }
}

/// The figures of `id` from its tables, which finish it. A report written
/// since the tables came shows none of them.
pub fn keep_drawn(analysis: &mut GuidedAnalysis, id: GuidedStepId, drawn: Drawn) {
    if let Some(step) = step_mut(analysis, id) {
        step.status = GuidedStatus::Done;
        step.undrawn = None;
        drawn.put(step);
    }
    report_out_of_date(analysis);
}

/// Figures of `id` that its tables lacked, drawn from them, beside those
/// that are there: in the order in which its run asked for them, so that
/// the step is in the end as if that run had drawn them all.
pub fn add_missing(step: &mut GuidedStep, drawn: &[(&QuickRequest, &QuickResult)]) {
    let changed = step.id == GuidedStepId::Changed;
    let (mut figures, mut counts) = (Vec::new(), Vec::new());
    for request in &step.requests {
        let QuickRequest::Plot { plot, table, .. } = request else {
            continue;
        };
        let new = drawn.iter().find(|(asked, _)| *asked == request);
        match new {
            Some((_, result)) => figures.extend(result.figures.iter().cloned()),
            None => {
                let there = step.figures.iter().filter(|f| draws_figure(request, f));
                figures.extend(there.cloned());
            }
        }
        if changed && *plot == QuickPlot::Volcano {
            let known = step.facts["comparisons"].as_array().into_iter().flatten();
            let known = || known.clone().find(|row| row["table"] == **table).cloned();
            let new =
                new.map(|(_, result)| serde_json::json!({"table": table, "counts": result.facts}));
            counts.extend(new.or_else(known));
        }
    }
    step.set_figures(figures);
    if changed {
        step.facts["comparisons"] = Value::Array(counts);
    }
}

/// New cutoffs of Find changed genes or regions, with its figures drawn
/// again. Its open tables of changed genes were made again with them; they
/// are no part of the record.
pub fn keep_recut(analysis: &mut GuidedAnalysis, cutoffs: QuickCutoffs, mut drawn: Drawn) {
    take_cutoffs(analysis, cutoffs);
    let table = |r: &QuickRequest| {
        matches!(
            r,
            QuickRequest::Plot {
                plot: QuickPlot::TopGenes,
                ..
            }
        )
    };
    drawn.requests.retain(|r| !table(r));
    if let Some(step) = step_mut(analysis, GuidedStepId::Changed) {
        let first = drawn.counts.first();
        if let Some(method) = first.and_then(|f| f["counts"]["cutoff_method"].as_str()) {
            update_cutoff_method(&mut step.methods, method);
        }
        if drawn.said.is_some() {
            step.sentence.clone_from(&drawn.said);
        }
        drawn.put(step);
    }
}

/// What the report is made of changed: once written, it is out of date.
pub fn report_out_of_date(analysis: &mut GuidedAnalysis) {
    if let Some(report) = step_mut(analysis, GuidedStepId::Report) {
        outdate(report);
    }
}

/// New cutoffs once Find Changed Genes ran, without running DESeq2 again:
/// its recorded Differential and plot requests take them; returns the
/// plots to draw again. Pathways is out of date when it ran
/// over-representation (GSEA ranks every gene, cutoffs or not), and the
/// report when it was written.
pub fn recut(analysis: &mut GuidedAnalysis, cutoffs: QuickCutoffs) -> Vec<QuickRequest> {
    let changed = step_mut(analysis, GuidedStepId::Changed);
    if changed.is_none_or(|changed| !finished(changed.status)) {
        return Vec::new();
    }
    take_cutoffs(analysis, cutoffs)
}

fn take_cutoffs(analysis: &mut GuidedAnalysis, cutoffs: QuickCutoffs) -> Vec<QuickRequest> {
    let Some(changed) = step_mut(analysis, GuidedStepId::Changed) else {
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
        && enrich_runs(&pathways.requests).any(|(_, s)| !s.choices.method.is_gsea())
    {
        outdate(pathways);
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

fn update_cutoff_method(methods: &mut Option<String>, cutoff: &str) {
    let text = methods.get_or_insert_with(String::new);
    let start = ["Genes", "Regions", "Peaks"]
        .iter()
        .find_map(|kind| text.rfind(&format!("{kind} with an adjusted p below ")));
    let suffix = " were counted as changed.";
    if let Some(start) = start
        && let Some(end) = text[start..].find(suffix)
    {
        text.replace_range(start..start + end + suffix.len(), cutoff);
    } else {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(cutoff);
    }
}

/// Records one figure drawn for Find changed regions on its own, the
/// others left as they are: its request and picture replace any of the
/// same figure (a figure saved again under the same name), and the Report
/// is out of date.
pub fn add_figure(analysis: &mut GuidedAnalysis, request: QuickRequest, figure: GuidedFigure) {
    let Some(step) = step_mut(analysis, GuidedStepId::Changed) else {
        return;
    };
    step.requests.retain(|r| !same_request(r, &request));
    step.requests.push(request);
    let mut figures = step.figures.clone();
    figures.retain(|f| {
        f.file != figure.file
            && !(f.plot == figure.plot && f.table == figure.table && f.label == figure.label)
    });
    figures.push(figure);
    step.set_figures(figures);
    report_out_of_date(analysis);
}

/// Compare groups' checks: the warnings that stay (RT-qPCR's Q1027 and
/// Q1028, and a blot's on a display copy), then R's, warnings first, then
/// RT-qPCR's wells left out.
pub fn compare_checks(analysis: &GuidedAnalysis, from_r: Vec<GuidedCheck>) -> Vec<GuidedCheck> {
    let qpcr = analysis.qpcr.as_deref();
    let mut checks: Vec<GuidedCheck> = qpcr
        .map(qpcr_lasting_warnings)
        .unwrap_or_default()
        .into_iter()
        .map(|text| check(GuidedOutcome::Warning, text))
        .collect();
    let blots = analysis.blots.as_deref();
    if blots.is_some_and(|b| b.edits.only_picture) {
        checks.push(check(GuidedOutcome::Warning, BLOT_DISPLAY_WARNING));
    }
    let (warnings, passes): (Vec<GuidedCheck>, Vec<GuidedCheck>) = from_r
        .into_iter()
        .partition(|c| c.outcome != GuidedOutcome::Pass);
    checks.extend(warnings);
    checks.extend(passes);
    let Some(qpcr) = qpcr else {
        return checks;
    };
    let left: Vec<String> = qpcr
        .left_out
        .iter()
        .map(|l| {
            let plate = qpcr
                .plates
                .iter()
                .position(|p| p.id == l.plate)
                .map_or_else(|| l.plate.clone(), |i| format!("plate {}", i + 1));
            format!("{plate}, {}", l.well)
        })
        .collect();
    let said = match left.len() {
        0 => return checks,
        1 => format!(
            "1 well left out ({}). The reason is in the report.",
            left[0]
        ),
        n => format!(
            "{n} wells left out ({}). The reasons are in the report.",
            left.join("; ")
        ),
    };
    checks.push(check(GuidedOutcome::Pass, said));
    checks
}
