//! The Python Guide's words and choices, against the background program's
//! fields (`crates/daemon/assets/quick/python_*.py`) and the drawings.

use std::collections::BTreeMap;

use sandhill_proto::{
    GuidedAnalysis, GuidedCheck, GuidedKind, GuidedLanguage, GuidedOmicverseCompatibility,
    GuidedOutcome, GuidedPythonKernel, GuidedPythonPin, GuidedPythonPinState,
    GuidedPythonReadiness, GuidedStatus, GuidedStep, GuidedStepId, KernelspecInfo,
    OmicversePrivacy, QuickRequest, ScPythonClustering, ScPythonCutoffs, ScPythonNormalisation,
    ScPythonQualityMode,
};
use serde_json::json;

use super::*;

fn kernel(
    id: &str,
    version: Option<&str>,
    compatibility: GuidedOmicverseCompatibility,
    environment: Option<&str>,
    missing: &[&str],
) -> GuidedPythonKernel {
    GuidedPythonKernel {
        kernel: id.into(),
        display_name: format!("Python 3.12 ({})", environment.unwrap_or("system")),
        environment: environment.map(str::to_owned),
        python_version: Some("3.12.16".into()),
        pinned: false,
        omicverse_version: version.map(str::to_owned),
        compatibility,
        package_versions: BTreeMap::new(),
        missing_packages: missing.iter().map(|p| (*p).to_owned()).collect(),
        omicverse_privacy: OmicversePrivacy::Reviewed,
    }
}

fn answer(pin: Option<&str>, selected: Option<GuidedPythonKernel>) -> GuidedPythonReadiness {
    GuidedPythonReadiness {
        pinned: GuidedPythonPin {
            name: "sandhill-omicverse".into(),
            folder: None,
            kernel: pin.map(str::to_owned),
            state: if pin.is_some() {
                GuidedPythonPinState::Ready
            } else {
                GuidedPythonPinState::NotMade
            },
            packages: Vec::new(),
            measurements: None,
            can_repair: false,
            sccoda: Default::default(),
            problems: Vec::new(),
        },
        selected,
    }
}

fn spec(name: &str, language: &str, env: Option<&str>) -> KernelspecInfo {
    KernelspecInfo {
        name: name.into(),
        display_name: name.into(),
        language: language.into(),
        env: env.map(str::to_owned),
        version: None,
        engine: None,
    }
}

/// What a step makes with Choose Automatically.
fn automatic() -> Makes {
    Makes {
        automatic: true,
        ..Makes::default()
    }
}

fn used(kernel: GuidedPythonKernel, pin: Option<&str>) -> PythonUse {
    PythonUse {
        kernel: Some(kernel.kernel.clone()),
        ready: Some(answer(pin, Some(kernel))),
        unusable: None,
    }
}

#[test]
fn omicverse_kernels_are_asked_about_first_and_r_never() {
    let kernels = [
        spec("python3", "python", None),
        spec("ir", "R", None),
        spec("conda-env-ov24-py", "python", Some("OmicVerse-2.4")),
        spec("conda-env-work-py", "Python", Some("work")),
        spec("omicverse-dev", "python", None),
    ];
    assert_eq!(
        probe_order(&kernels),
        [
            "conda-env-ov24-py",
            "omicverse-dev",
            "python3",
            "conda-env-work-py"
        ]
    );
}

#[test]
fn the_pin_runs_the_analysis_when_it_has_a_kernel() {
    use GuidedOmicverseCompatibility::*;
    let pinned = answer(
        Some("conda-env-sandhill-omicverse-py"),
        Some(kernel(
            "conda-env-sandhill-omicverse-py",
            Some("2.4.3"),
            Tested,
            Some("sandhill-omicverse"),
            &[],
        )),
    );
    let (chosen, ready) = choose(Some(&pinned), &[], 3).unwrap();
    assert_eq!(chosen, "conda-env-sandhill-omicverse-py");
    assert_eq!(ready, pinned);
    // Sandhill's own tested version is the best a probe can find.
    assert!(settles(&pinned));
}

/// A person's own Python as the probe answers for it.
fn own(
    id: &str,
    version: Option<&str>,
    compatibility: GuidedOmicverseCompatibility,
) -> (String, GuidedPythonReadiness) {
    let missing: &[&str] = if compatibility == GuidedOmicverseCompatibility::Missing {
        &["omicverse"]
    } else {
        &[]
    };
    (
        id.to_string(),
        answer(
            None,
            Some(kernel(id, version, compatibility, Some(id), missing)),
        ),
    )
}

