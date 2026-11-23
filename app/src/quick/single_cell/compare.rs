//! Sample-level condition comparisons and pathways from their saved tables.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{App, Context, Entity, Window};
use sandhill_proto::{
    GuidedAnalysis, GuidedStep, GuidedStepId, QuickComparison, QuickCutoffs, QuickFactor,
    QuickRequest, ScCompareSettings, ScSample,
};
use serde::Deserialize;

use super::{COMPARED, NAMED, analysis, facts_list, field, nonnegative, outdate_run};
use crate::quick::guided::{listed, step};
use crate::quick::{Quick, factors};
use crate::workbench::Workbench;

const DIRECTORY: &str = "results/pseudobulk";
pub(crate) const SUMMARY: &str = "pb_summary";
pub(crate) const SUMMARY_FILE: &str = "results/pseudobulk/summary.csv";
pub(crate) const SHARES: &str = "pb_shares";
pub(crate) const SHARES_FILE: &str = "results/pseudobulk/shares.csv";
pub(crate) const ONE_CONDITION: &str = "Your samples are all in one condition, so there is nothing to compare. Give each sample its condition in Your samples to compare them.";

pub(crate) struct CompareForm {
    pub settings: ScCompareSettings,
    pub editor: Option<CompareEditor>,
}

pub(crate) struct CompareEditor {
    pub settings: ScCompareSettings,
    pub padj: Entity<InputState>,
    pub lfc: Entity<InputState>,
    pub min_cells: Entity<InputState>,
}

impl CompareForm {
    pub(super) fn new(analysis: &GuidedAnalysis) -> Self {
        let settings = compare_settings(analysis).unwrap_or_default();
        Self {
            settings,
            editor: None,
        }
    }
}

impl CompareEditor {
    pub(crate) fn value(&self, cx: &App) -> Option<ScCompareSettings> {
        let padj = nonnegative(&self.padj.read(cx).value(), 1.0).filter(|&n| n > 0.0)?;
        let lfc = nonnegative(&self.lfc.read(cx).value(), f64::INFINITY)?;
        let min_cells = self.min_cells.read(cx).value().trim().parse().ok()?;
        Some(ScCompareSettings {
            min_cells: (min_cells > 0).then_some(min_cells)?,
            cutoffs: QuickCutoffs { padj, lfc },
            ..self.settings
        })
    }
}

pub(super) fn compare_settings(analysis: &GuidedAnalysis) -> Option<ScCompareSettings> {
    match step(analysis, GuidedStepId::Compare)?.requests.last()? {
        QuickRequest::ScCompare { settings, .. } => Some(*settings),
        _ => None,
    }
}

pub(super) fn condition_factor(factors: &[QuickFactor]) -> Option<&QuickFactor> {
    factors
        .iter()
        .find(|f| f.name.eq_ignore_ascii_case("condition"))
        .or_else(|| factors.first())
}

pub(super) fn condition_levels(samples: &[ScSample], factor: Option<&QuickFactor>) -> Vec<String> {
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

pub(super) fn recorded_condition_levels(step: &GuidedStep) -> Option<Vec<String>> {
    Vec::deserialize(&step.facts["condition_levels"]).ok()
}

pub(crate) struct Design<'a> {
    samples: &'a [ScSample],
    conditions: Vec<String>,
}

impl Design<'_> {
    pub(crate) fn description(&self) -> Result<String, &'static str> {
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

    pub(crate) fn shares_only(&self) -> Option<String> {
        if self.conditions.len() < 2 {
            return None;
        }
        let few: Vec<_> = self
            .conditions
            .iter()
            .filter_map(|condition| {
                let size = self
                    .samples
                    .iter()
                    .filter(|s| s.condition.as_ref() == Some(condition))
                    .count();
                (size < 2).then(|| format!("{condition} has {size}"))
            })
            .collect();
        (!few.is_empty()).then(|| format!(
            "Comparing conditions needs at least 2 samples in each condition; {}. With one sample, a difference between conditions can't be told apart from a difference between samples. The figure shows each sample's share of each cell type.",
            listed(&few),
        ))
    }

    fn request(self, settings: ScCompareSettings) -> Option<QuickRequest> {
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

pub(crate) fn design(quick: &Quick) -> Option<Design<'_>> {
    from_samples(analysis(quick)?, factors(&quick.card))
}

