//! Sample-level condition comparisons and pathways from their saved tables.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{App, Context, Entity, Window};
use sandhill_proto::{
    GeneIds, GuidedAnalysis, GuidedStatus, GuidedStep, GuidedStepId, QuickComparison, QuickCutoffs,
    QuickEnrichChoices, QuickEnrichSettings, QuickFactor, QuickRequest, ScCompareSettings,
    ScSample,
};
use serde::{Deserialize, Serialize};

use super::{NAMED, analysis, facts_list, field, nonnegative, outdate_run, ready_before};
use crate::quick::guided::{comparison_label, finished, listed, outdate_after, step, step_mut};
use crate::quick::pathways::{
    found_any, plot_request, result_plots, simplify_applies, validate_choices,
};
use crate::quick::{Quick, factors};
use crate::workbench::Workbench;

const DIRECTORY: &str = "results/pseudobulk";
pub(crate) const SUMMARY: &str = "pb_summary";
pub(crate) const SUMMARY_FILE: &str = "results/pseudobulk/summary.csv";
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

fn compare_settings(analysis: &GuidedAnalysis) -> Option<ScCompareSettings> {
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

fn changed(types: &[CellType]) -> impl Iterator<Item = (&str, &Comparison)> {
    types.iter().filter(|row| row.compared).flat_map(|row| {
        row.comparisons
            .iter()
            .filter(|result| result.up > 0 || result.down > 0)
            .map(|result| (row.cell_type.as_str(), result))
    })
}

pub(crate) struct PathwayInputs<'a> {
    pub types: Vec<CellType>,
    organism: &'a str,
    cutoffs: QuickCutoffs,
}

pub(crate) fn pathway_inputs(analysis: &GuidedAnalysis) -> Result<PathwayInputs<'_>, &'static str> {
    let compare = step(analysis, GuidedStepId::Compare)
        .filter(|s| finished(s.status))
        .ok_or("Compare conditions first.")?;
    let types = cell_types(compare);
    if changed(&types).next().is_none() {
        return Err("No comparison found changed genes, so there are no pathways to look for.");
    }
    let organism = step(analysis, GuidedStepId::Samples).and_then(|s| s.facts["organism"].as_str())
        .filter(|&o| matches!(o, "human" | "mouse"))
        .ok_or("Pathways need human or mouse genes for now. The organism could not be told from the gene names in Your samples.")?;
    let cutoffs = compare_settings(analysis)
        .ok_or("Compare conditions first.")?
        .cutoffs;
    Ok(PathwayInputs {
        types,
        organism,
        cutoffs,
    })
}

fn pathway_requests(
    input: &PathwayInputs<'_>,
    mut choices: QuickEnrichChoices,
) -> Vec<QuickRequest> {
    choices.simplify &= simplify_applies(&choices);
    changed(&input.types)
        .flat_map(|(_, c)| {
            let table = &c.table;
            let tables = if choices.method.is_gsea() {
                vec![format!("{table}_gsea")]
            } else {
                vec![format!("{table}_up"), format!("{table}_down")]
            };
            [
                QuickRequest::Load {
                    file: c.file.clone(),
                    sheet: None,
                    name: table.clone(),
                },
                QuickRequest::Enrich {
                    table: table.clone(),
                    settings: Box::new(QuickEnrichSettings {
                        gene: "gene".into(),
                        ids: GeneIds::Symbol,
                        organism: input.organism.into(),
                        fc: "log2FoldChange".into(),
                        padj: "padj".into(),
                        pvalue: Some("pvalue".into()),
                        cutoffs: input.cutoffs,
                        choices: choices.clone(),
                        comparison: Some(c.pair.clone()),
                        object: format!("{table}_enrich"),
                        tables,
                        directory: "results".into(),
                    }),
                },
            ]
        })
        .collect()
}

#[derive(Serialize, Deserialize)]
pub(crate) struct PathwayResult {
    pub table: String,
    pub up: u64,
    pub down: u64,
}

