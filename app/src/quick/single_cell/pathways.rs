//! scop Pathways takes the saved condition comparison and the sample organism.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{App, Context, Entity, Window};
use sandhill_proto::{
    GuidedAnalysis, GuidedStatus, GuidedStep, GuidedStepId, QuickCard, QuickComparison,
    QuickCutoffs, QuickRequest, ScEnrichMethod, ScPathwaysSettings,
};
use serde::Deserialize;

use super::compare::compare_settings;
use super::{COMPARED, analysis, facts_list, field, nonnegative};
use crate::quick::guided::{finished, step, step_mut};
use crate::workbench::Workbench;

pub(crate) const RERUN_COMPARE: &str =
    "Run Compare conditions again to make the saved results that Pathways now needs.";
pub(crate) const DATABASES: [(&str, &str); 7] = [
    ("GO_BP", "GO biological process"),
    ("GO_CC", "GO cellular component"),
    ("GO_MF", "GO molecular function"),
    ("KEGG", "KEGG"),
    ("Reactome", "Reactome"),
    ("WikiPathway", "WikiPathways"),
    ("TRRUST", "TRRUST (human only)"),
];

pub(crate) struct PathwaysForm {
    pub method: ScEnrichMethod,
    pub db: String,
    pub simplify: bool,
    pub term_padj: Entity<InputState>,
    pub min_size: Entity<InputState>,
    pub max_size: Entity<InputState>,
}

impl PathwaysForm {
    pub(super) fn new(
        analysis: &GuidedAnalysis,
        window: &mut Window,
        cx: &mut Context<Workbench>,
    ) -> Self {
        let (defaults, saved) = (ScPathwaysSettings::default(), recorded_settings(analysis));
        let s = saved.unwrap_or(&defaults);
        let term_padj = field(window, cx, "", s.term_padj.to_string());
        let min_size = field(window, cx, "", s.min_size.to_string());
        let max_size = field(window, cx, "", s.max_size.to_string());
        for input in [&term_padj, &min_size, &max_size] {
            cx.subscribe_in(input, window, |this, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.sc_pathways_choice_changed(cx);
                }
            })
            .detach();
        }
        Self {
            method: s.method,
            db: s.db.clone(),
            simplify: s.simplify,
            term_padj,
            min_size,
            max_size,
        }
    }

    pub(crate) fn can_simplify(&self) -> bool {
        self.db.starts_with("GO_")
    }

    pub(crate) fn value(&self, cx: &App) -> Option<ScPathwaysSettings> {
        let min_size = self.min_size.read(cx).value().trim().parse().ok()?;
        let max_size = self.max_size.read(cx).value().trim().parse().ok()?;
        let size_ok = min_size > 0 && min_size <= max_size;
        Some(ScPathwaysSettings {
            method: self.method,
            db: self.db.clone(),
            simplify: self.can_simplify() && self.simplify,
            term_padj: nonnegative(&self.term_padj.read(cx).value(), 1.0).filter(|&n| n > 0.0)?,
            min_size: size_ok.then_some(min_size)?,
            max_size,
        })
    }
}

fn recorded_settings(analysis: &GuidedAnalysis) -> Option<&ScPathwaysSettings> {
    match step(analysis, GuidedStepId::Pathways)?.requests.last()? {
        QuickRequest::ScPathways { settings, .. } => Some(settings),
        _ => None,
    }
}

/// Results from the old enrichment template remain in the record but cannot
/// stand in for a scop Pathways run.
pub(in crate::quick) fn outdate_legacy(analysis: &mut GuidedAnalysis) {
    if analysis.kind == sandhill_proto::GuidedKind::SingleCell
        && let Some(step) = step_mut(analysis, GuidedStepId::Pathways)
        && finished(step.status)
        && step
            .requests
            .iter()
            .any(|r| matches!(r, QuickRequest::Enrich { .. }))
    {
        step.status = GuidedStatus::OutOfDate;
    }
}

pub(crate) struct Source<'a> {
    pub organism: &'a str,
    changed: bool,
    cutoffs: QuickCutoffs,
}