#[test]
fn without_the_pin_the_best_own_python_runs_whatever_order_it_was_found_in() {
    use GuidedOmicverseCompatibility::*;
    let none = answer(None, None);
    let missing = own("python3", None, Missing);
    let old = own("omicverse", Some("2.3.2"), TooOld);
    let wrapper = own("wrapped", None, Unchecked);
    let newer = own("ov241", Some("2.4.1"), Untested);
    let tested = own("ov243", Some("2.4.3"), Tested);
    let chosen = |probed: &[(String, GuidedPythonReadiness)]| {
        choose(Some(&none), probed, probed.len()).map(|(kernel, _)| kernel)
    };
    // Tested, then another 2.4, then a wrapper; an older one never wins
    // while another has OmicVerse, even when it was asked about first.
    let all = [
        missing.clone(),
        old.clone(),
        wrapper.clone(),
        newer.clone(),
        tested.clone(),
    ];
    assert_eq!(chosen(&all), Ok("ov243".into()));
    assert_eq!(chosen(&all[..4]), Ok("ov241".into()));
    assert_eq!(chosen(&all[..3]), Ok("wrapped".into()));
    // Among equals, the first asked about (those named for omicverse are
    // asked about first).
    let other = own("ov241-copy", Some("2.4.1"), Untested);
    assert_eq!(chosen(&[old.clone(), newer, other]), Ok("ov241".into()));
    // Only the tested version stops the asking early.
    assert!(settles(&tested.1));
    for probe in [&missing, &old, &wrapper] {
        assert!(!settles(&probe.1));
    }

    // Nothing with OmicVerse: what is missing.
    assert_eq!(chosen(&[missing]), Err(Block::Unusable(NO_OMICVERSE)));
    assert_eq!(chosen(&[]), Err(Block::Unusable(NO_PYTHON)));
}

#[test]
fn an_omicverse_older_than_2_4_is_refused_and_not_started() {
    use GuidedOmicverseCompatibility::*;
    let none = answer(None, None);
    let probed = [
        own("python3", None, Missing),
        own("omicverse", Some("2.3.2"), TooOld),
    ];
    // Nothing else has OmicVerse: no kernel is chosen, so none starts, and
    // the refusal has its version.
    let refusal = choose(Some(&none), &probed, 2).unwrap_err();
    assert_eq!(refusal, Block::TooOld(Some("2.3.2".into())));
    assert_eq!(
        refusal.text(),
        "OmicVerse 2.3.2 is older than the guided analysis needs (2.4 or newer)."
    );
    // The Guide keeps it as why no Python can run the steps: every step
    // with a Python runner says it (with Open R and Python), and nothing
    // was chosen to start.
    let python = PythonUse {
        unusable: Some(refusal.clone()),
        ..PythonUse::default()
    };
    assert_eq!(python.kernel, None);
    assert!(!python.is_pin());
    for id in [
        GuidedStepId::Samples,
        GuidedStepId::Quality,
        GuidedStepId::Normalise,
        GuidedStepId::Clusters,
        GuidedStepId::Markers,
    ] {
        assert_eq!(block(&python, id, true), Some(refusal.clone()), "{id:?}");
    }
}

