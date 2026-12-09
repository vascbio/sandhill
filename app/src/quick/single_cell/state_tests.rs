//! The single-cell Guide's step states
//! (`docs/design/property-tests-plan.md`, section 3.4). With a few steps
//! and four states each, every mix is tried.

use proptest::prelude::*;
use sandhill_proto::{
    GuidedAnalysis, GuidedCheck, GuidedKind, GuidedLanguage, GuidedOutcome, GuidedStatus,
    GuidedStep, GuidedStepId, QuickRequest, ScCutoffs,
};

use super::pathways::outdate_choices;
use super::{change_cutoffs, outdate_run, run_status};
use crate::quick::guided::finished;

fn status() -> impl Strategy<Value = GuidedStatus> {
    prop::sample::select(vec![
        GuidedStatus::NotRun,
        GuidedStatus::Done,
        GuidedStatus::Warning,
        GuidedStatus::OutOfDate,
    ])
}

fn analysis() -> impl Strategy<Value = GuidedAnalysis> {
    (
        prop::sample::select(vec![GuidedLanguage::R, GuidedLanguage::Python]),
        prop::collection::vec(status(), 9),
    )
        .prop_map(|(language, statuses)| GuidedAnalysis {
            figure_colours: None,
            reads: None,
            language,
            version: 1,
            kind: GuidedKind::SingleCell,
            name: "PBMC TP53".into(),
            inputs: Vec::new(),
            imaging: None,
            qpcr: None,
            blots: None,
            geo_symbol_package: None,
            steps: GuidedKind::SingleCell
                .steps_in(language)
                .iter()
                .zip(statuses)
                .map(|(id, status)| GuidedStep {
                    status,
                    ..GuidedStep::new(*id)
                })
                .collect(),
            report_file: None,
            report_sha256: None,
            design: None,
        })
}

/// Cutoffs near the defaults, so a new one often equals the last.
fn cutoffs() -> impl Strategy<Value = ScCutoffs> {
    (
        prop::sample::select(vec![2.5, 3.0]),
        prop::sample::select(vec![5.0, 4.0]),
        prop::sample::select(vec![20.0, 10.0]),
        any::<bool>(),
        prop::option::of(prop::sample::select(vec![200.0, 500.0])),
        any::<bool>(),
    )
        .prop_map(
            |(lower_mads, upper_mads, max_mito, doublets, min_genes, remove_hb)| ScCutoffs {
                lower_mads,
                upper_mads,
                max_mito,
                doublets,
                min_genes,
                remove_hb,
                ..ScCutoffs::default()
            },
        )
}

fn statuses(analysis: &GuidedAnalysis) -> Vec<GuidedStatus> {
    analysis.steps.iter().map(|s| s.status).collect()
}

/// What `outdate_run` should leave: the changed step and the finished
/// steps after it out of date, if it had finished; else nothing changes.
fn outdated_from(analysis: &GuidedAnalysis, id: GuidedStepId) -> Vec<GuidedStatus> {
    let at = analysis.steps.iter().position(|s| s.id == id).unwrap();
    let ran = finished(analysis.steps[at].status);
    analysis
        .steps
        .iter()
        .enumerate()
        .map(|(n, s)| {
            if ran && n >= at && finished(s.status) {
                GuidedStatus::OutOfDate
            } else {
                s.status
            }
        })
        .collect()
}

proptest! {
    /// A change puts later steps out of date only if the changed step had
    /// finished (`outdate_run`), and then it too.
    #[test]
    fn a_change_outdates_later_steps_only_if_the_step_had_finished(
        analysis in analysis(),
        at in any::<prop::sample::Index>(),
    ) {
        let id = analysis.steps[at.index(analysis.steps.len())].id;
        let mut changed = analysis.clone();
        outdate_run(&mut changed, id);
        prop_assert_eq!(statuses(&changed), outdated_from(&analysis, id));
    }

    /// Cutoffs put steps out of date only when they differ from the last
    /// run's (`change_cutoffs`): the last Quality request's, or the
    /// defaults when Quality never ran.
    #[test]
    fn cutoffs_outdate_steps_only_when_they_differ_from_the_last_run(
        analysis in analysis(),
        last in prop::option::of(cutoffs()),
        new in cutoffs(),
    ) {
        let mut before = analysis;
        if let Some(last) = last {
            let quality = before
                .steps
                .iter_mut()
                .find(|s| s.id == GuidedStepId::Quality)
                .unwrap();
            quality.requests = vec![QuickRequest::ScQuality {
                samples: Vec::new(),
                cutoffs: last,
                output: "results/sc_filtered.rds".into(),
            }];
        }
        let mut after = before.clone();
        change_cutoffs(&mut after, new);
        let expected = if last.unwrap_or_default() == new {
            statuses(&before)
        } else {
            outdated_from(&before, GuidedStepId::Quality)
        };
        prop_assert_eq!(statuses(&after), expected);
    }

    /// A failed check never leaves a step done (`run_status`): any failure
    /// gives Not run, else any warning gives Warning, else Done.
    #[test]
    fn a_failed_check_never_leaves_a_step_done(
        outcomes in prop::collection::vec(
            prop::sample::select(vec![GuidedOutcome::Pass, GuidedOutcome::Warning, GuidedOutcome::Fail]),
            0..6,
        ),
    ) {
        let checks: Vec<GuidedCheck> = outcomes
            .iter()
            .map(|outcome| GuidedCheck { outcome: *outcome, text: "TP53 cells".into() })
            .collect();
        let status = run_status(&checks);
        let expected = if outcomes.contains(&GuidedOutcome::Fail) {
            GuidedStatus::NotRun
        } else if outcomes.contains(&GuidedOutcome::Warning) {
            GuidedStatus::Warning
        } else {
            GuidedStatus::Done
        };
        prop_assert_eq!(status, expected);
        prop_assert!(!(finished(status) && outcomes.contains(&GuidedOutcome::Fail)));
    }

    /// A pathway choice puts only Pathways out of date
    /// (`outdate_choices`); Report stays done until Pathways runs again.
    #[test]
    fn a_pathway_choice_outdates_only_pathways(analysis in analysis()) {
        let mut after = analysis.clone();
        outdate_choices(&mut after);
        for (old, new) in analysis.steps.iter().zip(&after.steps) {
            let expected = if old.id == GuidedStepId::Pathways && finished(old.status) {
                GuidedStatus::OutOfDate
            } else {
                old.status
            };
            prop_assert_eq!(new.status, expected, "{:?}", old.id);
        }
    }
}