pub(crate) fn source<'a>(
    analysis: &'a GuidedAnalysis,
    card: &'a QuickCard,
) -> Result<Source<'a>, &'static str> {
    let compare = step(analysis, GuidedStepId::Compare)
        .filter(|s| finished(s.status))
        .ok_or("Compare conditions first.")?;
    let organism = super::sc_organism(step(analysis, GuidedStepId::Samples), card)
        .filter(|&o| matches!(o, "human" | "mouse"))
        .ok_or("Pathways need human or mouse genes for now. The organism could not be told from the gene names in Your samples.")?;
    let mut comparisons = compare.facts["cell_types"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["compared"].as_bool() == Some(true))
        .flat_map(|row| row["comparisons"].as_array().into_iter().flatten())
        .peekable();
    if comparisons.peek().is_none() {
        return Err("No cell types could be compared, so there are no pathways to look for.");
    }
    if !compare.outputs.iter().any(|file| file == COMPARED) {
        return Err(RERUN_COMPARE);
    }
    let cutoffs = compare_settings(analysis)
        .ok_or("Compare conditions first.")?
        .cutoffs;
    let changed = comparisons.any(|result| {
        result["up"].as_u64().unwrap_or_default() > 0
            || result["down"].as_u64().unwrap_or_default() > 0
    });
    Ok(Source {
        organism,
        changed,
        cutoffs,
    })
}