#[test]
fn each_state_says_why_a_step_cannot_run() {
    use GuidedOmicverseCompatibility::*;
    let unusable = PythonUse {
        unusable: Some(Block::Unusable(NO_OMICVERSE)),
        ..PythonUse::default()
    };
    assert_eq!(
        block(&unusable, GuidedStepId::Samples, true).map(|b| b.text()),
        Some("Missing Python packages: omicverse.".into())
    );
    assert_eq!(
        block(&unusable, GuidedStepId::Markers, true).map(|b| b.text()),
        Some("Missing Python packages: omicverse.".into())
    );

    let old = used(
        kernel("k", Some("2.3.2"), TooOld, Some("omicverse"), &[]),
        None,
    );
    assert_eq!(
        block(&old, GuidedStepId::Quality, true).map(|b| b.text()),
        Some("OmicVerse 2.3.2 is older than the guided analysis needs (2.4 or newer).".into())
    );

    // The doublet finder only matters to the Quality check with doublets on.
    let own = used(
        kernel(
            "k",
            Some("2.4.1"),
            Untested,
            Some("omicverse"),
            &["pyscdblfinder", "pydeseq2"],
        ),
        None,
    );
    assert_eq!(block(&own, GuidedStepId::Samples, true), None);
    assert_eq!(block(&own, GuidedStepId::Quality, false), None);
    let missing = block(&own, GuidedStepId::Quality, true).unwrap();
    assert_eq!(missing.text(), "Missing Python packages: pyscdblfinder.");
    assert_eq!(
        own_environment_note(&own, 1).as_deref(),
        Some(
            "Your environment omicverse doesn't have it; Sandhill won't install into it without asking."
        )
    );
    assert_eq!(
        own_environment_note(&own, 2).as_deref(),
        Some(
            "Your environment omicverse doesn't have them; Sandhill won't install into it without asking."
        )
    );
    // The pin isn't the person's own environment.
    let pin = used(
        kernel(
            "pin",
            Some("2.4.3"),
            Tested,
            Some("sandhill-omicverse"),
            &["scanpy"],
        ),
        Some("pin"),
    );
    assert!(pin.is_pin());
    assert_eq!(own_environment_note(&pin, 1), None);
    assert_eq!(
        block(&pin, GuidedStepId::Normalise, true).map(|b| b.text()),
        Some("Missing Python packages: scanpy.".into())
    );

    // A stopped fallback gives its first clause in the footer, and the
    // whole reason stays for the page.
    let fallback = "The doublet finder fell back to Scrublet, so the step stopped: scDblFinder (Python) couldn’t start in sandhill-omicverse (pyscdblfinder could not be loaded: No module named 'xgboost').";
    assert_eq!(
        footer_reason(fallback, true),
        "The doublet finder fell back to Scrublet, so the step stopped."
    );
    assert_eq!(footer_reason(fallback, false), fallback);
    assert_eq!(
        footer_reason("Missing Python packages: pyscdblfinder.", false),
        "Missing Python packages: pyscdblfinder."
    );
    assert_eq!(
        too_old(Some("2.3.2")),
        "OmicVerse 2.3.2 is older than the guided analysis needs (2.4 or newer)."
    );
}

#[test]
fn the_busy_line_follows_what_the_step_prints() {
    assert_eq!(
        progress_line("Checking cell quality… finding doublets in stim1\n").as_deref(),
        Some("Checking cell quality… finding doublets in stim1")
    );
    assert_eq!(
        progress_line(
            "Choosing a resolution: 5 of 14 tried…\nChoosing a resolution: 6 of 14 tried…\n"
        )
        .as_deref(),
        Some("Choosing a resolution: 6 of 14 tried…")
    );
    assert_eq!(
        progress_line("Reading ctrl1…\n").as_deref(),
        Some("Reading ctrl1…")
    );
    // The reply (its JSON escapes "…") and stray output are never shown.
    assert_eq!(
        progress_line("\nSANDHILL_QUICK_abc:{\"sentence\":\"Kept 2,598 of 2,700\\u2026\"}\n"),
        None
    );
    assert_eq!(progress_line("{\"facts\": {\"cells\": 3}}"), None);
    assert_eq!(progress_line(""), None);
}

fn cutoffs(mode: ScPythonQualityMode, genes: f64, doublets: bool) -> ScPythonCutoffs {
    ScPythonCutoffs {
        mode,
        min_genes: genes,
        doublets,
        ..ScPythonCutoffs::default()
    }
}

