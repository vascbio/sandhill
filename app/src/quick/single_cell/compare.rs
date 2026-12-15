//! Sample-level condition comparisons (pseudobulk, `docs/design/pseudobulk-plan.md`)
//! and pathways from their saved tables (`app/src/quick/single_cell/compare.rs`).

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedAnalysis, GuidedStep, GuidedStepId, QuickComparison, QuickCutoffs, QuickFactor,
    QuickRequest, ScCompareSettings, ScSample,
};
use serde::Deserialize;

use super::{COMPARED, NAMED, analysis, facts_list, nonnegative};
use crate::quick::guided::{listed, step};
use crate::quick::{Quick, factors};

const DIRECTORY: &str = "results/pseudobulk";
pub const SUMMARY: &str = "pb_summary";
pub const SUMMARY_FILE: &str = "results/pseudobulk/summary.csv";
pub const SHARES: &str = "pb_shares";
pub const SHARES_FILE: &str = "results/pseudobulk/shares.csv";
pub const ONE_CONDITION: &str = "Your samples are all in one condition, so there is nothing to compare. Give each sample its condition in Your samples to compare them.";

#[derive(Clone)]
pub struct CompareForm {
    pub settings: ScCompareSettings,
    pub editor: Option<CompareEditor>,
}

#[derive(Clone)]
pub struct CompareEditor {
    pub settings: ScCompareSettings,
    pub padj: Signal<String>,
    pub lfc: Signal<String>,
    pub min_cells: Signal<String>,
}

impl CompareForm {
    pub fn new(analysis: &GuidedAnalysis) -> Self {
        let settings = compare_settings(analysis).unwrap_or_default();
        Self {
            settings,
            editor: None,
        }
    }
}

impl CompareEditor {
    /// The choices as typed (tracked), or `None` while one doesn't read.
    pub fn value(&self) -> Option<ScCompareSettings> {
        let padj = nonnegative(&self.padj.get(), 1.0).filter(|&n| n > 0.0)?;
        let lfc = nonnegative(&self.lfc.get(), f64::INFINITY)?;
        let min_cells = self.min_cells.get().trim().parse().ok()?;
        Some(ScCompareSettings {
            min_cells: (min_cells > 0).then_some(min_cells)?,
            cutoffs: QuickCutoffs { padj, lfc },
            ..self.settings
        })
    }
}

/// The choices Compare conditions last ran with; Python's have no method
/// (PyDESeq2 always), so theirs reads as the default.
pub fn compare_settings(analysis: &GuidedAnalysis) -> Option<ScCompareSettings> {
    match step(analysis, GuidedStepId::Compare)?.requests.last()? {
        QuickRequest::ScCompare { settings, .. } => Some(*settings),
        QuickRequest::ScComparePython { settings, .. } => Some(ScCompareSettings {
            min_cells: settings.min_cells,
            cutoffs: settings.cutoffs,
            ..ScCompareSettings::default()
        }),
        _ => None,
    }
}

/// The factor compared: the first, Your samples' first column, as in a
/// Bulk analysis (Juanjose, 2026-12-14, Q1364; a factor named condition
/// went first until then, wherever its column was).
pub fn condition_factor(factors: &[QuickFactor]) -> Option<&QuickFactor> {
    factors.first()
}

pub fn condition_levels(samples: &[ScSample], factor: Option<&QuickFactor>) -> Vec<String> {
    let mut levels = Vec::new();
    if let Some(factor) = factor {
        levels.extend(
            factor
                .levels
                .iter()
                .filter(|&level| samples.iter().any(|s| s.condition.as_ref() == Some(level)))
                .cloned(),
        );
    }
    for condition in samples.iter().filter_map(|s| s.condition.as_ref()) {
        if !levels.contains(condition) {
            levels.push(condition.clone());
        }
    }
    levels
}

pub fn recorded_condition_levels(step: &GuidedStep) -> Option<Vec<String>> {
    Vec::deserialize(&step.facts["condition_levels"]).ok()
}

pub struct Design<'a> {
    samples: &'a [ScSample],
    conditions: Vec<String>,
}

