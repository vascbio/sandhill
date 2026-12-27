//! What an agent may ask of each Guide (`docs/design/ai-guide-plan.md`,
//! Q1325, Q1329, and the peaks Guides, RT-qPCR, Western blot,
//! Immunofluorescence and single-cell: Juanjose, 2026-12-22).

use proptest::prelude::*;
use sandhill_proto::{
    ChipMethod, ChipTarget, GuidedAnalysis, GuidedImaging, GuidedKind, GuidedLanguage,
    GuidedStatus, GuidedStep, GuidedStepId, ImageCheck, ImageCheckStatus, ImageQuality,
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

/// Every Guide, and never a step that runs a pipeline on a server or one
/// the analyst confirms: single-cell's names are theirs.
#[test]
fn an_agent_asks_only_for_steps_the_analyst_does_not_confirm() {
    use GuidedStepId::*;
    for kind in KINDS {
        let sequencing = matches!(
            kind,
            GuidedKind::BulkRnaseq
                | GuidedKind::BulkAtacseq
                | GuidedKind::ChipCut
                | GuidedKind::SingleCell
        );
        assert!(kind.agent_works(), "{kind:?}");
        assert_eq!(kind.agent_cores_step().is_some(), sequencing, "{kind:?}");
        let mut analysis = analysis(kind, &[GuidedStatus::NotRun]);
        if kind == GuidedKind::SingleCell {
            // Python's order holds every step of the list.
            analysis.language = GuidedLanguage::Python;
        }
        let order = analysis.step_order();
        let mut last = 0;
        for step in kind.agent_steps() {
            let at = order.iter().position(|s| s == step).unwrap();
            assert!(at >= last, "{kind:?} lists its steps in the Guide's order");
            last = at;
            let confirmed = matches!(
                step,
                Design | Reads | CountReads | FindPeaks | ReadQuality | Samples | Report
            ) || matches!(
                step,
                Plates | Targets | WellChecks | ReferenceGenes | Blots | Lanes | Bands
            ) || matches!(
                step,
                Images | Channels | CheckCells | PositiveCells | PositiveAreas | Names
            );
            // Western blot's Normalise is the analyst's to confirm;
            // Python single-cell's is a run like any other.
            let confirmed = confirmed || *step == Normalise && kind != GuidedKind::SingleCell;
            assert!(!confirmed, "{kind:?} {step:?}");
        }
        // One card may list what comes right after its step. Between the
        // bulk Guides' steps the analyst confirms nothing; here they do.
        let pairs: Vec<_> = kind
            .agent_steps()
            .windows(2)
            .map(|pair| (pair[0], pair[1], analysis.follows(pair[0], pair[1])))
            .collect();
        match kind {
            GuidedKind::Immunofluorescence => assert_eq!(
                pairs,
                [
                    (ImageQuality, FindCells, true),
                    (FindCells, CompareGroups, false)
                ]
            ),
            GuidedKind::SingleCell => assert_eq!(
                pairs,
                [
                    (Quality, Normalise, true),
                    (Normalise, Clusters, true),
                    (Clusters, Markers, true),
                    (Markers, Compare, false),
                    (Compare, Pathways, true)
                ]
            ),
            _ => assert!(pairs.iter().all(|(.., follows)| *follows), "{kind:?}"),
        }
    }
}

/// One Guide for ChIP-seq, CUT&RUN and CUT&Tag: the antibody, not the
/// method, decides whether Motifs is a step at all (Q981). The other
/// Guides' analyses have every step of their Guide's list.
#[test]
fn a_histone_mark_leaves_motifs_out_of_what_an_agent_asks_for() {
    for kind in KINDS {
        let mut plain = analysis(kind, &[GuidedStatus::NotRun]);
        if kind == GuidedKind::SingleCell {
            // R normalises inside Clusters.
            let mut without = kind.agent_steps().to_vec();
            without.retain(|step| *step != GuidedStepId::Normalise);
            assert_eq!(plain.agent_steps(), without);
            plain.language = GuidedLanguage::Python;
        }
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

/// An immunofluorescence analysis with every step `Done` but `left`, its
/// Channels counting `cells` markers and measuring `areas`, and `fixes`
/// cells corrected by hand.
fn images(left: &[GuidedStepId], cells: usize, areas: usize, fixes: usize) -> GuidedAnalysis {
    let mut analysis = analysis(GuidedKind::Immunofluorescence, &[GuidedStatus::Done]);
    for step in &mut analysis.steps {
        if left.contains(&step.id) {
            step.status = GuidedStatus::OutOfDate;
        }
        if step.id == GuidedStepId::Channels {
            let some = |n| vec![serde_json::json!({}); n];
            step.facts = serde_json::json!({
                "positive_cells": some(cells), "area_markers": some(areas),
            });
        }
        if step.id == GuidedStepId::CheckCells {
            let fixes = (0..fixes).map(|n| (format!("field-{n}"), serde_json::json!([])));
            step.facts = serde_json::json!({
                "corrections": fixes.collect::<serde_json::Map<_, _>>(),
            });
        }
    }
    analysis
}

/// Finding the cells again would drop corrections made by hand, and an
/// analysis of vessels alone finds none: an agent's request can do neither.
#[test]
fn a_request_never_drops_corrections_or_finds_cells_nobody_counts() {
    use GuidedStepId::*;
    assert_eq!(images(&[], 1, 0, 0).agent_problem(FindCells), None);
    let fixed = images(&[], 1, 0, 2);
    assert!(
        fixed
            .agent_problem(FindCells)
            .unwrap()
            .contains("corrections")
    );
    assert_eq!(fixed.waits_for(FindCells), None, "the analyst still can");
    let mut skipped = images(&[FindCells, CheckCells, PositiveCells], 0, 1, 0);
    assert!(skipped.counts_no_cells());
    for (vessels, only) in [
        (false, "only areas are"),
        (true, "only areas and vessels are"),
    ] {
        measure_vessels(&mut skipped, vessels);
        let said = skipped.agent_problem(FindCells).unwrap();
        assert!(said.contains("skipped") && said.contains(only), "{said}");
    }
}

/// The first area marker's vessels measured or not.
fn measure_vessels(analysis: &mut GuidedAnalysis, vessels: bool) {
    let mut steps = analysis.steps.iter_mut();
    let channels = steps.find(|s| s.id == GuidedStepId::Channels).unwrap();
    channels.facts["area_markers"][0]["vessels"] = vessels.into();
}

/// An agent reads Image quality's checks as the page shows them: what is
/// about cells only where cells are counted, in a record of any age.
#[test]
fn image_quality_tells_an_agent_of_cells_only_where_they_are_counted() {
    let bright = "At least 1% of a sample's bright objects shine in every marker channel. Review the examples.";
    let cells = " Leaving them out takes effect once cells are found.";
    for saved in [bright.to_string(), format!("{bright}{cells}")] {
        for (counted, want) in [(1, format!("{bright}{cells}")), (0, bright.to_string())] {
            let mut analysis = images(&[], counted, 1, 0);
            let check = ImageCheck {
                id: "autofluorescence".into(),
                status: ImageCheckStatus::Note,
                text: saved.clone(),
                fields: Vec::new(),
                findings: Vec::new(),
            };
            analysis.imaging = Some(Box::new(GuidedImaging {
                quality: Some(ImageQuality {
                    fields_checked: 1,
                    checks: vec![check],
                    settings_by_group: Vec::new(),
                    needs_settings_confirmation: false,
                    suggest_exclude_autofluorescence: true,
                }),
                ..GuidedImaging::default()
            }));
            let quality = analysis
                .steps
                .iter()
                .find(|s| s.id == GuidedStepId::ImageQuality)
                .unwrap();
            let checks = analysis.checks_of(quality);
            assert_eq!(checks.len(), 1);
            assert_eq!(checks[0].text, want);
        }
    }
}

/// What Compare groups waits for depends on what Channels counts and
/// measures.
#[test]
fn compare_groups_waits_for_the_lines_that_are_used() {
    use GuidedStepId::*;
    let waits = |left: &[GuidedStepId], cells, areas| {
        images(left, cells, areas, 0)
            .waits_for(CompareGroups)
            .map(|(first, _)| first)
    };
    let mut lines = images(&[PositiveAreas], 1, 1, 0);
    for (vessels, come) in [
        (false, "the areas come"),
        (true, "the areas and vessels come"),
    ] {
        measure_vessels(&mut lines, vessels);
        let (first, said) = lines.waits_for(CompareGroups).unwrap();
        assert!(first == PositiveAreas && said.contains(come), "{said}");
    }
    assert_eq!(waits(&[], 1, 1), None);
    assert_eq!(waits(&[PositiveCells], 1, 0), Some(PositiveCells));
    assert_eq!(waits(&[PositiveAreas], 1, 0), None, "no area is measured");
    assert_eq!(waits(&[PositiveAreas], 1, 1), Some(PositiveAreas));
    // Vessels only: the cell steps are skipped.
    assert_eq!(waits(&[FindCells, CheckCells, PositiveCells], 0, 1), None);
    // Cells counted, no marker with a line: once they are checked.
    assert_eq!(waits(&[PositiveCells], 0, 0), None);
    assert_eq!(
        waits(&[CheckCells, PositiveCells], 0, 0),
        Some(PositiveCells)
    );
}

proptest! {
    /// A step waits only for an earlier step of its own Guide that has not
    /// finished, and in Bulk RNA-seq and single-cell for none.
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
        chosen in prop::option::of((0usize..3, 0usize..3)),
    ) {
        let mut analysis = analysis(kind, &statuses);
        if let Some((cells, areas)) = chosen
            && let Some(step) = analysis.steps.iter_mut().find(|s| s.id == GuidedStepId::Channels)
        {
            step.facts = serde_json::json!({
                "positive_cells": vec![0; cells], "area_markers": vec![0; areas],
            });
        }
        let order = analysis.step_order();
        for (at, id) in order.iter().enumerate() {
            let Some((first, words)) = analysis.waits_for(*id) else { continue };
            prop_assert!(!matches!(kind, GuidedKind::BulkRnaseq | GuidedKind::SingleCell));
            prop_assert_eq!(analysis.agent_problem(*id).is_some(), true);
            prop_assert!(words.contains("first"));
            prop_assert!(order[..at].contains(&first));
            let status = analysis.steps.iter().find(|step| step.id == first).unwrap().status;
            prop_assert!(!matches!(status, GuidedStatus::Done | GuidedStatus::Warning));
        }
    }
}
