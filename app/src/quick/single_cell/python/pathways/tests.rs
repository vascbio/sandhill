//! Pathways' words, choices and states, against `python_pathways.py`, the
//! library list (`crates/daemon/assets/quick/pathway-libraries.json`) and
//! the drawing.

use sandhill_proto::{
    GuidedAnalysis, GuidedKind, GuidedLanguage, GuidedStatus, GuidedStep, GuidedStepId, Known,
    QuickCard, QuickRequest, ScEnrichMethod, ScGeneSetDownloadPlan, ScGeneSetInfo, ScGeneSetSource,
    ScGeneSetState, ScPathwayLibrary, ScPathwaySpecies, ScPythonCompareSettings,
};
use serde_json::json;

use super::*;

fn library(
    library: ScPathwayLibrary,
    label: &str,
    bytes: u64,
    sources: &[&str],
    state: ScGeneSetState,
) -> ScGeneSetDownloadPlan {
    ScGeneSetDownloadPlan {
        info: ScGeneSetInfo {
            library,
            label: label.into(),
            year: 2021,
            native_species: ScPathwaySpecies::Human,
            sources: sources
                .iter()
                .map(|name| ScGeneSetSource {
                    name: (*name).into(),
                    url: format!("https://example.org/{name}"),
                })
                .collect(),
            bytes,
            sha256: String::new(),
        },
        state,
        file: format!("/Users/someone/lab/kang/results/genesets/{label}.txt"),
        reason: match state {
            ScGeneSetState::Missing => "Pathways needs this gene set library once. The analysis can use it offline afterwards.",
            ScGeneSetState::Ready => "These gene sets are saved in this analysis and ready to use offline.",
            ScGeneSetState::Invalid => "The saved gene sets are incomplete or different from Sandhill’s checked copy. Download the checked copy to use Pathways offline.",
        }
        .into(),
        free_mb: Some(41_234),
        refused: None,
    }
}

#[test]
fn the_download_is_said_before_run_with_its_real_size_and_source() {
    let go = library(
        ScPathwayLibrary::GoBp2021,
        "GO biological process 2021",
        1_537_117,
        &["Stanford Digital Repository", "figshare"],
        ScGeneSetState::Missing,
    );
    // The drawn line, with the measured size (the drawing's 7 MB was a
    // placeholder).
    assert_eq!(
        download_line(&go).as_deref(),
        Some(
            "GO biological process 2021 isn't in this analysis yet. Running downloads it once (about 1.5 MB, from Stanford's data repository) into results/genesets/, so the report can run again offline."
        )
    );
    let kegg = library(
        ScPathwayLibrary::KeggHuman2021,
        "KEGG 2021 human, from Enrichr",
        209_631,
        &["Enrichr"],
        ScGeneSetState::Missing,
    );
    assert_eq!(
        download_line(&kegg).as_deref(),
        Some(
            "KEGG 2021 human, from Enrichr isn't in this analysis yet. Running downloads it once (about 210 KB) into results/genesets/, so the report can run again offline."
        )
    );
    // Ready: nothing to say; damaged: the background program's words.
    let mut ready = go.clone();
    ready.state = ScGeneSetState::Ready;
    assert_eq!(download_line(&ready), None);
    let mut damaged = go.clone();
    damaged.state = ScGeneSetState::Invalid;
    damaged.reason = library(
        ScPathwayLibrary::GoBp2021,
        "x",
        1,
        &[],
        ScGeneSetState::Invalid,
    )
    .reason;
    assert_eq!(
        download_line(&damaged).as_deref(),
        Some(
            "The saved gene sets are incomplete or different from Sandhill’s checked copy. Download the checked copy to use Pathways offline."
        )
    );

    // The review: what and where (inside the analysis), why, size and
    // free space, and its sources in order.
    assert_eq!(
        download_review(&go, Some("/Users/someone/lab/kang")),
        [
            "Download GO biological process 2021 into results/genesets.",
            "Pathways needs this gene set library once. The analysis can use it offline afterwards.",
            "1.5 MB to download · 41.2 GB free",
            "From Stanford Digital Repository, or figshare if it can't be reached.",
        ]
    );
    assert_eq!(
        download_review(&kegg, Some("/Users/someone/lab/kang"))[3],
        "From Enrichr."
    );
}

#[test]
fn the_choices_read_as_typed_with_their_limits() {
    use ScEnrichMethod::*;
    assert_eq!(
        parse_settings(Gsea, ScPathwayLibrary::Reactome2022, " 0.1 ", "15", "300"),
        Some(sandhill_proto::ScPythonPathwaysSettings {
            library: ScPathwayLibrary::Reactome2022,
            method: Gsea,
            term_padj: 0.1,
            min_size: 15,
            max_size: 300,
        })
    );
    // Above 0 and at most 1; whole sizes from 1, the smallest at most the
    // largest.
    for (padj, min, max) in [
        ("0", "10", "500"),
        ("1.5", "10", "500"),
        ("x", "10", "500"),
        ("0.05", "0", "500"),
        ("0.05", "600", "500"),
        ("0.05", "10.5", "500"),
    ] {
        assert_eq!(
            parse_settings(Ora, ScPathwayLibrary::GoBp2021, padj, min, max),
            None,
            "{padj} {min} {max}"
        );
    }
    assert!(parse_settings(Ora, ScPathwayLibrary::GoBp2021, "1", "10", "10").is_some());
    assert_eq!(
        method_line(Ora),
        "Looks for gene sets among the changed genes, higher and lower apart, with the genes tested as the background."
    );
    assert_eq!(table_label("up"), "Higher terms");
    assert_eq!(table_label("down"), "Lower terms");
    assert_eq!(table_label("gsea"), "Gene set enrichment");
}