#[test]
fn the_rules_line_says_what_omicverse_removes() {
    use ScPythonQualityMode::*;
    // A cell right on a cutoff is removed.
    assert_eq!(
        rules(&ScPythonCutoffs::default()),
        "OmicVerse keeps cells with more than 500 counts, more than 250 genes and below 20% mitochondrial; genes in at least 3 cells are kept; doublets found with OmicVerse's scDblFinder, after the other filters."
    );
    assert_eq!(
        rules(&cutoffs(Fixed, 250.0, false)),
        "OmicVerse keeps cells with more than 500 counts, more than 250 genes and below 20% mitochondrial; genes in at least 3 cells are kept."
    );
    // Fewer genes than the final 200: that rule is said too.
    assert_eq!(
        rules(&ScPythonCutoffs {
            min_counts: 1500.0,
            min_genes: 150.0,
            max_mito: 12.5,
            ..ScPythonCutoffs::default()
        }),
        "OmicVerse keeps cells with more than 1,500 counts, more than 150 genes and below 12.5% mitochondrial; cells then need at least 200 genes; genes in at least 3 cells are kept; doublets found with OmicVerse's scDblFinder, after the other filters."
    );
    assert_eq!(
        rules(&cutoffs(Mads, 250.0, true)),
        "OmicVerse keeps cells less than 5 median absolute deviations from their sample's median counts and genes, either way, and below 20% mitochondrial; where a lower bound comes out zero or less, more than 500 counts or more than 250 genes instead; cells then need at least 200 genes; genes in at least 3 cells are kept; doublets found with OmicVerse's scDblFinder, after the other filters."
    );
    assert_eq!(
        rules(&cutoffs(Mads, 250.0, false)),
        "OmicVerse keeps cells less than 5 median absolute deviations from their sample's median counts and genes, either way, and below 20% mitochondrial; where a lower bound comes out zero or less, more than 500 counts or more than 250 genes instead; cells then need at least 200 genes; genes in at least 3 cells are kept."
    );
    assert_eq!(
        modes_line(),
        "Fixed cutoffs are OmicVerse's own. Deviations in each sample: cells 5 or more deviations from their sample's median counts or genes, either way."
    );
}

fn quality_row(value: serde_json::Value) -> PySample {
    serde_json::from_value(value).unwrap()
}

#[test]
fn the_table_has_the_rows_drawn_for_each_mode() {
    // Fixed cutoffs, as python_quality.py returns them.
    let fixed = quality_row(json!({
        "sample": "ctrl1", "cells": 2904, "kept": 2701, "removed": 203,
        "low_genes": 48, "low_counts": 61, "high_genes": null, "high_counts": null,
        "high_mito": 37, "below_final_min_genes": 0, "doublets": 57,
        "min_counts": 500.0, "max_counts": null, "min_genes": 250.0, "max_genes": null,
        "max_mito": 20.0, "high_hb": 3, "high_hb_kept": 3, "max_hb": 5,
        "median_hb": 0.0123, "median_ribo": 31.2, "cells_scored": 2758,
    }));
    let table = quality_table(&fixed, "scDblFinder (Python)");
    assert_eq!(table.title, "ctrl1 · 2,701 of 2,904 cells kept");
    let rows = |rows: &[[String; 3]]| {
        rows.iter()
            .map(|r| r.iter().map(String::as_str).collect::<Vec<_>>().join(" | "))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        rows(&table.reasons),
        [
            "Few counts | 61 | 500",
            "Few genes | 48 | 250",
            "High % mito. | 37 | 20%",
            "Doublets | 57 | scDblFinder (Python)",
        ]
    );
    assert_eq!(
        rows(&table.shares),
        [
            "Read share | Median | Cells above 5%",
            "% hemoglobin | 0.01 | 3, kept",
            "% ribosomal | 31.2 | Not filtered",
        ]
    );

    // Deviations in each sample: too many counts and genes, the final 200
    // genes when it removed some, doublets off.
    let mads = quality_row(json!({
        "sample": "stim1", "cells": 3012, "kept": 2650, "removed": 362,
        "low_genes": 40, "low_counts": 52, "high_genes": 12, "high_counts": 30,
        "high_mito": 41, "below_final_min_genes": 4, "doublets": null,
        "min_counts": 812.4567, "max_counts": 24510.0, "min_genes": 250.0, "max_genes": 5321.25,
        "max_mito": 20.0, "high_hb": 12, "high_hb_kept": 9, "max_hb": 5,
        "median_hb": 0.004, "median_ribo": null, "cells_scored": null,
    }));
    let table = quality_table(&mads, "Not checked");
    assert_eq!(
        rows(&table.reasons),
        [
            "Few counts | 52 | 812.46",
            "Few genes | 40 | 250",
            "Too many counts | 30 | 24,510",
            "Too many genes | 12 | 5,321.25",
            "High % mito. | 41 | 20%",
            "Fewer than 200 genes after the first checks | 4 | ",
            "Doublets | Not checked | ",
        ]
    );
    assert_eq!(
        rows(&table.shares)[1..],
        [
            "% hemoglobin | <0.01 | 12: 9 kept, 3 removed",
            "% ribosomal | Not measured | Not filtered",
        ]
    );
}

