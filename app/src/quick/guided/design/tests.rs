//! Experiment design in the Guide: where it opens, its skipped line, the
//! faint steps of a small RNA plan, Batches, and Bulk ATAC-seq's plan.
//! Human studies only.

use sandhill_proto::{
    DesignAnswers, DesignCollected, DesignGroup, DesignRna, DesignStart, GuidedAnalysis,
    GuidedDesign, GuidedInput, GuidedInputRole, GuidedKind, GuidedLanguage, GuidedStatus,
    GuidedStep, GuidedStepId,
};

use super::super::{open_step, step};
use super::{batches_line, next_batches, passed_over, skipped, small_rna_plan};

fn analysis(start: DesignStart, counts: bool) -> GuidedAnalysis {
    let mut analysis = GuidedAnalysis {
        figure_colours: None,
        version: 1,
        kind: GuidedKind::BulkRnaseq,
        language: GuidedLanguage::R,
        name: "Tumour and normal".into(),
        inputs: if counts {
            vec![GuidedInput {
                role: GuidedInputRole::Counts,
                file: "data/counts.csv".into(),
                sha256: String::new(),
                source: "/data/counts.csv".into(),
                bytes: None,
                downloaded: None,
                sample: None,
            }]
        } else {
            Vec::new()
        },
        reads: None,
        imaging: None,
        qpcr: None,
        blots: None,
        geo_symbol_package: None,
        steps: Vec::new(),
        report_file: None,
        report_sha256: None,
        design: Some(Box::new(GuidedDesign::new(start))),
    };
    analysis.add_missing_steps();
    analysis
}

#[test]
fn a_plan_opens_on_experiment_design_and_its_reads_wait() {
    let plan = analysis(DesignStart::Planned, false);
    assert!(plan.waits_for_reads());
    let ids: Vec<GuidedStepId> = plan.steps.iter().map(|s| s.id).collect();
    assert_eq!(
        &ids[..3],
        [
            GuidedStepId::Design,
            GuidedStepId::Reads,
            GuidedStepId::CountReads
        ]
    );
    assert_eq!(open_step(&plan, None), Some(GuidedStepId::Design));
    assert_eq!(skipped(&plan, GuidedStepId::Design), None);
    assert!(!passed_over(&plan, GuidedStepId::Design));
    // Once the sheet is made, Your reads is next.
    let mut made = plan.clone();
    made.steps[0].status = GuidedStatus::Done;
    assert_eq!(open_step(&made, None), Some(GuidedStepId::Reads));
}

#[test]
fn a_count_table_analysis_skips_the_step_but_a_press_opens_it() {
    let counts = analysis(DesignStart::FromData, true);
    assert!(!counts.waits_for_reads());
    assert_eq!(counts.steps[0].id, GuidedStepId::Design);
    assert_eq!(counts.steps[1].id, GuidedStepId::Samples);
    assert_eq!(
        skipped(&counts, GuidedStepId::Design),
        Some("Skipped: started from a count table")
    );
    // The Guide opens where it did before the step.
    assert_eq!(open_step(&counts, None), Some(GuidedStepId::Samples));
    assert_eq!(
        open_step(&counts, Some(GuidedStepId::Design)),
        Some(GuidedStepId::Design)
    );
    // Filled in, it is no longer skipped, and still passed over.
    let mut filled = counts.clone();
    filled.design.as_mut().unwrap().answers = Some(DesignAnswers::first());
    assert_eq!(skipped(&filled, GuidedStepId::Design), None);
    assert_eq!(open_step(&filled, None), Some(GuidedStepId::Samples));
    assert!(step(&filled, GuidedStepId::Design).is_some());
}

#[test]
fn an_analysis_made_before_the_step_keeps_its_steps() {
    let mut old = analysis(DesignStart::FromData, true);
    old.design = None;
    old.steps.retain(|s| s.id != GuidedStepId::Design);
    old.add_missing_steps();
    assert_eq!(old.steps[0].id, GuidedStepId::Samples);
    assert!(old.steps.iter().all(|s| s.id != GuidedStepId::Design));
    let first = GuidedStep::new(GuidedStepId::Samples);
    assert_eq!(old.steps[0], first);
}

