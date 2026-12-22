//! What an agent may ask of each Guide (`docs/design/ai-guide-plan.md`,
//! Q1325, Q1329, and the two peaks Guides: Juanjose, 2026-12-22).

use proptest::prelude::*;
use sandhill_proto::{
    ChipMethod, ChipTarget, GuidedAnalysis, GuidedKind, GuidedStatus, GuidedStep, GuidedStepId,
};

const KINDS: [GuidedKind; 7] = [
    GuidedKind::BulkRnaseq,
    GuidedKind::BulkAtacseq,
    GuidedKind::ChipCut,
    GuidedKind::SingleCell,
    GuidedKind::Immunofluorescence,
    GuidedKind::Rtqpcr,
    GuidedKind::WesternBlot,
];

fn analysis(kind: GuidedKind, statuses: &[GuidedStatus]) -> GuidedAnalysis {
    let mut analysis: GuidedAnalysis = serde_json::from_value(serde_json::json!({
        "version": 1, "kind": kind, "name": "one", "inputs": [], "steps": [],
    }))
    .unwrap();
    analysis.steps = analysis
        .step_order()
        .iter()
        .zip(statuses.iter().cycle())
        .map(|(id, status)| {
            let mut step = GuidedStep::new(*id);
            step.status = *status;
            step
        })
        .collect();
    analysis
}

/// The bulk Guides only, and never a step that runs a pipeline on a
/// server or one the analyst confirms.
#[test]
fn an_agent_asks_only_for_the_bulk_guides_r_steps() {
    use GuidedStepId::*;
    for kind in KINDS {
        let bulk = matches!(
            kind,
            GuidedKind::BulkRnaseq | GuidedKind::BulkAtacseq | GuidedKind::ChipCut
        );
        assert_eq!(kind.agent_works(), bulk, "{kind:?}");
        assert_eq!(kind.agent_cores_step().is_some(), bulk, "{kind:?}");
        let order = analysis(kind, &[GuidedStatus::NotRun]);
        let mut last = 0;
        for step in kind.agent_steps() {
            let at = order.step_order().iter().position(|s| s == step).unwrap();
            assert!(at >= last, "{kind:?} lists its steps in the Guide's order");
            last = at;
            assert!(
                !matches!(
                    step,
                    Design | Reads | CountReads | FindPeaks | ReadQuality | Samples | Report
                ),
                "{kind:?} {step:?}"
            );
        }
    }
}

/// One Guide for ChIP-seq, CUT&RUN and CUT&Tag: the antibody, not the
/// method, decides whether Motifs is a step at all (Q981). The other
/// Guides' analyses have every step of their Guide's list.
#[test]
fn a_histone_mark_leaves_motifs_out_of_what_an_agent_asks_for() {
    for kind in KINDS {
        let plain = analysis(kind, &[GuidedStatus::NotRun]);
        assert_eq!(plain.agent_steps(), kind.agent_steps(), "{kind:?}");
    }
    for method in ChipMethod::ALL {
        for target in ChipTarget::ALL {
            let mut chip = analysis(GuidedKind::ChipCut, &[GuidedStatus::NotRun]);
            chip.reads = Some(
                serde_json::from_value(serde_json::json!({
                    "selection": {"organism": "human", "samples": [], "sample_sheet": null},
                    "reference": null, "tools": [],
                    "atac": {"assignments": [], "chip": {"method": method, "target": target}},
                }))
                .unwrap(),
            );
            let mut expected = GuidedKind::ChipCut.agent_steps().to_vec();
            expected.retain(|step| target.motifs() || *step != GuidedStepId::Motifs);
            assert_eq!(chip.agent_steps(), expected, "{method:?} {target:?}");
        }
    }
}

proptest! {
    /// A step waits only for an earlier step of its own Guide that has not
    /// finished, and in the Guides without regions for none.
    #[test]
    fn a_step_waits_only_for_an_earlier_unfinished_one(
        kind in prop::sample::select(KINDS.to_vec()),
        statuses in prop::collection::vec(
            prop::sample::select(vec![
                GuidedStatus::NotRun,
                GuidedStatus::OutOfDate,
                GuidedStatus::Done,
                GuidedStatus::Warning,
            ]),
            1..12,
        ),
    ) {
        let analysis = analysis(kind, &statuses);
        let order = analysis.step_order();
        for (at, id) in order.iter().enumerate() {
            let Some((first, words)) = analysis.waits_for(*id) else { continue };
            prop_assert!(kind.peaks());
            prop_assert!(words.contains("first"));
            prop_assert!(order[..at].contains(&first));
            let status = analysis.steps.iter().find(|step| step.id == first).unwrap().status;
            prop_assert!(!matches!(status, GuidedStatus::Done | GuidedStatus::Warning));
        }
    }
}