fn analysis(steps: Vec<GuidedStep>) -> GuidedAnalysis {
    GuidedAnalysis {
        figure_colours: None,
        reads: None,
        version: 1,
        kind: GuidedKind::SingleCell,
        language: GuidedLanguage::Python,
        name: "kang-pbmc".into(),
        inputs: Vec::new(),
        imaging: None,
        qpcr: None,
        blots: None,
        geo_symbol_package: None,
        steps,
        report_file: None,
        report_sha256: None,
        design: None,
    }
}

fn ran(id: GuidedStepId, status: GuidedStatus, facts: serde_json::Value) -> GuidedStep {
    GuidedStep {
        status,
        facts,
        ..GuidedStep::new(id)
    }
}

#[test]
fn the_header_names_the_language_and_omicverse() {
    use GuidedOmicverseCompatibility::*;
    let mut a = analysis(vec![ran(
        GuidedStepId::Samples,
        GuidedStatus::Done,
        json!({"python": {"omicverse_version": "2.4.1"}}),
    )]);
    let none = PythonUse::default();
    assert_eq!(header_language(&none, &a), "Python, OmicVerse 2.4.1");
    let pin = used(
        kernel(
            "pin",
            Some("2.4.3"),
            Tested,
            Some("sandhill-omicverse"),
            &[],
        ),
        Some("pin"),
    );
    assert_eq!(header_language(&pin, &a), "Python, OmicVerse 2.4.3");
    a.steps[0].facts = serde_json::Value::Null;
    assert_eq!(header_language(&none, &a), "Python");
    assert!(is_python(&a));

    // The whole strip, as drawn: the language and OmicVerse, then R's facts.
    a.steps[0].facts = json!({"organism": "human"});
    a.inputs = ["ctrl1", "ctrl2", "stim1", "stim2"]
        .into_iter()
        .map(|sample| sandhill_proto::GuidedInput {
            bytes: None,
            role: sandhill_proto::GuidedInputRole::CellRanger,
            file: format!("data/{sample}/filtered_feature_bc_matrix"),
            sha256: String::new(),
            source: format!("/lab/{sample}"),
            downloaded: None,
            sample: Some(sample.into()),
        })
        .collect();
    let q = crate::quick::Quick {
        analysis: Some(a.clone()),
        python: pin,
        ..crate::quick::Quick::default()
    };
    assert_eq!(
        crate::quick::guided::view::header_facts(&q, &a),
        "Single-cell RNA-seq · Python, OmicVerse 2.4.3 · human · 4 samples"
    );
    a.language = GuidedLanguage::R;
    assert!(!is_python(&a));
    // R's stays as it was.
    assert_eq!(
        crate::quick::guided::view::header_facts(&q, &a),
        "Single-cell RNA-seq · human · 4 samples"
    );
}