#[test]
fn only_a_small_rna_plan_draws_its_later_steps_faint() {
    let mut plan = analysis(DesignStart::Planned, false);
    assert!(!small_rna_plan(&plan));
    if let Some(answers) = plan.design.as_mut().unwrap().answers.as_mut() {
        answers.rna = Some(DesignRna::Small);
    }
    assert!(small_rna_plan(&plan));
    let mut counted = analysis(DesignStart::FromData, true);
    counted.design.as_mut().unwrap().answers = plan.design.as_ref().unwrap().answers.clone();
    assert!(!small_rna_plan(&counted));
}

#[test]
fn batches_start_unset_and_step_within_what_can_be_spread() {
    let mut a = DesignAnswers::first();
    a.collected = Some(DesignCollected::InBatches);
    assert_eq!(next_batches(&a, -1), None);
    assert_eq!(next_batches(&a, 1), Some(2));
    a.batches = Some(2);
    assert_eq!(next_batches(&a, -1), None, "− below 2 leaves it unset");
    assert_eq!(next_batches(&a, 1), Some(3));
    a.batches = Some(6);
    assert_eq!(
        next_batches(&a, 1),
        Some(6),
        "six samples, six batches at most"
    );
    // Paired: three people, so three batches at most.
    a.paired = true;
    assert_eq!(next_batches(&a, 1), Some(3));
    assert_eq!(next_batches(&a, -1), Some(2));
}

#[test]
fn the_batches_line_says_what_each_batch_holds() {
    let mut a = DesignAnswers::first();
    a.collected = Some(DesignCollected::InBatches);
    assert_eq!(batches_line(&a), None);
    a.batches = Some(2);
    assert_eq!(
        batches_line(&a).as_deref(),
        Some(
            "Batch 1: Control 2, Treated 1 · Batch 2: Control 1, Treated 2. Each sample’s batch goes in the sheet."
        )
    );
    // A batch can only hold the groups there are enough samples for.
    a.groups = vec![
        DesignGroup::new("Healthy", 4),
        DesignGroup::new("Sepsis", 1),
    ];
    a.batches = Some(3);
    assert_eq!(
        batches_line(&a).as_deref(),
        Some(
            "Batch 1: Healthy 2 · Batch 2: Healthy 1, Sepsis 1 · Batch 3: Healthy 1. Each sample’s batch goes in the sheet."
        )
    );
    a.collected = Some(DesignCollected::AtOnce);
    assert_eq!(batches_line(&a), None);
}

#[test]
fn an_atac_seq_plan_opens_on_experiment_design_before_its_ten_steps() {
    let mut plan = analysis(DesignStart::Planned, false);
    plan.kind = GuidedKind::BulkAtacseq;
    plan.design = Some(Box::new(GuidedDesign::planned(GuidedKind::BulkAtacseq)));
    plan.steps.clear();
    plan.add_missing_steps();
    let ids: Vec<GuidedStepId> = plan.steps.iter().map(|s| s.id).collect();
    assert_eq!(ids.len(), 11);
    assert_eq!(
        &ids[..4],
        [
            GuidedStepId::Design,
            GuidedStepId::Reads,
            GuidedStepId::FindPeaks,
            GuidedStepId::ReadQuality
        ]
    );
    assert!(plan.waits_for_reads());
    assert_eq!(open_step(&plan, None), Some(GuidedStepId::Design));
    let answers = plan.design.as_ref().unwrap().answers.as_ref().unwrap();
    assert!(answers.atac() && !answers.complete());
    // An ATAC-seq analysis made from data skips it, and opens past it.
    let mut reads = plan.clone();
    reads.design = Some(Box::new(GuidedDesign::new(DesignStart::FromData)));
    assert!(skipped(&reads, GuidedStepId::Design).is_some());
    assert!(passed_over(&reads, GuidedStepId::Design));
}
