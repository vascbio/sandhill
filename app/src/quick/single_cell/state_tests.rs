//! The single-cell Guide's step states
//! (`docs/design/property-tests-plan.md`, section 3.4). With a few steps
//! and four states each, every mix is tried.

use nsh_core::prelude::signal;
use proptest::prelude::*;
use sandhill_proto::{
    GuidedAnalysis, GuidedCheck, GuidedKind, GuidedLanguage, GuidedOutcome, GuidedStatus,
    GuidedStep, GuidedStepId, QuickRequest, ScClusterName, ScCutoffs,
};
use serde_json::json;

use super::compare::CompareForm;
use super::pathways::{PathwaysForm, outdate_pathways};
use super::python::{PyForm, pathways::PyPathwaysForm};
use super::{
    NameField, ScForm, ScGuide, change_cutoffs, clusters, last_cluster_settings, last_cutoffs,
    outdate_run, run_status, unused_choices,
};
use crate::quick::guided::{finished, step};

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
    /// (`outdate_pathways`); Report stays done until Pathways runs again.
    #[test]
    fn a_pathway_choice_outdates_only_pathways(analysis in analysis()) {
        let mut after = analysis.clone();
        outdate_pathways(&mut after);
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

/// The page's forms, filled from the record as it opens.
fn forms(analysis: &GuidedAnalysis) -> ScGuide {
    let settings = last_cluster_settings(analysis);
    let names = clusters(analysis).into_iter().map(|cluster| {
        let field = NameField {
            input: signal(format!("Cell {}", cluster.cluster)),
            evidence: None,
        };
        (cluster.cluster, field)
    });
    ScGuide {
        form: Some(ScForm {
            cutoffs: last_cutoffs(analysis),
            cutoff_fields: None,
            dims: signal(settings.dims.to_string()),
            resolution: signal(settings.resolution.to_string()),
            integrate: settings.integrate,
        }),
        py: Some(PyForm::new(analysis)),
        compare: Some(CompareForm::new(analysis)),
        pathways: Some(PathwaysForm::new(analysis)),
        py_pathways: Some(PyPathwaysForm::new(analysis)),
        names: names.collect(),
        ..ScGuide::default()
    }
}

/// An analysis whose steps ran with these requests.
fn ran_with(
    language: GuidedLanguage,
    requests: Vec<(GuidedStepId, QuickRequest)>,
) -> GuidedAnalysis {
    let mut analysis: GuidedAnalysis = serde_json::from_value(json!({
        "version": 1, "kind": "single-cell", "language": language, "name": "PBMC TP53",
        "inputs": [], "steps": [],
    }))
    .unwrap();
    for id in GuidedKind::SingleCell.steps_in(language) {
        let mut step = GuidedStep::new(*id);
        step.status = GuidedStatus::Done;
        step.facts = match id {
            GuidedStepId::Clusters => json!({"clusters": [{"cluster": "1", "cells": 90}]}),
            GuidedStepId::Markers => json!({"top": [{"cluster": "1", "genes": ["CD3E"]}]}),
            _ => serde_json::Value::Null,
        };
        let request = requests.iter().find(|(of, _)| of == id);
        step.requests
            .extend(request.map(|(_, request)| request.clone()));
        analysis.steps.push(step);
    }
    analysis
}

/// After Stop the page names the choices that its results weren't made
/// with, in its own words, in R and in Python (Juanjose, 2026-12-24, Q1812).
#[test]
fn a_page_names_the_choices_its_results_were_not_made_with() {
    use GuidedStepId::{Clusters, Compare, Names, Normalise, Pathways, Quality};
    type Change = fn(&mut ScGuide);
    let names = || {
        vec![ScClusterName {
            cluster: "1".into(),
            name: "Cell 1".into(),
            markers: vec!["CD3E".into()],
        }]
    };
    let compared = |python: bool| {
        let mut request = json!({
            "action": if python { "sc_compare_python" } else { "sc_compare" },
            "input": "in", "output": "out", "directory": "results/pseudobulk",
            "samples": [], "conditions": [],
        });
        request["settings"] = if python {
            serde_json::to_value(sandhill_proto::ScPythonCompareSettings::default()).unwrap()
        } else {
            serde_json::to_value(sandhill_proto::ScCompareSettings::default()).unwrap()
        };
        serde_json::from_value::<QuickRequest>(request).unwrap()
    };
    let r = ran_with(
        GuidedLanguage::R,
        vec![
            (
                Quality,
                QuickRequest::ScQuality {
                    samples: Vec::new(),
                    cutoffs: ScCutoffs::default(),
                    output: "out".into(),
                },
            ),
            (
                Clusters,
                QuickRequest::ScCluster {
                    input: "in".into(),
                    settings: Default::default(),
                    output: "out".into(),
                },
            ),
            (
                Names,
                QuickRequest::ScNames {
                    input: "in".into(),
                    names: names(),
                    output: "out".into(),
                },
            ),
            (Compare, compared(false)),
            (
                Pathways,
                QuickRequest::ScPathways {
                    input: "in".into(),
                    organism: "human".into(),
                    cutoffs: Default::default(),
                    settings: Default::default(),
                    directory: "out".into(),
                },
            ),
        ],
    );
    let python = ran_with(
        GuidedLanguage::Python,
        vec![
            (
                Quality,
                QuickRequest::ScQualityPython {
                    samples: Vec::new(),
                    cutoffs: Default::default(),
                    output: "out".into(),
                },
            ),
            (
                Normalise,
                QuickRequest::ScNormalisePython {
                    input: "in".into(),
                    settings: Default::default(),
                    output: "out".into(),
                },
            ),
            (
                Clusters,
                QuickRequest::ScClusterPython {
                    input: "in".into(),
                    settings: Default::default(),
                    output: "out".into(),
                },
            ),
            (
                Names,
                QuickRequest::ScNamesPython {
                    input: "in".into(),
                    names: names(),
                    output: "out".into(),
                },
            ),
            (Compare, compared(true)),
        ],
    );
    let cases: [(&GuidedAnalysis, GuidedStepId, Change, &[&str]); 11] = [
        (
            &r,
            Quality,
            |sc| sc.form.as_mut().unwrap().cutoffs.doublets = false,
            &["Remove doublets"],
        ),
        (
            &r,
            Clusters,
            |sc| {
                let form = sc.form.as_mut().unwrap();
                form.dims.set("12".into());
                form.resolution.set("0.31".into());
            },
            &["PCA dimensions", "Resolution"],
        ),
        (
            &r,
            Clusters,
            |sc| sc.form.as_mut().unwrap().dims.set("many".into()),
            &[],
        ),
        (
            &r,
            Names,
            |sc| sc.names["1"].input.set("T cell".into()),
            &["Cluster names"],
        ),
        (
            &r,
            Compare,
            |sc| sc.compare.as_mut().unwrap().settings.min_cells = 77,
            &["Fewest cells of a cell type in a sample"],
        ),
        (
            &r,
            Pathways,
            |sc| sc.pathways.as_mut().unwrap().db = "KEGG".into(),
            &["Gene sets"],
        ),
        (
            &python,
            Quality,
            |sc| sc.py.as_mut().unwrap().cutoffs.max_mito = 12.0,
            &["Most % mitochondrial"],
        ),
        (
            &python,
            Normalise,
            |sc| sc.py.as_mut().unwrap().integrate ^= true,
            &["Correct for Sample Differences"],
        ),
        (
            &python,
            Clusters,
            |sc| sc.py.as_mut().unwrap().automatic = false,
            &["Resolution"],
        ),
        (
            &python,
            Names,
            |sc| sc.names["1"].input.set(" ".into()),
            &["Cluster names"],
        ),
        (
            &python,
            Compare,
            |sc| sc.compare.as_mut().unwrap().settings.cutoffs.lfc = 0.5,
            &["|log2 fold change| above"],
        ),
    ];
    let runtime = nsh_core::element::Runtime::default();
    let _entered = runtime.enter();
    nsh_core::prelude::Owner::detached().run(|| {
        for (analysis, id, change, wanted) in cases {
            let of = step(analysis, id).unwrap();
            let mut sc = forms(analysis);
            assert!(unused_choices(&sc, analysis, of).is_empty(), "{id:?}");
            change(&mut sc);
            assert_eq!(unused_choices(&sc, analysis, of), wanted, "{id:?}");
        }
    });
}