#[test]
fn the_rail_says_what_each_python_step_found() {
    let samples = ran(GuidedStepId::Samples, GuidedStatus::Done, json!({}));
    assert_eq!(
        step_summary(
            &samples,
            Some("4 samples · 2 conditions (control 2, stimulated 2)".into()),
            "cells, genes and conditions"
        ),
        "4 samples · 2 conditions"
    );
    let quality = ran(
        GuidedStepId::Quality,
        GuidedStatus::Done,
        json!({"samples": [{"kept": 5000}, {"kept": 5982}], "kept": 10982}),
    );
    assert_eq!(
        step_summary(&quality, None, "which cells to keep"),
        "10,982 cells kept"
    );
    let normalise = ran(
        GuidedStepId::Normalise,
        GuidedStatus::Done,
        json!({"variable_genes": 2000, "dims": 50}),
    );
    assert_eq!(
        step_summary(&normalise, None, "which genes vary"),
        "2,000 variable genes · 50 dimensions"
    );
    let clusters = ran(
        GuidedStepId::Clusters,
        GuidedStatus::Done,
        json!({"clusters": [{"cluster": "1"}, {"cluster": "2"}, {"cluster": "3"}, {"cluster": "4"}, {"cluster": "5"}, {"cluster": "6"}, {"cluster": "7"}, {"cluster": "8"}, {"cluster": "9"}], "cluster_count": 9}),
    );
    assert_eq!(
        step_summary(&clusters, None, "which cells are alike"),
        "9 clusters"
    );
    let not_run = GuidedStep::new(GuidedStepId::Normalise);
    assert_eq!(
        step_summary(
            &not_run,
            None,
            "which genes vary, and the main differences between cells"
        ),
        "which genes vary, and the main differences between cells"
    );

    // A warning, as drawn: its first clause, the first word lowercased
    // unless it is a name.
    let mut warned = ran(GuidedStepId::Quality, GuidedStatus::Warning, json!({}));
    let check = |outcome, text: &str| GuidedCheck {
        outcome,
        text: text.into(),
    };
    warned.checks = vec![
        check(
            GuidedOutcome::Warning,
            "Tested with OmicVerse 2.4.3; this Python has 2.4.1. The methods say which version ran.",
        ),
        check(
            GuidedOutcome::Pass,
            "Every sample kept more than half of its cells.",
        ),
    ];
    assert_eq!(
        step_summary(&warned, None, "which cells to keep"),
        "1 warning: tested with OmicVerse 2.4.3; this Python has 2.4.1"
    );
    warned.checks[0].text = "Protection not confirmed for this kernel (Python 3.12 (omicverse)): its launcher may drop Sandhill's OmicVerse block. The methods will say so.".into();
    assert_eq!(
        step_summary(&warned, None, "which cells to keep"),
        "1 warning: protection not confirmed for this kernel (Python 3.12 (omicverse))"
    );
    warned.checks[0].text = "OmicVerse 2.4.3 came with a note.".into();
    assert_eq!(
        step_summary(&warned, None, "which cells to keep"),
        "1 warning: OmicVerse 2.4.3 came with a note"
    );
    warned.checks[1].outcome = GuidedOutcome::Warning;
    assert_eq!(
        step_summary(&warned, None, "which cells to keep"),
        "2 warnings"
    );
}