impl Design<'_> {
    pub fn description(&self) -> Result<String, &'static str> {
        let Some((lower, others)) = self
            .conditions
            .split_first()
            .filter(|(_, others)| !others.is_empty())
        else {
            return Err(ONE_CONDITION);
        };
        let pairs: Vec<_> = others
            .iter()
            .map(|higher| format!("{higher} vs {lower}"))
            .collect();
        Ok(format!("Compares {} in each cell type.", listed(&pairs)))
    }

    pub fn shares_only(&self) -> Option<String> {
        if self.conditions.len() < 2 {
            return None;
        }
        let mut few = Vec::new();
        let mut one = false;
        for condition in &self.conditions {
            let size = self
                .samples
                .iter()
                .filter(|s| s.condition.as_ref() == Some(condition))
                .count();
            match size {
                0 => few.push(format!("There are no {condition} samples.")),
                1 => {
                    one = true;
                    few.push(format!("There is only 1 {condition} sample."));
                }
                _ => {}
            }
        }
        if few.is_empty() {
            return None;
        }
        let mut reason = format!(
            "Comparing conditions needs at least 2 samples in each condition. {}",
            few.join(" ")
        );
        if one {
            reason.push_str(" With one sample, a difference between conditions can't be told apart from a difference between samples.");
        }
        reason.push_str(" The figure shows each sample's share of each cell type.");
        Some(reason)
    }

    /// Python's request: OmicVerse's pseudobulk and PyDESeq2 on the named
    /// cells, the first condition the reference.
    pub fn python_request(self, settings: ScCompareSettings) -> Option<QuickRequest> {
        (self.conditions.len() >= 2).then(|| QuickRequest::ScComparePython {
            input: sandhill_proto::SC_PYTHON_NAMED.into(),
            samples: self.samples.to_vec(),
            conditions: self.conditions,
            settings: sandhill_proto::ScPythonCompareSettings {
                min_cells: settings.min_cells,
                cutoffs: settings.cutoffs,
            },
            directory: DIRECTORY.into(),
        })
    }

    pub fn request(self, settings: ScCompareSettings) -> Option<QuickRequest> {
        (self.conditions.len() >= 2).then(|| QuickRequest::ScCompare {
            input: NAMED.into(),
            samples: self.samples.to_vec(),
            conditions: self.conditions,
            settings,
            output: COMPARED.into(),
            directory: DIRECTORY.into(),
        })
    }
}

fn from_samples<'a>(analysis: &'a GuidedAnalysis, factors: &[QuickFactor]) -> Option<Design<'a>> {
    let recorded = step(analysis, GuidedStepId::Samples)?;
    let QuickRequest::ScRead { samples } = recorded.requests.last()? else {
        return None;
    };
    let conditions = recorded_condition_levels(recorded)
        .unwrap_or_else(|| condition_levels(samples, condition_factor(factors)));
    Some(Design {
        samples,
        conditions,
    })
}

pub fn design(quick: &Quick) -> Option<Design<'_>> {
    from_samples(analysis(quick)?, factors(&quick.card))
}

#[derive(Deserialize)]
pub struct CellType {
    pub cell_type: String,
    pub compared: bool,
    pub reason: Option<String>,
    pub comparisons: Vec<Comparison>,
}

#[derive(Deserialize)]
pub struct Comparison {
    #[serde(flatten)]
    pub pair: QuickComparison,
    pub file: String,
    pub table: String,
    pub up: u64,
    pub down: u64,
}

pub fn cell_types(step: &GuidedStep) -> Vec<CellType> {
    facts_list(&step.facts["cell_types"])
}

#[derive(Deserialize)]
pub struct ShareChange {
    pub cell_type: String,
    #[serde(flatten)]
    pub pair: QuickComparison,
    pub log2_ratio: Option<f64>,
    pub padj: Option<f64>,
}

pub fn share_changes(step: &GuidedStep) -> Vec<ShareChange> {
    facts_list(&step.facts["shares"])
}

#[cfg(test)]
mod tests {
    use super::{Design, ONE_CONDITION, from_samples};
    use sandhill_proto::{
        GuidedAnalysis, GuidedKind, GuidedStatus, GuidedStep, GuidedStepId, QuickDeMethod,
        QuickFactor, QuickRequest, ScCompareSettings, ScSample,
    };
    use serde_json::json;

