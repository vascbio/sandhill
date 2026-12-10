//! The Guide's step states (`docs/design/property-tests-plan.md`, section
//! 3.4). With a few steps and four states each, every mix is tried.

use proptest::prelude::*;
use sandhill_proto::{
    GeneIds, GuidedAnalysis, GuidedKind, GuidedLanguage, GuidedStatus, GuidedStep, GuidedStepId,
    QuickCutoffs, QuickEnrichChoices, QuickEnrichMethod, QuickEnrichSettings, QuickPlot,
    QuickRequest, QuickSettings,
};

use super::{finished, open_step, outdate_after, recut, step};

fn status() -> impl Strategy<Value = GuidedStatus> {
    prop::sample::select(vec![
        GuidedStatus::NotRun,
        GuidedStatus::Done,
        GuidedStatus::Warning,
        GuidedStatus::OutOfDate,
    ])
}

/// Any analysis's steps, in any states.
fn analysis() -> impl Strategy<Value = GuidedAnalysis> {
    (
        prop::sample::select(vec![
            GuidedKind::BulkRnaseq,
            GuidedKind::BulkAtacseq,
            GuidedKind::Immunofluorescence,
            GuidedKind::SingleCell,
        ]),
        prop::sample::select(vec![GuidedLanguage::R, GuidedLanguage::Python]),
        prop::collection::vec(status(), 12),
        // Find changed's count, when its numbers are on record (Q1232:
        // fewer than 10 passes over Pathways).
        prop::option::of(0u64..20),
    )
        .prop_map(|(kind, language, statuses, changed)| GuidedAnalysis {
            figure_colours: None,
            reads: None,
            language,
            version: 1,
            kind,
            name: "TP53 knockdown".into(),
            inputs: Vec::new(),
            imaging: None,
            qpcr: None,
            blots: None,
            geo_symbol_package: None,
            steps: kind
                .steps_in(language)
                .iter()
                .zip(statuses)
                .map(|(id, status)| GuidedStep {
                    status,
                    facts: match changed.filter(|_| *id == GuidedStepId::Changed) {
                        Some(n) => serde_json::json!({"comparisons": [
                            {"table": "de", "counts": {"up": n, "down": 0}}
                        ]}),
                        None => serde_json::Value::Null,
                    },
                    ..GuidedStep::new(*id)
                })
                .collect(),
            report_file: None,
            report_sha256: None,
            design: None,
        })
}

fn statuses(analysis: &GuidedAnalysis) -> Vec<GuidedStatus> {
    analysis.steps.iter().map(|s| s.status).collect()
}

/// The same analysis with Done and Warning swapped, and Not run and Out of
/// date swapped: every decision should treat them alike.
fn swapped(analysis: &GuidedAnalysis) -> GuidedAnalysis {
    let mut other = analysis.clone();
    for step in &mut other.steps {
        step.status = match step.status {
            GuidedStatus::Done => GuidedStatus::Warning,
            GuidedStatus::Warning => GuidedStatus::Done,
            GuidedStatus::NotRun => GuidedStatus::OutOfDate,
            GuidedStatus::OutOfDate => GuidedStatus::NotRun,
        };
    }
    other
}

/// Which steps are done, by the one rule.
fn done(analysis: &GuidedAnalysis) -> Vec<bool> {
    analysis.steps.iter().map(|s| finished(s.status)).collect()
}

fn enrich(method: QuickEnrichMethod) -> QuickRequest {
    QuickRequest::Enrich {
        table: "de_TP53".into(),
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
            tables: vec!["de_go_bp_terms".into()],
            directory: "results".into(),
            regions: None,
        }),
    }
}

fn plot(plot: QuickPlot) -> QuickRequest {
    QuickRequest::Plot {
        plot,
        table: "de_TP53".into(),
        settings: Box::new(QuickSettings::default()),
        output: None,
    }
}

/// The plots of Find Changed Genes that draw the cutoffs.
fn cut_plot(request: &QuickRequest) -> bool {
    matches!(
        request,
        QuickRequest::Plot {
            plot: QuickPlot::Volcano | QuickPlot::Ma | QuickPlot::ResultsHeatmap,
            ..
        }
    )
}