#[test]
fn what_each_step_makes_and_says_to_look_at() {
    let names = |(plots, tables): (Outputs, Outputs)| {
        plots
            .iter()
            .chain(tables)
            .map(|(name, _)| *name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(outputs(GuidedStepId::Quality, automatic())),
        ["Cell quality metrics", "Quality check outcomes"]
    );
    assert_eq!(
        names(outputs(GuidedStepId::Normalise, automatic())),
        ["Variable genes", "PCA elbow plot"]
    );
    assert_eq!(
        names(outputs(GuidedStepId::Clusters, automatic())),
        [
            "Resolution stability",
            "UMAP by cluster",
            "UMAP by cell-cycle phase"
        ]
    );
    // Set It draws no stability curve.
    assert_eq!(
        names(outputs(GuidedStepId::Clusters, Makes::default())),
        ["UMAP by cluster", "UMAP by cell-cycle phase"]
    );
    assert_eq!(
        names(outputs(GuidedStepId::Markers, automatic())),
        ["Top cluster marker genes", "Marker genes"]
    );
    assert!(runs_in_python(GuidedStepId::Clusters));
    assert!(runs_in_python(GuidedStepId::Markers));
    assert!(!runs_in_python(GuidedStepId::Report));

    let automatic = ran(
        GuidedStepId::Clusters,
        GuidedStatus::Done,
        json!({"resolution_mode": "automatic"}),
    );
    assert!(look_at(&automatic).unwrap().contains("stability line"));
    let fixed = ran(
        GuidedStepId::Clusters,
        GuidedStatus::Done,
        json!({"resolution_mode": "fixed"}),
    );
    assert_eq!(
        look_at(&fixed),
        Some("whether the same clusters mix samples on the map.")
    );
    assert_eq!(
        explanation(GuidedStepId::Quality),
        Some(
            "OmicVerse removes cells with few counts or genes, cells with a high share of mitochondrial reads, and doublets: two cells caught in one droplet."
        )
    );
    assert_eq!(explanation(GuidedStepId::Markers), None);
}

#[test]
fn the_choices_read_as_typed_and_start_from_what_ran() {
    use ScPythonQualityMode::*;
    assert_eq!(
        parse_cutoffs(Mads, " 1000 ", "0", "12.5", false),
        Some(ScPythonCutoffs {
            mode: Mads,
            min_counts: 1000.0,
            min_genes: 0.0,
            max_mito: 12.5,
            doublets: false,
        })
    );
    // Counts and genes take numbers from 0; mitochondrial 0 to 100.
    assert_eq!(parse_cutoffs(Fixed, "-1", "250", "20", true), None);
    assert_eq!(parse_cutoffs(Fixed, "500", "x", "20", true), None);
    assert_eq!(parse_cutoffs(Fixed, "500", "250", "101", true), None);
    assert_eq!(
        parse_normalisation("2000", "50", true),
        Some(ScPythonNormalisation {
            variable_genes: 2000,
            dims: 50,
            integrate: true,
        })
    );
    assert_eq!(parse_normalisation("0", "50", false), None);
    assert_eq!(parse_normalisation("2000", "2.5", false), None);
    assert_eq!(
        parse_clustering(true, "nonsense"),
        Some(ScPythonClustering::Automatic)
    );
    assert_eq!(
        parse_clustering(false, "0.8"),
        Some(ScPythonClustering::Fixed { resolution: 0.8 })
    );
    assert_eq!(parse_clustering(false, "0"), None);
    assert_eq!(resolution_text(1.0), "1.0");
    assert_eq!(resolution_text(0.6), "0.6");
    assert_eq!(resolution_text(0.75), "0.75");
    assert_eq!(amount(500.0), "500");
    assert_eq!(amount(1234.5), "1,234.5");
    assert_eq!(amount(0.0123), "0.01");

    let mut a = analysis(
        [
            GuidedStepId::Samples,
            GuidedStepId::Quality,
            GuidedStepId::Normalise,
            GuidedStepId::Clusters,
        ]
        .into_iter()
        .map(GuidedStep::new)
        .collect(),
    );
    assert_eq!(last_cutoffs(&a), ScPythonCutoffs::default());
    assert_eq!(last_clustering(&a), ScPythonClustering::Automatic);
    let changed = ScPythonCutoffs {
        mode: Mads,
        ..ScPythonCutoffs::default()
    };
    a.steps[1].requests = vec![QuickRequest::ScQualityPython {
        samples: Vec::new(),
        cutoffs: changed,
        output: sandhill_proto::SC_PYTHON_FILTERED.into(),
    }];
    a.steps[3].requests = vec![QuickRequest::ScClusterPython {
        input: sandhill_proto::SC_PYTHON_NORMALISED.into(),
        settings: ScPythonClustering::Fixed { resolution: 0.4 },
        output: sandhill_proto::SC_PYTHON_CLUSTERED.into(),
    }];
    assert_eq!(last_cutoffs(&a), changed);
    assert_eq!(
        last_clustering(&a),
        ScPythonClustering::Fixed { resolution: 0.4 }
    );
    assert_eq!(last_normalisation(&a), ScPythonNormalisation::default());
}

#[test]
fn marker_genes_says_what_it_found_and_opens_its_table_from_the_file() {
    // As python_markers.py returns it: the rail counts the clusters with
    // markers, the page says what to look at and the caution, word for word.
    let markers = ran(
        GuidedStepId::Markers,
        GuidedStatus::Done,
        json!({"rows": 1757, "genes_tested": 13714, "method": "wilcoxon", "exploratory": true,
               "top": [{"cluster": "1", "genes": ["LYZ", "S100A9"]}, {"cluster": "2", "genes": ["CCR7"]},
                       {"cluster": "3", "genes": []}],
               "outputs": ["results/sc_markers.csv"]}),
    );
    assert_eq!(
        step_summary(&markers, None, "the genes that stand out in each cluster"),
        "2 clusters with markers"
    );
    assert_eq!(
        look_at(&markers),
        Some(
            "larger dots mean more cells express the gene; warmer colours show higher average expression, scaled for each gene."
        )
    );
    assert_eq!(
        MARKERS_CAUTION,
        "Markers describe clusters. They aren't evidence that a condition changed a gene."
    );
    // Before it runs: the purpose; out of date: R's line.
    let mut waiting = markers.clone();
    waiting.status = GuidedStatus::NotRun;
    assert_eq!(
        step_summary(&waiting, None, "the genes that stand out in each cluster"),
        "the genes that stand out in each cluster"
    );
    waiting.status = GuidedStatus::OutOfDate;
    assert_eq!(
        step_summary(&waiting, None, "the genes that stand out in each cluster"),
        "Out of date: run it again"
    );
    // A cluster the test couldn't compare is the step's warning.
    let mut warned = markers;
    warned.status = GuidedStatus::Warning;
    warned.checks = vec![GuidedCheck {
        outcome: GuidedOutcome::Warning,
        text: "Cluster 3: no markers were returned with these filters.".into(),
    }];
    assert_eq!(
        step_summary(&warned, None, "the genes that stand out in each cluster"),
        "1 warning: cluster 3"
    );

    // Open Table reads the saved file with pandas into a Python name.
    assert_eq!(run::table_variable("sc_markers"), "sc_markers");
    assert_eq!(run::table_variable("pb_CD14+ Mono"), "pb_CD14__Mono");
    assert_eq!(run::table_variable("2nd"), "_2nd");
    assert_eq!(
        run::read_table_code("sc_markers", "results/sc_markers.csv"),
        "sc_markers = __import__(\"pandas\").read_csv(\"results/sc_markers.csv\")"
    );
    assert_eq!(
        run::read_table_code("t", "results/pseudobulk/B \"naive\"/a.csv"),
        "t = __import__(\"pandas\").read_csv(\"results/pseudobulk/B \\\"naive\\\"/a.csv\")"
    );
}

#[test]
fn the_report_is_written_from_the_record_in_python() {
    // Not a kernel step: no package blocks it.
    assert!(!runs_in_python(GuidedStepId::Report));
    let unusable = PythonUse {
        unusable: Some(Block::Unusable(NO_OMICVERSE)),
        ..PythonUse::default()
    };
    assert_eq!(block(&unusable, GuidedStepId::Report, true), None);
    assert_eq!(
        explanation(GuidedStepId::Report),
        Some(
            "One document with every step's figures, explanations and methods, to share or keep with the results. Its code is Python and folded away: a click shows it."
        )
    );
    let names = |(plots, tables): (Outputs, Outputs)| {
        plots
            .iter()
            .chain(tables)
            .map(|(name, _)| *name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(outputs(GuidedStepId::Report, automatic())),
        ["Quarto report", "HTML report"]
    );
    assert_eq!(METHODS_TITLE, "Methods, as the report writes them");
    let written = ran(GuidedStepId::Report, GuidedStatus::Done, json!({}));
    assert_eq!(
        step_summary(
            &written,
            None,
            "figures, tables and methods in one document"
        ),
        "Report written"
    );
}

mod choice {
    use super::*;
    use GuidedOmicverseCompatibility::*;
    use proptest::prelude::*;

    fn compatibility() -> impl Strategy<Value = GuidedOmicverseCompatibility> {
        prop::sample::select(vec![Tested, Untested, Unchecked, TooOld, Missing])
    }

    /// Better first, as the Guide's choice is described: the tested
    /// OmicVerse, another 2.4, then a wrapper that can't be read before it
    /// starts.
    fn preference(c: GuidedOmicverseCompatibility) -> Option<u8> {
        [Tested, Untested, Unchecked]
            .iter()
            .position(|usable| *usable == c)
            .map(|at| at as u8)
    }

    proptest! {
        /// A Python the person refused (an OmicVerse older than 2.4) is
        /// never started, and a usable own Python is preferred to
        /// installing one (fa555ff6), whatever order they were asked about
        /// in.
        #[test]
        fn a_refused_python_never_starts_and_a_usable_one_is_chosen(
            found in prop::collection::vec(compatibility(), 0..7),
            pin in any::<bool>(),
        ) {
            let probed: Vec<_> = found
                .iter()
                .enumerate()
                .map(|(i, c)| own(&format!("python{i}"), Some("2.4.3"), *c))
                .collect();
            let pinned = answer(pin.then_some("sandhill-omicverse"), None);
            let chosen = choose(Some(&pinned), &probed, probed.len());
            if pin {
                prop_assert_eq!(chosen.map(|(k, _)| k), Ok("sandhill-omicverse".to_string()));
                return Ok(());
            }
            let best = found.iter().filter_map(|c| preference(*c)).min();
            match chosen {
                Ok((kernel, _)) => {
                    let at = probed.iter().position(|(k, _)| *k == kernel).unwrap();
                    prop_assert!(!matches!(found[at], TooOld | Missing), "{kernel} started");
                    // The best one, the first asked about among equals.
                    prop_assert_eq!(preference(found[at]), best);
                    prop_assert!(found[..at].iter().all(|c| preference(*c) != best));
                }
                Err(why) => {
                    prop_assert_eq!(best, None, "a usable Python was passed over: {:?}", why);
                    let refused = found.contains(&TooOld);
                    prop_assert_eq!(matches!(why, Block::TooOld(_)), refused);
                }
            }
        }
    }
}