    fn record(kind: GuidedKind) -> GuidedAnalysis {
        GuidedAnalysis {
            figure_colours: None,
            reads: None,
            language: Default::default(),
            version: 1,
            kind,
            name: "Test".into(),
            inputs: Vec::new(),
            imaging: None,
            qpcr: None,
            blots: None,
            geo_symbol_package: None,
            steps: kind.steps().iter().copied().map(GuidedStep::new).collect(),
            report_file: None,
            report_sha256: None,
            design: None,
        }
    }

    fn sample(name: &str, condition: &str) -> ScSample {
        ScSample {
            name: name.into(),
            path: format!("data/{name}/filtered_feature_bc_matrix"),
            condition: Some(condition.into()),
        }
    }

    #[test]
    fn single_cell_gains_comparison_and_pathways_after_names() {
        use GuidedStepId::{Clusters, Compare, Markers, Names, Pathways, Quality, Report, Samples};
        let expected = [
            Samples, Quality, Clusters, Markers, Names, Compare, Pathways, Report,
        ];
        assert_eq!(GuidedKind::SingleCell.steps(), expected);
        assert!(!GuidedKind::BulkRnaseq.steps().contains(&Compare));
        let mut older = record(GuidedKind::SingleCell);
        older.steps.retain(|s| !matches!(s.id, Compare | Pathways));
        older.steps.last_mut().unwrap().status = GuidedStatus::Done;
        let encoded = serde_json::to_string(&older).unwrap();
        let mut older: GuidedAnalysis = serde_json::from_str(&encoded).unwrap();
        older.add_missing_steps();
        assert_eq!(
            older.steps.iter().map(|s| s.id).collect::<Vec<_>>(),
            expected
        );
        assert_eq!(older.steps[5].status, GuidedStatus::NotRun);
        assert_eq!(older.steps[6].status, GuidedStatus::NotRun);
        assert_eq!(older.steps[7].status, GuidedStatus::Done);
    }

    #[test]
    fn one_condition_has_a_reason_and_no_request() {
        for conditions in [vec![], vec!["control".into()]] {
            let design = Design {
                samples: &[sample("a", "control")],
                conditions,
            };
            assert_eq!(design.description().unwrap_err(), ONE_CONDITION);
            assert!(design.shares_only().is_none());
            assert!(design.request(ScCompareSettings::default()).is_none());
        }
    }

    #[test]
    fn a_condition_of_one_warns_but_builds_the_request_in_record_order() {
        let mut older = record(GuidedKind::SingleCell);
        let samples = vec![sample("a", "A"), sample("b", "Control"), sample("c", "B")];
        older.steps[0].requests.push(QuickRequest::ScRead {
            samples: samples.clone(),
        });
        let factor = QuickFactor {
            name: "Condition".into(),
            levels: ["Control", "Unused", "B", "A"].map(str::to_owned).into(),
            assignments: Vec::new(),
        };
        let design = from_samples(&older, std::slice::from_ref(&factor)).unwrap();
        assert_eq!(
            design.description().unwrap(),
            "Compares B vs Control and A vs Control in each cell type."
        );
        assert!(design.shares_only().unwrap().contains(
            "There is only 1 Control sample. There is only 1 B sample. There is only 1 A sample."
        ));
        older.steps[0].facts["condition_levels"] = json!(["Control", "A", "B"]);
        let design = from_samples(&older, &[factor]).unwrap();
        assert_eq!(
            design.request(ScCompareSettings::default()).unwrap(),
            QuickRequest::ScCompare {
                input: "results/sc_named.rds".into(),
                samples,
                conditions: ["Control", "A", "B"].map(str::to_owned).into(),
                settings: ScCompareSettings::default(),
                output: "results/sc_compared.rds".into(),
                directory: "results/pseudobulk".into(),
            }
        );
    }

    #[test]
    fn old_comparison_request_loads_without_output_and_ignores_removed_choices() {
        let request: QuickRequest = serde_json::from_value(json!({
            "action": "sc_compare", "input": "results/sc_named.rds", "samples": [],
            "conditions": ["control", "treated"], "directory": "results/pseudobulk",
            "settings": { "method": "limma", "min_cells": 12, "shrink": false, "quality_weights": false },
        })).unwrap();
        let QuickRequest::ScCompare {
            output, settings, ..
        } = request
        else {
            panic!("not compare")
        };
        assert_eq!(output, "results/sc_compared.rds");
        assert_eq!(settings.method, QuickDeMethod::Limma);
        assert_eq!(settings.min_cells, 12);
    }
}
