//! What a Guide step's run leaves in the project's record, whoever writes
//! it (Juanjose, 2026-12-23, `docs/design/guide-background-plan.md`): the
//! step with its results, checks and line in History, and the steps after it
//! out of date. The background program writes a run it carries; the windows
//! use the same rules for what they show and still write themselves.

use std::collections::HashMap;

use sandhill_proto::{
    GuideAuthor, GuideChangeRow, GuideHistory, GuidedAnalysis, GuidedCheck, GuidedKind,
    GuidedOutcome, GuidedStatus, GuidedStep, GuidedStepId, GuidedWritten, QuickRequest,
    QuickResult, ScSample,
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
            unsaved: None,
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
            unsaved: None,
        });
    }
}

/// A run that ended at `at_ms` after `took_ms`, and whose result `why` says
/// isn't here: its line in History, once.
pub fn unsaved_line(analysis: &mut GuidedAnalysis, id: GuidedStepId, line: Line, why: &str) {
    let Some(step) = step_mut(analysis, id) else {
        return;
    };
    let there = |old: &GuideHistory| old.at_ms == line.at_ms && old.unsaved.is_some();
    if !step.history.iter().any(there) {
        step.history.push(GuideHistory {
            at_ms: line.at_ms,
            elapsed_ms: None,
            author: line.author,
            changes: line.changes,
            made_from: None,
            stopped_ms: Some(line.took_ms.max(0) as u64),
            unsaved: Some(why.to_owned()),
        });
    }
}

/// The last run of a finished step, when the analyst stopped it: the
/// results there are of the one before it (Juanjose, 2026-12-23, Q1807).
pub fn stopped_since(step: &GuidedStep) -> Option<&GuideHistory> {
    let last = step.history.last()?;
    let stopped = last.stopped_ms.is_some() && last.unsaved.is_none();
    (stopped && finished(step.status)).then_some(last)
}

/// A step whose files may be half new, and those after it, are out of date
/// until it has run again; so are a bench Guide's groups, whose older
/// comparison is put away.
pub fn outdate_stopped(analysis: &mut GuidedAnalysis, id: GuidedStepId) {
    if let Some(step) = step_mut(analysis, id)
        && finished(step.status)
    {
        step.status = GuidedStatus::OutOfDate;
    }
    outdate_after(analysis, id);
}

/// Gives `id`'s step and those after it, which `run` wrote, the number of
/// this write; `id`'s step says the run, if one wrote it. A later step was perhaps out of
/// date already, which an older copy of the record may not know either. The
/// number is over every one before it, also when an older Sandhill has
/// dropped those from the record.
pub fn mark_written(
    analysis: &mut GuidedAnalysis,
    id: GuidedStepId,
    run: Option<&str>,
    now_ms: i64,
) -> u64 {
    let last = analysis.steps.iter().map(written).max().unwrap_or_default();
    let number = (now_ms.max(0) as u64).max(last + 1);
    for step in analysis.steps.iter_mut().skip_while(|step| step.id != id) {
        let new = run.filter(|_| step.id == id).map(str::to_owned);
        let run = new.or_else(|| step.written.take()?.run);
        step.written = Some(GuidedWritten { number, run });
    }
    number
}

fn written(step: &GuidedStep) -> u64 {
    step.written.as_ref().map_or(0, |written| written.number)
}

/// Whether the steps after `before` can't stand on it any more as it is in
/// `after`: it ran with something else, or its results are out of date.
pub fn changed(before: &GuidedStep, after: &GuidedStep) -> bool {
    before.requests != after.requests
        || before.left_out != after.left_out
        || before.facts["condition_levels"] != after.facts["condition_levels"]
        || finished(before.status) && !finished(after.status)
}

/// What a step's record names as its run while only the first part of it is
/// there: the tables of a run whose figures come after them.
pub fn tables_mark(run: &str) -> String {
    format!("{run}-tables")
}