impl Source<'_> {
    pub(crate) fn blocked(&self, method: ScEnrichMethod, db: &str) -> Option<&'static str> {
        if db == "TRRUST" && self.organism != "human" {
            Some("TRRUST is available for human genes only.")
        } else if !self.changed && method == ScEnrichMethod::Ora {
            Some(
                "No comparison found changed genes for over-representation. GSEA can use all tested genes.",
            )
        } else {
            None
        }
    }

    fn request(&self, settings: ScPathwaysSettings) -> QuickRequest {
        QuickRequest::ScPathways {
            input: COMPARED.into(),
            organism: self.organism.into(),
            cutoffs: self.cutoffs,
            settings,
            directory: "results/pathways".into(),
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct PathwayResult {
    pub cell_type: String,
    #[serde(flatten)]
    pub pair: QuickComparison,
    pub up: u64,
    pub down: u64,
    pub tables: Vec<TermTable>,
}

#[derive(Deserialize)]
pub(crate) struct TermTable {
    pub direction: String,
    pub table: String,
    pub file: String,
}

pub(crate) fn results(step: &GuidedStep) -> Vec<PathwayResult> {
    facts_list(&step.facts["pathways"])
}

fn outdate_choices(analysis: &mut GuidedAnalysis) {
    if let Some(pathways) =
        step_mut(analysis, GuidedStepId::Pathways).filter(|s| finished(s.status))
    {
        pathways.status = GuidedStatus::OutOfDate;
    }
}

impl Workbench {
    fn sc_pathways_choice_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(q) = &self.quick
            && let Some(a) = analysis(q)
            && let Some(form) = &q.sc.pathways
            && step(a, GuidedStepId::Pathways).is_some_and(|s| finished(s.status))
            && form.value(cx).as_ref() != recorded_settings(a)
        {
            self.guided_update(outdate_choices, cx);
        }
        cx.notify();
    }

    pub(crate) fn sc_change_pathways(
        &mut self,
        change: impl FnOnce(&mut PathwaysForm),
        cx: &mut Context<Self>,
    ) {
        if let Some(form) = self.quick_mut().and_then(|q| q.sc.pathways.as_mut()) {
            change(form);
            self.sc_pathways_choice_changed(cx);
        }
    }

    pub(crate) fn sc_run_pathways(&mut self, cx: &mut Context<Self>) {
        let Some(q) = self.quick.as_ref() else { return };
        let Some(a) = analysis(q) else { return };
        let Some(settings) = q.sc.pathways.as_ref().and_then(|form| form.value(cx)) else {
            return;
        };
        let source = match source(a, &q.card) {
            Ok(source) => source,
            Err(reason) => return self.guided_fail(reason, cx),
        };
        if let Some(reason) = source.blocked(settings.method, &settings.db) {
            return self.guided_fail(reason, cx);
        }
        self.sc_run_step(
            GuidedStepId::Pathways,
            "Finding enriched pathways…",
            source.request(settings),
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{RERUN_COMPARE, outdate_choices, source};
    use sandhill_proto::{
        GuidedAnalysis, GuidedKind, GuidedStatus, GuidedStep, GuidedStepId, Known, QuickCard,
        QuickCutoffs, QuickRequest, ScCompareSettings, ScEnrichMethod, ScPathwaysSettings,
    };
    use serde_json::json;

    fn record(organism: &str) -> GuidedAnalysis {
        let kind = GuidedKind::SingleCell;
        let mut analysis = GuidedAnalysis {
            version: 1,
            kind,
            name: "Test".into(),
            inputs: Vec::new(),
            geo_symbol_package: None,
            steps: kind.steps().iter().copied().map(GuidedStep::new).collect(),
            report_file: None,
            report_sha256: None,
        };
        analysis.steps[0].facts = json!({"organism": organism});
        let compare = &mut analysis.steps[5];
        compare.status = GuidedStatus::Done;
        let output = "results/sc_compared.rds";
        compare.outputs.push(output.into());
        compare.requests.push(QuickRequest::ScCompare {
            input: "results/sc_named.rds".into(),
            output: output.into(),
            directory: "results/pseudobulk".into(),
            samples: Vec::new(),
            conditions: vec!["control".into(), "treated".into()],
            settings: ScCompareSettings {
                cutoffs: QuickCutoffs {
                    padj: 0.02,
                    lfc: 0.4,
                },
                ..Default::default()
            },
        });
        compare.facts = json!({"cell_types": [{"cell_type": "T cells", "compared": true, "comparisons": [
            {"higher": "treated", "lower": "control", "file": "results/pseudobulk/T_cells/changed_treated_vs_control.csv", "table": "pb_T_cells_treated_vs_control", "up": 1, "down": 0}
        ]}]});
        analysis
    }

    #[test]
    fn builds_one_sc_pathways_request_from_organism_and_comparison_cutoffs() {
        let settings = ScPathwaysSettings {
            method: ScEnrichMethod::Gsea,
            ..Default::default()
        };
        let a = record("mouse");
        assert_eq!(
            source(&a, &QuickCard::default())
                .unwrap()
                .request(settings.clone()),
            QuickRequest::ScPathways {
                input: "results/sc_compared.rds".into(),
                organism: "mouse".into(),
                cutoffs: QuickCutoffs {
                    padj: 0.02,
                    lfc: 0.4
                },
                settings,
                directory: "results/pathways".into(),
            }
        );
    }

    #[test]
    fn unsupported_organisms_and_old_compare_outputs_cannot_run() {
        let card = QuickCard::default();
        let a = record("zebrafish");
        assert!(source(&a, &card).err().unwrap().contains("human or mouse"));
        let mut a = record("human");
        a.steps[5].outputs.clear();
        assert_eq!(source(&a, &card).err(), Some(RERUN_COMPARE));
    }

    #[test]
    fn a_recorded_organism_stands_in_when_gene_names_dont_tell() {
        let mut a = record("human");
        a.steps[0].facts = json!({});
        let mut card = QuickCard::default();
        assert!(source(&a, &card).is_err());
        card.organism = Some(Known::told("human".to_owned()));
        assert_eq!(source(&a, &card).unwrap().organism, "human");
    }

    #[test]
    fn a_pathway_choice_outdates_only_pathways() {
        let mut a = record("human");
        for s in &mut a.steps {
            s.status = GuidedStatus::Done;
        }
        outdate_choices(&mut a);
        for s in &a.steps {
            assert_eq!(
                s.status,
                if s.id == GuidedStepId::Pathways {
                    GuidedStatus::OutOfDate
                } else {
                    GuidedStatus::Done
                }
            );
        }
    }
}
