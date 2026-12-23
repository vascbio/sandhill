//! What a run of the bulk, peaks and bench Guides' steps with one result
//! leaves in the project's record (Juanjose, 2026-12-23, phase 3 of
//! `docs/design/guide-background-plan.md`): the same whoever writes it, the
//! background program for the steps it carries, or a window.
//! `step_result.rs` has single-cell's.

use sandhill_proto::{
    ATAC_NEARBY_FILE, BLOT_DISPLAY_WARNING, BLOTS_COMPARE, GuidedAnalysis, GuidedCheck, GuidedKind,
    GuidedOutcome, GuidedStatus, GuidedStepId, ImageComparison, QPCR_FOLD_CHANGES, QuickComparison,
    QuickRequest, QuickResult, qpcr_lasting_warnings,
};
use serde_json::Value;

use super::step_result::{check, facts_list, outdate_after, step_mut};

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
        GuidedStepId::Quality => bulk(kind),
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
    let checks = compare_checks(analysis, facts_list(&compared.facts["checks"]));
    let output = if analysis.kind == GuidedKind::Rtqpcr {
        // Its input, samples.tsv, is Reference genes'.
        QPCR_FOLD_CHANGES
    } else {
        BLOTS_COMPARE
    };
    if let Some(step) = step_mut(analysis, GuidedStepId::CompareGroups) {
        step.status = status(&checks);
        step.requests = requests;
        step.checks = checks;
        step.sentence = compared.sentence;
        step.methods = compared.facts["methods"].as_str().map(str::to_owned);
        step.facts = compared.facts;
        step.outputs = vec![output.into()];
        step.figures.clear();
        step.set_figures(figures);
    }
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