/// Puts back the steps of `stored` that a run wrote after the window that
/// saves `analysis` had read it. One of them is out of date when that window
/// changed a step before it.
pub fn keep_written(analysis: &mut GuidedAnalysis, stored: &GuidedAnalysis) {
    let mut earlier_changed = false;
    for saved in &mut analysis.steps {
        let Some(kept) = step(stored, saved.id) else {
            continue;
        };
        if written(saved) >= written(kept) {
            earlier_changed |= changed(kept, saved);
            continue;
        }
        *saved = kept.clone();
        if earlier_changed && finished(saved.status) {
            saved.status = GuidedStatus::OutOfDate;
        }
        // New cutoffs can bring the project's colours with them.
        if saved.id == GuidedStepId::Changed {
            analysis.figure_colours.clone_from(&stored.figure_colours);
        }
    }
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
    use proptest::prelude::*;
    use sandhill_proto::GuidedLanguage;

    use super::*;

    fn cells() -> GuidedAnalysis {
        let mut analysis: GuidedAnalysis = serde_json::from_value(serde_json::json!({
            "version": 1, "kind": "single-cell", "name": "one", "inputs": [], "steps": [],
        }))
        .unwrap();
        for id in GuidedKind::SingleCell.steps_in(GuidedLanguage::R) {
            analysis.steps.push(GuidedStep {
                status: GuidedStatus::Done,
                ..GuidedStep::new(*id)
            });
        }
        analysis
    }

    #[derive(Clone, Copy, Debug)]
    enum Happens {
        /// The background program writes a run of this step.
        Ran(usize),
        /// A window reads the record.
        Reads(usize),
        /// A window changes what this step ran with, and saves the whole
        /// record as it knows it.
        Changes(usize, usize),
    }

    proptest! {
        /// However old the record a window saves is, no run that the
        /// background program wrote goes from its History, a run is never
        /// taken for one before it, and no step reads as finished after one
        /// that is out of date.
        #[test]
        fn a_window_never_puts_an_older_step_back(
            events in prop::collection::vec(prop_oneof![
                (0..8usize).prop_map(Happens::Ran),
                (0..2usize).prop_map(Happens::Reads),
                (0..2usize, 0..8usize).prop_map(|(w, s)| Happens::Changes(w, s)),
            ], 1..30),
        ) {
            let mut stored = cells();
            let mut windows = [stored.clone(), stored.clone()];
            let mut runs: Vec<(usize, i64)> = Vec::new();
            for (n, event) in events.into_iter().enumerate() {
                let now = n as i64;
                match event {
                    Happens::Ran(at) => {
                        // A step runs once those before it have.
                        let id = stored.steps[at].id;
                        if !stored.steps[..at].iter().all(|step| finished(step.status)) {
                            continue;
                        }
                        stored.steps[at].status = GuidedStatus::Done;
                        outdate_after(&mut stored, id);
                        ran(&mut stored, id, Line { at_ms: now, ..Line::default() });
                        mark_written(&mut stored, id, Some(&now.to_string()), 0);
                        runs.push((at, now));
                    }
                    Happens::Reads(window) => windows[window] = stored.clone(),
                    Happens::Changes(window, at) => {
                        let mine = &mut windows[window];
                        let id = mine.steps[at].id;
                        outdate_run(mine, id);
                        let mut saved = mine.clone();
                        keep_written(&mut saved, &stored);
                        stored = saved;
                    }
                }
                for (at, id) in &runs {
                    prop_assert!(stored.steps[*at].history.iter().any(|line| line.at_ms == *id));
                }
                for (at, step) in stored.steps.iter().enumerate() {
                    let last = runs.iter().rev().find(|(of, _)| *of == at);
                    let marked = step.written.as_ref().and_then(|mark| mark.run.clone());
                    prop_assert_eq!(marked, last.map(|(_, id)| id.to_string()));
                }
                let open = stored.steps.iter().position(|step| !finished(step.status));
                let after = &stored.steps[open.unwrap_or(stored.steps.len())..];
                prop_assert!(after.iter().all(|step| !finished(step.status)));
            }
        }
    }

    /// Found by the property test: Names was out of date already when
    /// Quality check ran again, and a window that knew of neither put it
    /// back as finished.
    #[test]
    fn a_step_that_was_out_of_date_before_a_run_stays_so() {
        use GuidedStepId::{Markers, Names, Quality};
        let mut old = cells();
        let mut stored = old.clone();
        outdate_run(&mut stored, Names);
        outdate_after(&mut stored, Quality);
        mark_written(&mut stored, Quality, Some("a"), 1);
        outdate_run(&mut old, Markers);
        keep_written(&mut old, &stored);
        assert_eq!(step(&old, Names).unwrap().status, GuidedStatus::OutOfDate);
    }

    /// A record from an older Sandhill, or one it has saved since: the
    /// next write counts on from the clock, and reads as newer.
    #[test]
    fn a_record_without_numbers_takes_what_a_window_saves() {
        let stored = cells();
        let mut saved = stored.clone();
        saved.steps[1].sentence = Some("Kept 90 of 100 cells.".into());
        let as_saved = saved.clone();
        keep_written(&mut saved, &stored);
        assert_eq!(saved, as_saved);
        let kept = serde_json::to_value(&stored).unwrap();
        assert!(!kept.to_string().contains("written"));

        let id = GuidedStepId::Quality;
        let mut wrote = stored.clone();
        let number = mark_written(&mut wrote, id, Some("a"), 5000);
        assert_eq!(number, 5000);
        let mut dropped = wrote.clone();
        for step in &mut dropped.steps {
            step.written = None;
        }
        assert_eq!(mark_written(&mut dropped, id, Some("b"), 5001), 5001);
        // Two in the same moment, or a clock set back.
        assert_eq!(mark_written(&mut dropped, id, Some("c"), 10), 5002);
    }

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

    /// Single-cell's Quality check when no cell passes: it ran, saved
    /// nothing, and its failed check says why.
    #[test]
    fn a_run_that_saved_nothing_says_which_check_failed() {
        let id = GuidedStepId::Quality;
        let text = "No cells pass these cutoffs.";
        let mut analysis: GuidedAnalysis = serde_json::from_value(serde_json::json!({
            "version": 1, "kind": "single-cell", "name": "Cells", "inputs": [],
            "steps": [{"id": id, "status": "not-run", "checks": [
                {"outcome": "pass", "text": "Three samples."},
                {"outcome": "fail", "text": text},
            ]}],
        }))
        .unwrap();
        assert_eq!(ended(&analysis, id).unwrap_err(), text);
        analysis.steps[0].status = GuidedStatus::OutOfDate;
        assert_eq!(
            ended(&analysis, id).unwrap_err(),
            "The step did not finish."
        );
        analysis.steps[0].status = GuidedStatus::Warning;
        assert_eq!(ended(&analysis, id), Ok(()));
    }
}
