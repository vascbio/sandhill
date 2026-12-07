//! Experiment design in the Guide: where it opens, its skipped line, and
//! the faint steps of a small RNA plan. Human studies only.

use sandhill_proto::{
    DesignAnswers, DesignRna, DesignStart, GuidedAnalysis, GuidedDesign, GuidedInput,
    GuidedInputRole, GuidedKind, GuidedLanguage, GuidedStatus, GuidedStep, GuidedStepId,
};

use super::super::{open_step, step};
use super::{passed_over, skipped, small_rna_plan};

fn analysis(start: DesignStart, counts: bool) -> GuidedAnalysis {
    let mut analysis = GuidedAnalysis {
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