fn analysis_with(compare: Option<GuidedStep>, organism: &str) -> GuidedAnalysis {
    let mut steps: Vec<GuidedStep> = GuidedKind::SingleCell
        .steps_in(GuidedLanguage::Python)
        .iter()
        .copied()
        .map(GuidedStep::new)
        .collect();
    steps[0].facts = json!({"organism": organism});
    if let Some(compare) = compare
        && let Some(slot) = steps.iter_mut().find(|s| s.id == GuidedStepId::Compare)
    {
        *slot = compare;
    }
    GuidedAnalysis {
        figure_colours: None,
        reads: None,
        version: 1,
        kind: GuidedKind::SingleCell,
        language: GuidedLanguage::Python,
        name: "kang".into(),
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

fn compare_step(up: u64, compared: bool) -> GuidedStep {
    GuidedStep {
        status: GuidedStatus::Warning,
        requests: vec![QuickRequest::ScComparePython {
            input: "results/sc_named.h5ad".into(),
            samples: Vec::new(),
            conditions: vec!["ctrl".into(), "stim".into()],
            settings: ScPythonCompareSettings::default(),
            directory: "results/pseudobulk".into(),
        }],
        facts: json!({"cell_types": [{"cell_type": "CD14 Mono", "compared": compared,
            "comparisons": [{"higher": "stim", "lower": "ctrl", "up": up, "down": 0}]}]}),
        ..GuidedStep::new(GuidedStepId::Compare)
    }
}

#[test]
fn pathways_reads_the_saved_python_comparison_and_says_why_it_cannot() {
    let card = QuickCard::default();
    assert_eq!(
        source(&analysis_with(None, "human"), &card).unwrap_err(),
        "Compare conditions first."
    );
    let found = source(&analysis_with(Some(compare_step(3, true)), "mouse"), &card).unwrap();
    assert_eq!(found, (ScPathwaySpecies::Mouse, true));
    // Nothing changed: over-representation can't run (GSEA can).
    assert_eq!(
        source(&analysis_with(Some(compare_step(0, true)), "human"), &card).unwrap(),
        (ScPathwaySpecies::Human, false)
    );
    assert_eq!(
        source(&analysis_with(Some(compare_step(3, false)), "human"), &card).unwrap_err(),
        "No cell types could be compared, so there are no pathways to look for."
    );
    // Another organism can't run; gene names that tell neither: the
    // recorded organism stands in.
    let other = analysis_with(Some(compare_step(3, true)), "zebrafish");
    assert!(
        source(&other, &card)
            .unwrap_err()
            .contains("human or mouse")
    );
    let mut unknown = analysis_with(Some(compare_step(3, true)), "human");
    unknown.steps[0].facts = json!({});
    assert!(
        source(&unknown, &card)
            .unwrap_err()
            .contains("human or mouse")
    );
    let mut told = QuickCard::default();
    told.organism = Some(Known::told("human".to_owned()));
    assert_eq!(source(&unknown, &told).unwrap().0, ScPathwaySpecies::Human);
    // A comparison recorded by R's request can't be read by Python's step.
    let mut r = compare_step(3, true);
    r.requests = Vec::new();
    assert_eq!(
        source(&analysis_with(Some(r), "human"), &card).unwrap_err(),
        RERUN_COMPARE
    );
}

#[test]
fn the_results_name_each_comparisons_terms() {
    let step = GuidedStep {
        status: GuidedStatus::Done,
        facts: json!({"status": "tested", "pathways": [
            {"cell_type": "CD14 Mono", "folder": "CD14_Mono", "higher": "stim", "lower": "ctrl",
             "up": 169, "down": 22, "tested_genes": 9968,
             "tables": [{"direction": "up", "table": "pw_CD14_Mono_stim_vs_ctrl_up", "file": "results/pathways/CD14_Mono/stim_vs_ctrl_up.csv"},
                        {"direction": "down", "table": "pw_CD14_Mono_stim_vs_ctrl_down", "file": "results/pathways/CD14_Mono/stim_vs_ctrl_down.csv"}]},
            {"cell_type": "B cells", "folder": "B_cells", "higher": "stim", "lower": "ctrl",
             "up": 0, "down": 0, "tested_genes": 9000, "tables": []},
        ]}),
        ..GuidedStep::new(GuidedStepId::Pathways)
    };
    let found = results(&step);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].tables.len(), 2);
    assert_eq!(found[0].pair.higher, "stim");
    assert_eq!(
        crate::quick::single_cell::python::step_summary(
            &step,
            None,
            "what the changed genes do together"
        ),
        "2 comparisons · 191 terms found"
    );
}