pub(crate) fn pathway_results(step: &GuidedStep) -> Vec<PathwayResult> {
    facts_list(&step.facts["comparisons"])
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

    pub(crate) fn sc_run_pathways(&mut self, cx: &mut Context<Self>) {
        let Some(a) = self
            .quick
            .as_ref()
            .and_then(analysis)
            .filter(|a| ready_before(a, GuidedStepId::Pathways))
        else {
            return;
        };
        let inputs = match pathway_inputs(a) {
            Ok(inputs) => inputs,
            Err(err) => return self.guided_fail(err, cx),
        };
        let choices = match self.quick_typed_enrichment(cx).and_then(|choices| {
            validate_choices(&choices)?;
            Ok(choices)
        }) {
            Ok(choices) => choices,
            Err(err) => return self.guided_fail(err, cx),
        };
        let requests = pathway_requests(&inputs, choices);
        let labels: Vec<_> = changed(&inputs.types)
            .map(|(cell_type, c)| format!("{cell_type}: {}", comparison_label(&c.pair)))
            .collect();
        self.guided_run(
            "Finding enriched pathways…",
            requests,
            move |this, requests, results, _, cx| {
                let mut said = Vec::new();
                let mut outputs = Vec::new();
                let mut tables = Vec::new();
                let mut methods = None;
                let mut comparisons = Vec::new();
                let mut plots = Vec::new();
                let enriched = requests
                    .iter()
                    .zip(results)
                    .filter_map(|(request, result)| match request {
                        QuickRequest::Enrich { table, settings } => Some((table, settings, result)),
                        _ => None,
                    });
                let mut plot = None;
                for ((table, settings, result), label) in enriched.zip(labels) {
                    this.quick_keep_gmt(&result);
                    if let Some(sentence) = &result.sentence {
                        said.push(format!("{label}: {sentence}"));
                    }
                    if methods.is_none() {
                        methods = result.facts["methods"].as_str().map(str::to_owned);
                    }
                    comparisons.push(PathwayResult {
                        table: table.clone(),
                        up: result.facts["up"].as_u64().unwrap_or_default(),
                        down: result.facts["down"].as_u64().unwrap_or_default(),
                    });
                    if found_any(&result) {
                        let first = result_plots(settings.choices.method)[0];
                        plots.push((plot_request(first, settings), label));
                        plot = Some(first);
                    }
                    outputs.push(format!("{}/{}.rds", settings.directory, settings.object));
                    outputs.extend(result.tables.iter().map(|t| t.file.clone()));
                    tables.extend(result.tables);
                }
                this.guided_add_tables(tables, cx);
                this.guided_update(
                    |a| {
                        if let Some(s) = step_mut(a, GuidedStepId::Pathways) {
                            s.status = GuidedStatus::Done;
                            s.requests = requests;
                            s.outputs = outputs;
                            s.sentence = (!said.is_empty()).then(|| said.join(" "));
                            s.methods = methods;
                            s.facts = serde_json::json!({ "comparisons": comparisons });
                        }
                        outdate_after(a, GuidedStepId::Pathways);
                    },
                    cx,
                );
                if let Some(plot) = plot {
                    this.guided_plots_into(GuidedStepId::Pathways, plot, plots, false, cx);
                }
            },
            cx,
        );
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
    use super::{Design, ONE_CONDITION, from_samples, pathway_inputs, pathway_requests};
    use sandhill_proto::{
        GuidedAnalysis, GuidedKind, GuidedStatus, GuidedStep, GuidedStepId, QuickCutoffs,
        QuickEnrichChoices, QuickEnrichMethod, QuickFactor, QuickRequest, ScCompareSettings,
        ScSample,
    };
    use serde_json::json;

    fn record(kind: GuidedKind) -> GuidedAnalysis {
        GuidedAnalysis {
            version: 1,
            kind,
            name: "Test".into(),
            inputs: Vec::new(),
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
                directory: "results/pseudobulk".into(),
            }
        );
    }

    #[test]
    fn pathways_load_and_enrich_each_changed_comparison_in_cell_type_order() {
        let mut a = record(GuidedKind::SingleCell);
        a.steps[0].facts = json!({"organism":"mouse"});
        let compare = &mut a.steps[5];
        compare.status = GuidedStatus::Warning;
        let cutoffs = QuickCutoffs {
            padj: 0.02,
            lfc: 0.4,
        };
        compare.requests.push(QuickRequest::ScCompare {
            input: "results/sc_named.rds".into(),
            samples: Vec::new(),
            conditions: Vec::new(),
            settings: ScCompareSettings {
                cutoffs,
                ..Default::default()
            },
            directory: "results/pseudobulk".into(),
        });
        let comparison = |table: &str, higher: &str, up, down| {
            json!({
                "higher": higher, "lower": "control", "table": table, "file": format!("results/pseudobulk/{table}.csv"), "up": up, "down": down,
            })
        };
        compare.facts = json!({"cell_types": [
            {"cell_type":"B cells", "compared":true, "reason":null, "comparisons":[comparison("pb_b_a", "A", 1, 0), comparison("pb_b_b", "B", 0, 1)]},
            {"cell_type":"T cells", "compared":true, "reason":null, "comparisons":[comparison("pb_t_a", "A", 0, 0), comparison("pb_t_b", "B", 2, 3)]},
            {"cell_type":"Unknown", "compared":false, "reason":"Too few cells", "comparisons":[]},
        ]});
        let inputs = pathway_inputs(&a).unwrap();
        for method in [QuickEnrichMethod::ClusterProfiler, QuickEnrichMethod::Fgsea] {
            let requests = pathway_requests(
                &inputs,
                QuickEnrichChoices {
                    method,
                    ..Default::default()
                },
            );
            assert_eq!(requests.len(), 6);
            for (chunk, expected) in requests
                .as_chunks::<2>()
                .0
                .iter()
                .zip(["pb_b_a", "pb_b_b", "pb_t_b"])
            {
                let [
                    QuickRequest::Load { file, name, .. },
                    QuickRequest::Enrich { table, settings },
                ] = chunk
                else {
                    panic!("expected a Load and Enrich")
                };
                assert_eq!(file, &format!("results/pseudobulk/{expected}.csv"));
                assert_eq!(name, expected);
                assert_eq!(table, expected);
                assert_eq!(settings.object, format!("{expected}_enrich"));
                let suffixes = if method.is_gsea() {
                    &["gsea"][..]
                } else {
                    &["up", "down"][..]
                };
                assert_eq!(
                    settings.tables,
                    suffixes
                        .iter()
                        .map(|suffix| format!("{expected}_{suffix}"))
                        .collect::<Vec<_>>()
                );
                assert_eq!(settings.organism, "mouse");
                assert_eq!(settings.cutoffs, cutoffs);
                assert_eq!(settings.comparison.as_ref().unwrap().lower, "control");
            }
        }
    }
}