proptest! {
    /// Changing a step puts only the finished steps after it out of date
    /// (`outdate_after`); it and the steps before stay as they are, and
    /// doing it twice changes nothing more. "Done" means Done or Warning:
    /// swapping those, or Not run and Out of date, changes no decision.
    #[test]
    fn a_change_outdates_only_the_finished_steps_after_it(
        analysis in analysis(),
        at in any::<prop::sample::Index>(),
    ) {
        let id = analysis.steps[at.index(analysis.steps.len())].id;
        let at = at.index(analysis.steps.len());
        let mut once = analysis.clone();
        outdate_after(&mut once, id);
        for (n, (before, after)) in analysis.steps.iter().zip(&once.steps).enumerate() {
            let expected = if n > at && finished(before.status) {
                GuidedStatus::OutOfDate
            } else {
                before.status
            };
            prop_assert_eq!(after.status, expected, "step {:?}", before.id);
        }
        let mut twice = once.clone();
        outdate_after(&mut twice, id);
        prop_assert_eq!(statuses(&twice), statuses(&once));

        let mut other = swapped(&analysis);
        outdate_after(&mut other, id);
        let outdated = |a: &GuidedAnalysis, b: &GuidedAnalysis| -> Vec<bool> {
            a.steps.iter().zip(&b.steps).map(|(x, y)| x.status != y.status).collect()
        };
        prop_assert_eq!(outdated(&swapped(&analysis), &other), outdated(&analysis, &once));
    }

    /// The step that opens is the one asked for, else the first not done,
    /// else the last (`open_step`); Warning counts as done and Out of date
    /// as not done.
    #[test]
    fn the_step_that_opens_is_asked_for_else_first_not_done_else_last(
        analysis in analysis(),
        asked in prop::option::of(any::<prop::sample::Index>()),
        foreign in any::<bool>(),
    ) {
        let asked = asked.map(|at| {
            if foreign {
                GuidedStepId::CompareGroups
            } else {
                analysis.steps[at.index(analysis.steps.len())].id
            }
        });
        let opened = open_step(&analysis, asked);
        let has = |id| step(&analysis, id).is_some();
        // Pathways is passed over in a bulk Guide whose Find changed, done,
        // found fewer than 10 (Q1232); a press still opens it.
        let few = step(&analysis, GuidedStepId::Changed).is_some_and(|changed| {
            finished(changed.status)
                && changed.facts["comparisons"][0]["counts"]["up"]
                    .as_u64()
                    .is_some_and(|n| n < 10)
        });
        let bulk = matches!(analysis.kind, GuidedKind::BulkRnaseq | GuidedKind::BulkAtacseq);
        let expected = match asked.filter(|id| has(*id)) {
            Some(id) => Some(id),
            None => analysis
                .steps
                .iter()
                .find(|s| !finished(s.status) && !(bulk && few && s.id == GuidedStepId::Pathways))
                .map(|s| s.id)
                .or_else(|| {
                    (analysis.kind == GuidedKind::Immunofluorescence)
                        .then_some(GuidedStepId::ImageQuality)
                })
                .or_else(|| analysis.steps.last().map(|s| s.id)),
        };
        prop_assert_eq!(opened, expected);
        prop_assert_eq!(open_step(&swapped(&analysis), asked), opened);
        prop_assert_eq!(done(&swapped(&analysis)), done(&analysis));
    }

    /// New cutoffs once Find Changed Genes ran (`recut`): its plots that
    /// draw them take them, Pathways goes out of date only when it ran an
    /// over-representation (GSEA ranks every gene), and Report always when
    /// it was done. Nothing changes before Find Changed Genes is done.
    #[test]
    fn new_cutoffs_outdate_pathways_only_after_over_representation_and_always_report(
        statuses in prop::collection::vec(status(), 5),
        methods in prop::collection::vec(
            prop::sample::select(vec![
                QuickEnrichMethod::ClusterProfiler,
                QuickEnrichMethod::GProfiler,
                QuickEnrichMethod::Fgsea,
            ]),
            0..3,
        ),
        plots in prop::collection::vec(
            prop::sample::select(vec![
                QuickPlot::Volcano,
                QuickPlot::Ma,
                QuickPlot::ResultsHeatmap,
                QuickPlot::UpDown,
                QuickPlot::TopGenes,
            ]),
            0..5,
        ),
        padj in 0.001..0.2f64,
        lfc in 0.0..3.0f64,
    ) {
        let mut before = GuidedAnalysis {
figure_colours: None,
            reads: None,
            language: GuidedLanguage::R,
            version: 1,
            kind: GuidedKind::BulkRnaseq,
            name: "TP53 knockdown".into(),
            inputs: Vec::new(),
            imaging: None,
            qpcr: None,
            blots: None,
            geo_symbol_package: None,
            steps: GuidedKind::BulkRnaseq
                .steps()
                .iter()
                .zip(statuses)
                .map(|(id, status)| GuidedStep { status, ..GuidedStep::new(*id) })
                .collect(),
            report_file: None,
            report_sha256: None,
            design: None,
        };
        let changed_at = before.steps.iter().position(|s| s.id == GuidedStepId::Changed).unwrap();
        before.steps[changed_at].requests = plots.iter().map(|p| plot(*p)).collect();
        let pathways_at = before.steps.iter().position(|s| s.id == GuidedStepId::Pathways).unwrap();
        before.steps[pathways_at].requests = methods.iter().map(|m| enrich(*m)).collect();
        let cutoffs = QuickCutoffs { padj, lfc };

        let mut after = before.clone();
        let redrawn = recut(&mut after, cutoffs);
        if !finished(before.steps[changed_at].status) {
            prop_assert_eq!(&after, &before);
            prop_assert!(redrawn.is_empty());
            return Ok(());
        }
        for (old, new) in before.steps.iter().zip(&after.steps) {
            let expected = match old.id {
                GuidedStepId::Pathways
                    if finished(old.status) && methods.iter().any(|m| !m.is_gsea()) =>
                {
                    GuidedStatus::OutOfDate
                }
                GuidedStepId::Report if finished(old.status) => GuidedStatus::OutOfDate,
                _ => old.status,
            };
            prop_assert_eq!(new.status, expected, "{:?}", old.id);
        }
        for (old, new) in before.steps[changed_at]
            .requests
            .iter()
            .zip(&after.steps[changed_at].requests)
        {
            if let (QuickRequest::Plot { settings: was, .. }, QuickRequest::Plot { settings: now, .. }) =
                (old, new)
            {
                let wanted = if cut_plot(old) { cutoffs } else { was.cutoffs };
                prop_assert_eq!(now.cutoffs, wanted);
            }
        }
        let cut: Vec<_> = after.steps[changed_at].requests.iter().filter(|r| cut_plot(r)).cloned().collect();
        prop_assert_eq!(redrawn, cut);
        prop_assert_eq!(&after.steps[pathways_at].requests, &before.steps[pathways_at].requests);
    }
}
