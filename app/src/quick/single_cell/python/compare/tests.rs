//! Compare conditions' words and states, against `python_compare.py`,
//! `python_sccoda.py` and the drawing.

use sandhill_proto::{GuidedStatus, GuidedStep, GuidedStepId};
use serde_json::json;

use super::*;
use crate::quick::single_cell::python::{Makes, Outputs, outputs, step_summary};

fn compared(facts: serde_json::Value) -> GuidedStep {
    GuidedStep {
        status: GuidedStatus::Warning,
        facts,
        ..GuidedStep::new(GuidedStepId::Compare)
    }
}

/// As python_compare.py returns a compared run without scCODA.
fn kang() -> serde_json::Value {
    json!({
        "status": "compared", "reason": null, "method": "pydeseq2", "design": "~ condition",
        "min_cells": 10, "min_samples": 2, "cutoffs": {"padj": 0.05, "lfc": 1.0},
        "cell_types": [
            {"cell_type": "CD14 Mono", "folder": "CD14_Mono", "compared": true, "reason": null,
             "cells": 5415, "samples": {"ctrl": 8, "stim": 8}, "left_out": [],
             "comparisons": [{"higher": "stim", "lower": "ctrl", "table": "pb_CD14_Mono_stim_vs_ctrl",
                              "file": "results/pseudobulk/CD14_Mono/changed_stim_vs_ctrl.csv",
                              "tested": 9970, "up": 1188, "down": 1012}]},
            {"cell_type": "pDC", "folder": "pDC", "compared": false,
             "reason": "only 1 stim sample has 10 or more of them", "cells": 40,
             "samples": {"ctrl": 2, "stim": 1}, "left_out": ["stim3"], "comparisons": []},
        ],
        "shares": [], "shares_tested": false,
        "shares_note": "The figure shows each sample’s share of each cell type, without a test.",
        "sccoda": {"status": "not_installed", "rows": [], "skipped": [], "file": null, "seed": null},
        "outputs": ["results/pseudobulk/summary.csv"],
    })
}

#[test]
fn pydeseq2_is_a_line_of_text_and_the_rules_are_said() {
    assert_eq!(
        method_line(10),
        "PyDESeq2 (DESeq2 in Python, through OmicVerse), ~ condition; at least 10 cells of a cell type in each sample used."
    );
    assert_eq!(ONLY_METHOD, "Method: PyDESeq2, the only one in Python.");
    assert_eq!(
        crate::quick::guided::cutoffs_text(sandhill_proto::QuickCutoffs::default(), false),
        "Changed: adjusted p below 0.05 and more than 2-fold (|log2 fold change| above 1)."
    );
    let names = |(plots, tables): (Outputs, Outputs)| {
        plots
            .iter()
            .chain(tables)
            .map(|(name, _)| *name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(outputs(GuidedStepId::Compare, Makes::default())),
        [
            "Genes higher and lower by cell type",
            "Each sample's share of each cell type",
            "Volcano",
            "Changed genes"
        ]
    );
    // A condition of one sample: only the shares and the summary.
    assert_eq!(
        names(outputs(
            GuidedStepId::Compare,
            Makes {
                shares_only: true,
                ..Makes::default()
            }
        )),
        [
            "Each sample's share of each cell type",
            "Comparison summary"
        ]
    );
}

#[test]
fn the_results_say_each_cell_type_and_the_shares_without_a_test() {
    let step = compared(kang());
    let types = cell_types(&step);
    assert_eq!(types.len(), 2);
    assert!(types[0].compared);
    assert_eq!(types[0].comparisons[0].up, 1188);
    assert_eq!(types[0].comparisons[0].pair.higher, "stim");
    // The 10-cell rule's reason, as a sentence of its own.
    assert_eq!(
        sentence_case(types[1].reason.as_deref().unwrap()),
        "Only 1 stim sample has 10 or more of them."
    );
    // No scCODA: no rows; what to look at says the test is PyDESeq2's.
    assert!(share_rows(&step).is_empty());
    assert_eq!(
        look_at(&step),
        Some(
            "compare genes higher and lower in each cell type. The test is PyDESeq2's; R's DESeq2 on the same counts gives close but not identical numbers."
        )
    );
    // The rail: R's count of comparisons and changed genes; a warning (the
    // shares' note) reads as Python's.
    let mut done = step.clone();
    done.status = GuidedStatus::Done;
    assert_eq!(
        step_summary(
            &done,
            None,
            "what changed in each cell type between conditions"
        ),
        "2,200 changed genes"
    );
}

#[test]
fn sccoda_reports_credible_changes_never_p_values() {
    let mut facts = kang();
    facts["shares_tested"] = json!(true);
    facts["shares_note"] = json!(
        "scCODA estimates which cell types’ shares changed between conditions, with the samples as replicates, against a reference cell type it chooses. It reports credible changes."
    );
    facts["sccoda"] = json!({"status": "tested", "seed": 42, "file": "results/pseudobulk/shares.csv",
    "skipped": [],
    "rows": [
        {"cell_type": "CD14 Mono", "higher": "stim", "lower": "ctrl", "reference": "DC", "outcome": "credible_change", "log2_fold_change": 0.8412},
        {"cell_type": "B naive", "higher": "stim", "lower": "ctrl", "reference": "DC", "outcome": "no_credible_change", "log2_fold_change": null},
        {"cell_type": "DC", "higher": "stim", "lower": "ctrl", "reference": "DC", "outcome": "reference", "log2_fold_change": null},
        {"cell_type": "NK", "higher": "stim", "lower": "ctrl", "reference": "DC", "outcome": "credible_change", "log2_fold_change": -1.2}
    ]});
    let step = compared(facts);
    let rows = share_rows(&step);
    let words: Vec<String> = rows.iter().map(share_outcome).collect();
    assert_eq!(
        words,
        [
            "Credible change · log2 fold change +0.84",
            "No credible change",
            "Reference cell type",
            "Credible change · log2 fold change -1.20",
        ]
    );
    assert!(
        words
            .iter()
            .all(|w| !w.contains("p-value") && !w.contains("adjusted"))
    );

    // Not compared, but scCODA tested the shares: no "without a test".
    let mut shares = step.clone();
    shares.facts["status"] = json!("no_eligible_cell_types");
    assert_eq!(look_at(&shares), None);
    // Tested facts that say they weren't keep no rows.
    shares.facts["shares_tested"] = json!(false);
    assert!(share_rows(&shares).is_empty());
}

#[test]
fn when_it_cannot_test_it_says_why() {
    // A condition with one sample: the shares only, said plainly.
    let mut facts = kang();
    facts["status"] = json!("shares_only");
    facts["reason"] = json!(
        "Comparing conditions needs at least 2 samples in each condition. There is only 1 stim sample. With one sample, a difference between conditions can't be told apart from a difference between samples. The figure shows each sample's share of each cell type."
    );
    let step = compared(facts);
    assert_eq!(
        look_at(&step),
        Some(
            "the shares figure shows how much of each sample belongs to each cell type, without a test."
        )
    );
    // All samples in one condition: skipped, with the runner's reason.
    assert_eq!(
        crate::quick::single_cell::compare::ONE_CONDITION,
        "Your samples are all in one condition, so there is nothing to compare. Give each sample its condition in Your samples to compare them."
    );
}
