//! What a Guide step's run leaves in the project's record, whoever writes
//! it (Juanjose, 2026-12-23, `docs/design/guide-background-plan.md`): the
//! step with its results, checks and line in History, and the steps after it
//! out of date. The background program writes a run it carries; the windows
//! use the same rules for what they show and still write themselves.

use std::collections::HashMap;

use sandhill_proto::{
    GuideAuthor, GuideChangeRow, GuideHistory, GuidedAnalysis, GuidedCheck, GuidedKind,
    GuidedOutcome, GuidedStatus, GuidedStep, GuidedStepId, QuickRequest, QuickResult, ScSample,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

const REPLICATES: &str =
    "Clusters describe cell types; comparing conditions needs several samples per condition.";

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

/// What a finished `id` ran with changed: it and the steps after it are out
/// of date.
pub fn outdate_run(analysis: &mut GuidedAnalysis, id: GuidedStepId) {
    if let Some(current) = step_mut(analysis, id).filter(|s| finished(s.status)) {
        current.status = GuidedStatus::OutOfDate;
        outdate_after(analysis, id);
    }
}

pub fn check(outcome: GuidedOutcome, text: impl Into<String>) -> GuidedCheck {
    GuidedCheck {
        outcome,
        text: text.into(),
    }
}

/// A list in a step's facts; none when it isn't one.
pub fn facts_list<T: DeserializeOwned>(value: &Value) -> Vec<T> {
    Vec::deserialize(value).unwrap_or_default()
}

/// How a run with these checks ended: a failed check leaves no results.
pub fn run_status(checks: &[GuidedCheck]) -> GuidedStatus {
    if checks.iter().any(|c| c.outcome == GuidedOutcome::Fail) {
        GuidedStatus::NotRun
    } else if checks.iter().any(|c| c.outcome == GuidedOutcome::Warning) {
        GuidedStatus::Warning
    } else {
        GuidedStatus::Done
    }
}

/// Whether a run of `id` gets a line in History. Reference genes' and
/// Normalise's figures drawn again are no run of theirs: the analyst
/// confirms those steps. In single-cell the analyst's own steps run too
/// (the names saved, Python's samples read again), and a card asked for
/// before such a run goes out of date by its line.
pub fn keeps_history(analysis: &GuidedAnalysis, id: GuidedStepId) -> bool {
    analysis.kind == GuidedKind::SingleCell || analysis.agent_steps().contains(&id)
}

/// Whether the run that just ended finished `id`, or why not: when it saved
/// nothing, the check that failed, as single-cell's Quality check has when
/// no cell passes.
pub fn ended(analysis: &GuidedAnalysis, id: GuidedStepId) -> Result<(), String> {
    let ran = step(analysis, id);
    if ran.is_some_and(|s| finished(s.status)) {
        return Ok(());
    }
    Err(ran
        .filter(|s| s.status == GuidedStatus::NotRun)
        .and_then(|s| {
            s.checks
                .iter()
                .find(|check| check.outcome == GuidedOutcome::Fail)
        })
        .map_or_else(
            || "The step did not finish.".into(),
            |check| check.text.clone(),
        ))
}

/// A finished run's own part of the record: when it ended, how long it
/// took, who asked for it and what it changed.
#[derive(Clone, Debug, Default)]
pub struct Line {
    pub at_ms: i64,
    pub took_ms: i64,
    pub author: Option<GuideAuthor>,
    pub changes: Vec<GuideChangeRow>,
}

/// The step's "last time", and its run in History.
pub fn ran(analysis: &mut GuidedAnalysis, id: GuidedStepId, line: Line) {
    let kept = keeps_history(analysis, id);
    let Some(step) = step_mut(analysis, id) else {
        return;
    };
    step.last_run_ms = Some(line.took_ms.max(0) as u64);
    if kept {
        step.history.push(GuideHistory {
            at_ms: line.at_ms,
            elapsed_ms: step.last_run_ms,
            author: line.author,
            changes: line.changes,
            made_from: None,
            stopped_ms: None,
        });
    }
}

/// A run stopped `after_ms` in: its line in History.
pub fn stopped_line(
    analysis: &mut GuidedAnalysis,
    id: GuidedStepId,
    at_ms: i64,
    after_ms: i64,
    author: Option<GuideAuthor>,
) {
    let kept = keeps_history(analysis, id);
    if let Some(step) = step_mut(analysis, id).filter(|_| kept) {
        step.history.push(GuideHistory {
            at_ms,
            elapsed_ms: None,
            author,
            changes: Vec::new(),
            made_from: None,
            stopped_ms: Some(after_ms.max(0) as u64),
        });
    }
}

/// Some of a stopped step's files may be new and others not: it and the
/// steps after it are out of date.
pub fn outdate_stopped(analysis: &mut GuidedAnalysis, id: GuidedStepId) {
    if let Some(step) = step_mut(analysis, id)
        && finished(step.status)
    {
        step.status = GuidedStatus::OutOfDate;
    }
    outdate_after(analysis, id);
}

/// A sample as Read Matrices found it.
#[derive(Deserialize)]
pub struct ReadSample {
    pub sample: String,
    pub cells: u64,
    pub genes: u64,
    raw: bool,
    pub mito_genes: u64,
}

fn sample_checks(read: &[ReadSample], samples: &[ScSample]) -> Vec<GuidedCheck> {
    if read.is_empty() {
        return Vec::new();
    }
    if read.iter().any(|s| !s.raw) {
        return vec![check(
            GuidedOutcome::Fail,
            "These look normalized. Cell Ranger's filtered_feature_bc_matrix has the raw counts.",
        )];
    }
    let mut checks = vec![check(GuidedOutcome::Pass, "Every sample has raw counts.")];
    if samples.len() == 1 {
        checks.push(check(GuidedOutcome::Pass,
            "One sample: clusters describe its cell types; comparing conditions needs several samples per condition."));
    } else {
        let mut sizes = HashMap::new();
        for condition in samples.iter().filter_map(|s| s.condition.as_deref()) {
            *sizes.entry(condition).or_insert(0) += 1;
        }
        if sizes.values().any(|&n| n == 1) {
            checks.push(check(
                GuidedOutcome::Warning,
                format!("A condition has only one sample. {REPLICATES}"),
            ));
        }
    }
    checks
}

/// What reading the samples found: R's checks of the matrices and the
/// conditions, and in Python the background program's own (`facts.checks`:
/// which OmicVerse runs, and a launcher that may drop the privacy block),
/// word for word.
pub fn read_checks(facts: &Value, samples: &[ScSample], python: bool) -> Vec<GuidedCheck> {
    let mut checks = sample_checks(&facts_list(&facts["samples"]), samples);
    if python && !checks.is_empty() {
        checks.extend(facts_list::<GuidedCheck>(&facts["checks"]));
    }
    checks
}

/// What reading single-cell's samples leaves on Your samples: its status
/// stays the analyst's, who confirms the step.
pub fn keep_samples_read(analysis: &mut GuidedAnalysis, request: QuickRequest, read: QuickResult) {
    let QuickRequest::ScRead { samples } = &request else {
        return;
    };
    let python = analysis.language == sandhill_proto::GuidedLanguage::Python;
    let checks = read_checks(&read.facts, samples, python);
    if let Some(step) = step_mut(analysis, GuidedStepId::Samples) {
        step.requests = vec![request];
        step.facts = read.facts;
        step.checks = checks;
        step.sentence = read.sentence;
    }
}

/// What a run of single-cell's `id` leaves: its results, checks, figures
/// and files, with the steps after it out of date.
pub fn keep_cells_step(
    analysis: &mut GuidedAnalysis,
    id: GuidedStepId,
    request: QuickRequest,
    result: QuickResult,
) {
    let QuickResult {
        sentence,
        facts,
        table,
        figures,
        ..
    } = result;
    let checks: Vec<GuidedCheck> = facts_list(&facts["checks"]);
    let status = if id == GuidedStepId::Compare
        && table.is_some()
        && checks.iter().any(|c| c.outcome == GuidedOutcome::Fail)
    {
        // A shares-only run still makes a figure and summary.
        GuidedStatus::Warning
    } else {
        run_status(&checks)
    };
    let outputs = if finished(status) {
        match &request {
            QuickRequest::ScQuality { output, .. } | QuickRequest::ScCluster { output, .. } => {
                vec![output.clone()]
            }
            QuickRequest::ScMarkers { .. } => table.iter().map(|t| t.file.clone()).collect(),
            QuickRequest::ScNames { output, .. } => {
                vec![output.clone(), sandhill_proto::SC_CLUSTER_NAMES.into()]
            }
            QuickRequest::ScCompare { .. }
            | QuickRequest::ScPathways { .. }
            | QuickRequest::ScQualityPython { .. }
            | QuickRequest::ScNormalisePython { .. }
            | QuickRequest::ScClusterPython { .. }
            | QuickRequest::ScMarkersPython { .. }
            | QuickRequest::ScNamesPython { .. }
            | QuickRequest::ScComparePython { .. }
            | QuickRequest::ScPathwaysPython { .. } => facts_list(&facts["outputs"]),
            _ => Vec::new(),
        }
    } else {
        Vec::new()
    };
    if let Some(step) = step_mut(analysis, id) {
        step.status = status;
        step.requests = vec![request];
        step.outputs = outputs;
        step.set_figures(figures);
        step.checks = checks;
        step.sentence = sentence;
        step.methods = facts["methods"].as_str().map(str::to_owned);
        step.facts = facts;
    }
    outdate_after(analysis, id);
}

#[cfg(test)]
mod tests {
    use sandhill_proto::GuidedLanguage;

    use super::*;

    #[test]
    fn sample_checks_distinguish_a_single_sample_from_a_condition_of_one() {
        let mut read = vec![ReadSample {
            sample: "pbmc".into(),
            cells: 100,
            genes: 400,
            raw: true,
            mito_genes: 4,
        }];
        let mut samples = ["pbmc", "pbmc2"].map(|name| ScSample {
            name: name.into(),
            path: format!("data/{name}"),
            condition: None,
        });
        let checks = sample_checks(&read, &samples[..1]);
        assert!(
            checks
                .iter()
                .any(|c| c.outcome == GuidedOutcome::Pass && c.text.starts_with("One sample:"))
        );
        read.push(ReadSample {
            sample: "pbmc2".into(),
            cells: 100,
            genes: 400,
            raw: true,
            mito_genes: 4,
        });
        samples[0].condition = Some("control".into());
        samples[1].condition = Some("treated".into());
        assert!(
            sample_checks(&read, &samples)
                .iter()
                .any(|c| c.outcome == GuidedOutcome::Warning)
        );
        read[1].raw = false;
        assert_eq!(
            sample_checks(&read, &samples)[0].outcome,
            GuidedOutcome::Fail
        );
    }

    #[test]
    fn single_cells_own_steps_keep_history_and_drawn_figures_do_not() {
        use GuidedStepId::*;
        let kept = |kind, language, id| {
            let analysis = serde_json::from_value(serde_json::json!({
                "version": 1, "kind": kind, "language": language, "name": "one",
                "inputs": [], "steps": [],
            }))
            .unwrap();
            keeps_history(&analysis, id)
        };
        for language in [GuidedLanguage::R, GuidedLanguage::Python] {
            for id in [Samples, Quality, Names, Compare] {
                assert!(kept(GuidedKind::SingleCell, language, id), "{id:?}");
            }
        }
        let r = GuidedLanguage::R;
        assert!(kept(GuidedKind::BulkRnaseq, r, Quality));
        assert!(kept(GuidedKind::Rtqpcr, r, CompareGroups));
        assert!(!kept(GuidedKind::Rtqpcr, r, ReferenceGenes));
        assert!(!kept(GuidedKind::WesternBlot, r, Normalise));
    }
}