#[derive(Deserialize)]
pub(crate) struct CellType {
    pub cell_type: String,
    pub compared: bool,
    pub reason: Option<String>,
    pub comparisons: Vec<Comparison>,
}

#[derive(Deserialize)]
pub(crate) struct Comparison {
    #[serde(flatten)]
    pub pair: QuickComparison,
    pub file: String,
    pub table: String,
    pub up: u64,
    pub down: u64,
}

pub(crate) fn cell_types(step: &GuidedStep) -> Vec<CellType> {
    facts_list(&step.facts["cell_types"])
}

#[derive(Deserialize)]
pub(crate) struct ShareChange {
    pub cell_type: String,
    #[serde(flatten)]
    pub pair: QuickComparison,
    pub log2_ratio: Option<f64>,
    pub padj: Option<f64>,
}

pub(crate) fn share_changes(step: &GuidedStep) -> Vec<ShareChange> {
    facts_list(&step.facts["shares"])
}

impl Workbench {
    pub(crate) fn sc_open_compare_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.quick_mut().and_then(|q| q.sc.compare.as_mut()) else {
            return;
        };
        let settings = form.settings;
        let padj = field(window, cx, "", settings.cutoffs.padj.to_string());
        let lfc = field(window, cx, "", settings.cutoffs.lfc.to_string());
        let min_cells = field(window, cx, "", settings.min_cells.to_string());
        for input in [&padj, &lfc, &min_cells] {
            cx.subscribe_in(input, window, |_, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
            .detach();
        }
        form.editor = Some(CompareEditor {
            settings,
            padj,
            lfc,
            min_cells,
        });
        cx.notify();
    }

    pub(crate) fn sc_change_compare_choice(
        &mut self,
        change: impl FnOnce(&mut ScCompareSettings),
        cx: &mut Context<Self>,
    ) {
        if let Some(editor) = self
            .quick_mut()
            .and_then(|q| q.sc.compare.as_mut())
            .and_then(|f| f.editor.as_mut())
        {
            change(&mut editor.settings);
            cx.notify();
        }
    }

    pub(crate) fn sc_close_compare_choices(&mut self, apply: bool, cx: &mut Context<Self>) {
        let Some(form) = self.quick_mut().and_then(|q| q.sc.compare.as_mut()) else {
            return;
        };
        if apply {
            let Some(settings) = form.editor.as_ref().and_then(|editor| editor.value(cx)) else {
                return;
            };
            let changed = settings != form.settings;
            form.settings = settings;
            form.editor = None;
            if changed {
                self.guided_update(|a| outdate_run(a, GuidedStepId::Compare), cx);
            }
        } else {
            form.editor = None;
        }
        cx.notify();
    }

    pub(crate) fn sc_run_compare(&mut self, cx: &mut Context<Self>) {
        let Some(q) = self.quick.as_ref() else { return };
        let Some(form) = &q.sc.compare else { return };
        let Some(request) = design(q).and_then(|design| design.request(form.settings)) else {
            return;
        };
        self.sc_run_step(GuidedStepId::Compare, "Comparing conditions…", request, cx);
    }

    /// Nested comparison tables are loaded on demand when reopening a project.
    pub(crate) fn sc_open_result_table(
        &mut self,
        table: String,
        file: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .quick
            .as_ref()
            .is_some_and(|q| q.tables.iter().any(|t| t.name == table && t.file == file))
        {
            self.quick_view_output(table, window, cx);
            return;
        }
        let request = QuickRequest::Load {
            file,
            sheet: None,
            name: table,
        };
        self.guided_run(
            None,
            "Opening the table…",
            vec![request],
            |this, _, mut results, window, cx| {
                let Some(table) = results.pop().and_then(|result| result.table) else {
                    return this.guided_fail("The table couldn't be read.", cx);
                };
                let name = table.name.clone();
                this.guided_add_tables([table], cx);
                this.quick_view_output(name, window, cx);
            },
            cx,
        );
    }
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
            version: 1,
            kind,
            name: "Test".into(),
            inputs: Vec::new(),
            geo_symbol_package: None,
            steps: kind.steps().iter().copied().map(GuidedStep::new).collect(),
            report_file: None,
            report_sha256: None,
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
        assert!(
            design
                .shares_only()
                .unwrap()
                .contains("Control has 1, B has 1 and A has 1")
        );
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
