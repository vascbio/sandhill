//! The comparison's numbers on small tables made by hand.

use super::*;
use crate::quick::reads::counts::tests::analysis;
use crate::quick::test_common::{TempDir, tempdir};
use crate::test_runtime::r_has;
use proptest::prelude::*;
use sandhill_proto::{
    QuickComparison, QuickDeBatch, QuickDeContrast, QuickDeDesign, QuickDeMethod, QuickDeOutput,
    QuickFactor, skips,
};

#[test]
fn the_comparisons_figure_fits_in_rscript_e() {
    // R drops a longer one, with only a warning, and draws nothing, as Read
    // quality's once did (2026-12-07). It counts the script as its front end
    // writes it, each space as `~+~` and each new line as `~n~`, and stops at
    // 10,000 bytes.
    let fits = |code: &str| code.replace(' ', "~+~").replace('\n', "~n~").len() + 2 <= 10_000;
    assert!(fits(PLOT));
    assert!(!fits(&"x <- 1\n".repeat(2000)));
}

fn count_mean() -> impl Strategy<Value = f64> {
    prop_oneof![
        Just(f64::NAN),
        Just(f64::INFINITY),
        Just(f64::NEG_INFINITY),
        any::<f64>(),
        Just(FLOOR),
        Just(f64::MAX),
        0.0..10_000.0,
    ]
}

proptest! {
    #[test]
    fn every_ranked_gene_survives_json(quick_mean in count_mean(), pipeline_mean in count_mean()) {
        if ranked_score(quick_mean, pipeline_mean).is_some() {
            let gene = ReadsCompareGene {
                gene_id: "TP53".into(),
                gene_name: "TP53".into(),
                quick_mean,
                pipeline_mean,
                reason: None,
            };
            let encoded = serde_json::to_value(&gene).unwrap();
            let decoded = serde_json::from_value::<ReadsCompareGene>(encoded);
            prop_assert_eq!(decoded.ok(), Some(gene));
        }
    }
}

#[test]
fn thousands_are_grouped() {
    assert_eq!(thousands(7), "7");
    assert_eq!(thousands(1198), "1,198");
    assert_eq!(thousands(62754), "62,754");
    assert_eq!(thousands(1234567), "1,234,567");
}

fn write(project: &Path, file: &str, text: &str) {
    let path = project.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

const QUICK: &str = "gene_id\tgene_name\tS1\tS2\tS3\tQ4
ENSG01.1\tGAPDH\t1000\t1100\t900\t1000
ENSG02.1\tACTB\t5000\t5200\t4800\t5000
ENSG03.1\tHLA-A\t200\t220\t180\t200
ENSG04.1\tLOW\t0\t0\t0\t0
ENSG05.1\tMT-CO1\t300\t300\t300\t300
ENSG06.1\tHLA-A\t50\t50\t50\t50
ENSG07.1\tMISSING\t10\t10\t10\t10
";

const PIPELINE: &str = "gene_id\tgene_name\tS1\tS2\tS3\tP5
ENSG01.1\tGAPDH\t1010\t1090\t905\t0
ENSG02.1\tACTB\t5100\t5150\t4850\t0
ENSG03.1\tHLA-A\t800\t880\t720\t0
ENSG04.1\tLOW\t40\t40\t40\t0
ENSG05.1\tMT-CO1\t290\t310\t300\t0
ENSG08.1\tNEWGENE\t500\t500\t500\t0
";

/// Where the genes sit: HLA-A has a copy on an alternative version of
/// chromosome 6, which only the quick count's transcripts have.
const ANNOTATION: &str = "\
chr1\tHAVANA\tgene\t1\t100\t.\t+\t.\tgene_id \"ENSG01.1\"; gene_name \"GAPDH\";
chr1\tHAVANA\ttranscript\t1\t100\t.\t+\t.\tgene_id \"ENSG01.1\"; transcript_id \"ENST01.1\"; gene_name \"GAPDH\";
chr7\tHAVANA\tgene\t1\t100\t.\t+\t.\tgene_id \"ENSG02.1\"; gene_name \"ACTB\";
chr6\tHAVANA\tgene\t1\t100\t.\t+\t.\tgene_id \"ENSG03.1\"; gene_name \"HLA-A\";
chr1\tHAVANA\tgene\t1\t100\t.\t+\t.\tgene_id \"ENSG04.1\"; gene_name \"LOW\";
chrM\tHAVANA\tgene\t1\t100\t.\t+\t.\tgene_id \"ENSG05.1\"; gene_name \"MT-CO1\";
chr6_GL000250v2_alt\tHAVANA\tgene\t1\t100\t.\t+\t.\tgene_id \"ENSG06.1\"; gene_name \"HLA-A\";
chr1\tHAVANA\tgene\t1\t100\t.\t+\t.\tgene_id \"ENSG07.1\"; gene_name \"MISSING\";
chr2\tHAVANA\tgene\t1\t100\t.\t+\t.\tgene_id \"ENSG08.1\"; gene_name \"NEWGENE\";
";

fn project_with(quick: &str, pipeline: &str) -> (TempDir, PathBuf) {
    let dir = tempdir().unwrap();
    let project = dir.path().join("project");
    write(&project, READS_COUNTS, quick);
    write(&project, PIPELINE_COUNTS, pipeline);
    (dir, project)
}

#[test]
fn a_nan_mean_keeps_the_gene_in_the_table_and_other_genes_in_the_reply() {
    let (_dir, project) = project_with(
        "gene_id\tgene_name\tS1\nENSG01\tTP53\t100\nENSG02\tGAPDH\t100\n",
        "gene_id\tgene_name\tS1\nENSG01\tTP53\tNaN\nENSG02\tGAPDH\t400\n",
    );
    let numbers = work_out(&project, "key".into(), None, None).unwrap();
    let serialized = serde_json::to_value(&numbers).unwrap();
    let decoded: Numbers = serde_json::from_value(serialized).unwrap();
    assert_eq!(decoded.genes.both, 2);
    assert_eq!(decoded.differ.len(), 1);
    assert_eq!(decoded.differ[0].gene_name, "GAPDH");
    assert!(
        fs::read_to_string(project.join(GENES))
            .unwrap()
            .contains("TP53\t100.000\tNaN")
    );
}

#[test]
fn both_tables_are_compared_per_sample_and_per_gene() {
    let (_dir, project) = project_with(QUICK, PIPELINE);
    let annotation = project.join("annotation.gtf");
    fs::write(&annotation, ANNOTATION).unwrap();
    let numbers = work_out(&project, "key".into(), Some(&annotation), None).unwrap();

    assert_eq!(
        numbers.genes,
        ReadsCompareGenes {
            quick: 7,
            pipeline: 6,
            both: 5,
            only_quick: 2,
            // HLA-A's copy is on a sequence the genome doesn't have; the
            // other gene only the quick count has is on chromosome 1.
            only_quick_off_genome: Some(1),
            only_pipeline: 1,
            correlation_low: numbers.genes.correlation_low,
            correlation_high: numbers.genes.correlation_high,
            floor: FLOOR,
        }
    );
    // Only the samples in both tables are correlated.
    assert_eq!(
        numbers.correlations.keys().collect::<Vec<_>>(),
        ["S1", "S2", "S3"]
    );
    let low = numbers.genes.correlation_low.unwrap();
    let high = numbers.genes.correlation_high.unwrap();
    assert!(0.8 < low && low <= high && high <= 1., "{low} {high}");
    assert_eq!(numbers.quick_samples, ["S1", "S2", "S3", "Q4"]);
    assert_eq!(numbers.pipeline_samples, ["S1", "S2", "S3", "P5"]);

    // HLA-A differs most, and the annotation tells why. LOW (0 against
    // 40) is under the floor, so it isn't one.
    let first = &numbers.differ[0];
    assert_eq!(first.gene_name, "HLA-A");
    assert_eq!(first.quick_mean, 200.);
    assert_eq!(first.pipeline_mean, 800.);
    assert_eq!(
        first.reason,
        Some(ReadsDifferReason::Copies {
            chromosome: "6".into()
        })
    );
    assert!(numbers.differ.iter().all(|gene| gene.gene_name != "LOW"));
    assert!(numbers.differ[1..].iter().all(|gene| gene.reason.is_none()));

    // The files, and the figure's note without R.
    assert_eq!(numbers.files, [GENES, DIFFERS]);
    assert_eq!(numbers.figure, None);
    assert!(
        numbers
            .figure_note
            .as_deref()
            .unwrap()
            .starts_with("Each gene’s mean count, both ways skipped.")
    );
    let genes = fs::read_to_string(project.join(GENES)).unwrap();
    assert!(genes.starts_with("gene_id\tgene_name\tmean_quick\tmean_pipeline\t"));
    assert!(genes.contains("ENSG03.1\tHLA-A\t200.000\t800.000\ttrue\ttrue\tchr6\ttrue\n"));
    assert!(genes.contains("ENSG06.1\tHLA-A\t50.000\t\ttrue\tfalse\tchr6_GL000250v2_alt\tfalse\n"));
    assert!(genes.contains("ENSG08.1\tNEWGENE\t\t500.000\tfalse\ttrue\tchr2\tfalse\n"));
    let differs = fs::read_to_string(project.join(DIFFERS)).unwrap();
    assert!(differs.contains(
        "ENSG03.1\tHLA-A\t200.0\t800.0\tIn the quick count it shares its reads with its copies on alternative versions of chromosome 6.\n"
    ));
}

#[test]
fn without_the_annotation_no_reason_is_given() {
    let (_dir, project) = project_with(QUICK, PIPELINE);
    let numbers = work_out(&project, "key".into(), None, None).unwrap();
    assert_eq!(numbers.genes.only_quick_off_genome, None);
    assert_eq!(numbers.differ[0].gene_name, "HLA-A");
    assert_eq!(numbers.differ[0].reason, None);
    let differs = fs::read_to_string(project.join(DIFFERS)).unwrap();
    assert!(differs.contains("\tNot known.\n"));
}

#[test]
fn ids_without_versions_still_match() {
    let quick = QUICK.replace(".1\t", "\t");
    let (_dir, project) = project_with(&quick, PIPELINE);
    let numbers = work_out(&project, "key".into(), None, None).unwrap();
    assert_eq!(numbers.genes.both, 5);
    assert_eq!(numbers.genes.only_pipeline, 1);
}

#[test]
fn the_numbers_are_kept_until_a_table_changes() {
    let (_dir, project) = project_with(QUICK, PIPELINE);
    let first = numbers(&project).unwrap();
    assert!(project.join(CACHE).is_file());
    // A cached answer: the files aren't written again.
    fs::remove_file(project.join(GENES)).unwrap();
    let cached = numbers(&project).unwrap();
    assert_eq!(cached.key, first.key);
    assert_eq!(cached.genes.both, first.genes.both);
    assert_eq!(cached.differ.len(), first.differ.len());
    assert!(!project.join(GENES).exists());
    // A changed table is worked out again.
    write(
        &project,
        PIPELINE_COUNTS,
        &PIPELINE.replace("ENSG08.1\tNEWGENE\t500\t500\t500\t0\n", ""),
    );
    let second = numbers(&project).unwrap();
    assert_ne!(second.key, first.key);
    assert_eq!(second.genes.only_pipeline, 0);
    assert!(project.join(GENES).is_file());
}

fn settings(reduced: Option<&str>) -> QuickDeSettings {
    let samples: Vec<String> = ["S1", "S2", "S3", "S4", "S5", "S6"]
        .map(String::from)
        .to_vec();
    let groups = samples
        .iter()
        .enumerate()
        .map(|(at, sample)| (sample.clone(), if at < 3 { "WT" } else { "KO" }.to_owned()))
        .collect();
    QuickDeSettings {
        chip: false,
        fragments: false,
        method: QuickDeMethod::Deseq2,
        design: QuickDeDesign {
            formula: "~ condition".into(),
            factors: vec![QuickFactor::from_pairs("condition".into(), groups)],
            numeric: None,
            combined: None,
        },
        reduced: reduced.map(Into::into),
        batch: QuickDeBatch::None,
        shrink: false,
        quality_weights: false,
        low_expression: None,
        gene: "gene_id".into(),
        label: Some("gene_name".into()),
        samples,
        cutoffs: Default::default(),
        outputs: vec![QuickDeOutput {
            name: "changed_KO_vs_WT".into(),
            comparison: QuickComparison {
                higher: "KO".into(),
                lower: "WT".into(),
            },
            contrast: QuickDeContrast::Levels {
                factor: "condition".into(),
                higher: "KO".into(),
                lower: "WT".into(),
                at: Vec::new(),
            },
        }],
        normalized: "normalized".into(),
        directory: "results".into(),
        library_sizes: None,
        normalise: None,
        annotation_file: None,
    }
}

const RESULTS_HEADER: &str = "\"gene_id\",\"gene_name\",\"baseMean\",\"log2FoldChange\",\"lfcSE\",\"stat\",\"pvalue\",\"padj\"\n";

fn results(rows: &[(&str, f64, Option<f64>)]) -> String {
    let mut text = RESULTS_HEADER.to_owned();
    for (gene, fc, padj) in rows {
        let padj = padj.map(|p| p.to_string()).unwrap_or_default();
        text.push_str(&format!(
            "\"{gene}\",\"{gene}, a name\",100,{fc},0.1,1,0.001,{padj}\n"
        ));
    }
    text
}

fn write_results(project: &Path, quick: &str, pipeline: &str) {
    for (route, text) in [(ReadsRoute::Quick, quick), (ReadsRoute::Pipeline, pipeline)] {
        write(
            project,
            &format!("{}/changed_KO_vs_WT.csv", route_folder(route)),
            text,
        );
    }
}

#[test]
fn the_changed_genes_are_compared_both_ways() {
    let (_dir, project) = project_with(QUICK, PIPELINE);
    let quick = results(&[
        ("G1", 2.0, Some(0.001)),
        ("G2", 1.5, Some(0.01)),
        ("G6", -1.8, Some(0.001)),
        // Found only by the quick count; the pipeline narrowly missed it.
        ("G3", 1.2, Some(0.04)),
        // Under the fold-change cut-off.
        ("G4", 0.5, Some(0.001)),
        ("G5", -0.2, Some(0.5)),
        ("G7", 3.0, None),
    ]);
    let pipeline = results(&[
        ("G1", 2.1, Some(0.002)),
        ("G2", 1.4, Some(0.02)),
        ("G6", -1.9, Some(0.003)),
        ("G3", 1.1, Some(0.07)),
        ("G4", 0.4, Some(0.001)),
        // Found only by the full pipeline, far from the quick count's.
        ("G5", -2.0, Some(0.001)),
    ]);
    write_results(&project, &quick, &pipeline);
    let samples = vec!["S1".to_owned(), "S2".to_owned()];
    let changed = compare_changed(&project, &settings(None), samples.clone()).unwrap();
    assert_eq!(changed.samples, samples);
    assert_eq!(changed.method, "DESeq2");
    let [c] = changed.comparisons.as_slice() else {
        panic!("{changed:?}")
    };
    assert_eq!(c.name, "changed_KO_vs_WT");
    assert_eq!(c.label.as_deref(), Some("KO against WT"));
    assert_eq!((c.both, c.only_quick, c.only_pipeline), (3, 1, 1));
    assert_eq!(c.near_cutoff, 1);
    assert!(c.fold_change_correlation.unwrap() > 0.99);
    let table = fs::read_to_string(project.join(CHANGED_TABLE)).unwrap();
    assert!(table.contains("changed_KO_vs_WT\tG3\t1.2\t0.04\t1.1\t0.07\ttrue\tfalse\n"));
    assert!(!table.contains("\tG4\t"), "{table}");

    // An omnibus test counts by the adjusted p alone: G4 is found both
    // ways, and G3 is still found only by the quick count.
    let omnibus = compare_changed(&project, &settings(Some("~ 1")), Vec::new()).unwrap();
    let c = &omnibus.comparisons[0];
    assert_eq!((c.both, c.only_quick, c.only_pipeline), (4, 1, 1));
}

fn with_request(settings: QuickDeSettings) -> GuidedAnalysis {
    let mut analysis = analysis();
    let step = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::Changed)
        .unwrap();
    step.requests.push(QuickRequest::Differential {
        table: "counts".into(),
        settings: Box::new(settings),
    });
    analysis
}

#[test]
fn the_changed_genes_wait_for_find_changed_genes_and_follow_its_settings() {
    let (_dir, project) = project_with(QUICK, PIPELINE);
    let waiting = changed_state(&project, &analysis(), None).unwrap();
    assert_eq!(
        waiting,
        (ReadsCompareChangedState::WaitingForSettings, None)
    );

    let analysis = with_request(settings(None));
    assert_eq!(
        changed_state(&project, &analysis, None).unwrap(),
        (ReadsCompareChangedState::Ready, None)
    );
    assert_eq!(
        changed_state(&project, &analysis, Some(Some(1_700_000_000)))
            .unwrap()
            .0,
        ReadsCompareChangedState::Running {
            started_at: Some(1_700_000_000)
        }
    );

    // A finished run is kept for these tables and settings.
    let changed = ReadsCompareChanged {
        comparisons: Vec::new(),
        samples: vec!["S1".into()],
        method: "DESeq2".into(),
    };
    let key = changed_key(&project, &settings(None)).unwrap();
    write(
        &project,
        CHANGED,
        &serde_json::to_string(&ChangedSaved {
            key: key.clone(),
            changed: changed.clone(),
        })
        .unwrap(),
    );
    assert_eq!(
        changed_state(&project, &analysis, None).unwrap(),
        (ReadsCompareChangedState::Done, Some(changed.clone()))
    );
    // Changed settings, or a changed table, make it ready to run again.
    let other = with_request(settings(Some("~ 1")));
    assert_eq!(
        changed_state(&project, &other, None).unwrap().0,
        ReadsCompareChangedState::Ready
    );
    write(&project, READS_COUNTS, &QUICK.replace("1100", "1101"));
    assert_eq!(
        changed_state(&project, &analysis, None).unwrap().0,
        ReadsCompareChangedState::Ready
    );

    // A failure is shown until something changes.
    let key = changed_key(&project, &settings(None)).unwrap();
    write(
        &project,
        FAILED,
        &serde_json::to_string(&FailedSaved {
            key,
            message: "DESeq2 isn't installed in this R.".into(),
        })
        .unwrap(),
    );
    assert_eq!(
        changed_state(&project, &analysis, None).unwrap().0,
        ReadsCompareChangedState::Failed {
            message: "DESeq2 isn't installed in this R.".into()
        }
    );
}

fn compared() -> ReadsComparison {
    let way = |route, in_use| ReadsCompareWay {
        route,
        elapsed_seconds: Some(60),
        genes: 62_754,
        samples: Vec::new(),
        in_use,
    };
    ReadsComparison {
        quick: way(ReadsRoute::Quick, true),
        pipeline: way(ReadsRoute::Pipeline, false),
        samples: Vec::new(),
        genes: ReadsCompareGenes {
            correlation_low: Some(0.991),
            correlation_high: Some(0.994),
            floor: FLOOR,
            ..Default::default()
        },
        figure: None,
        figure_note: None,
        differ: Vec::new(),
        only_pipeline_samples: Vec::new(),
        only_quick_samples: Vec::new(),
        quick_index: None,
        quick_fastp: Some("1.4.0".into()),
        quick_salmon: Some("2.12.0".into()),
        pipeline_release: "nf-core/rnaseq 3.28.0".into(),
        pipeline_salmon: Some("1.10.3".into()),
        reference: Some("GENCODE 50".into()),
        changed_state: ReadsCompareChangedState::Done,
        changed: Some(ReadsCompareChanged {
            comparisons: vec![ReadsCompareComparison {
                name: "changed".into(),
                label: None,
                both: 1198,
                only_quick: 42,
                only_pipeline: 37,
                near_cutoff: 60,
                fold_change_correlation: Some(0.99),
            }],
            samples: Vec::new(),
            method: "DESeq2".into(),
        }),
        files: Vec::new(),
        in_report: true,
    }
}

#[test]
fn the_reports_paragraph_names_the_other_way() {
    // With the full pipeline's counts in use, as drawn.
    let mut both = compared();
    both.quick.in_use = false;
    both.pipeline.in_use = true;
    assert_eq!(
        paragraph(&both),
        "Two ways of counting. The same reads were also counted with fastp 1.4.0 and Salmon 2.12.0 against the GENCODE 50 transcripts. Each sample’s two counts agreed closely (a correlation of 0.99 between their logs in every sample). With the same groups and settings, 1,198 genes changed both ways, 42 only with fastp and Salmon and 37 only with nf-core/rnaseq, most near the cut-off."
    );

    // With the quick count's in use, and samples that agree less.
    let mut quick = compared();
    quick.genes.correlation_low = Some(0.912);
    quick.changed = None;
    assert_eq!(
        paragraph(&quick),
        "Two ways of counting. The same reads were also counted with nf-core/rnaseq 3.28.0, its default settings, STAR aligning them to the genome and Salmon counting from the alignments. Each sample’s two counts had a correlation of 0.91 to 0.99 between their logs."
    );

    // A named comparison, few of its genes near the cut-off.
    let mut named = compared();
    let changed = named.changed.as_mut().unwrap();
    changed.comparisons[0].label = Some("KO against WT".into());
    changed.comparisons[0].near_cutoff = 3;
    assert!(paragraph(&named).ends_with(
        "With the same groups and settings (KO against WT), 1,198 genes changed both ways, 42 only with fastp and Salmon and 37 only with nf-core/rnaseq."
    ));
}

#[test]
fn the_reports_paragraph_waits_for_the_tick() {
    let (_dir, project) = project_with(QUICK, PIPELINE);
    // Without the tick there is no paragraph, whatever the counts.
    assert_eq!(report_paragraph(&project, &analysis()), None);
}

/// R before 4.4 reads what it runs 4,095 bytes at a time, and refuses a line
/// cut in the middle of an escape such as `\n`. Sandhill's code is one line of
/// 700 KB. `source` reads a file whole.
#[test]
fn an_older_r_is_given_no_line_that_it_would_cut() {
    use std::os::unix::fs::PermissionsExt as _;

    let (_dir, project) = project_with(QUICK, PIPELINE);
    let older = project.join("Rscript");
    let last_line = r#"#!/bin/sh
case $1 in
  -e) echo "$2" ;;
  *) cat "$1" ;;
esac | LC_ALL=C awk 'length > 4095 { cut = 1 } END { print cut ? "a line was cut" : $0 }' >&2
"#;
    fs::write(&older, last_line).unwrap();
    fs::set_permissions(&older, fs::Permissions::from_mode(0o700)).unwrap();
    let said = run_changed(&project, &settings(None), Some(&older)).unwrap_err();
    assert_eq!(
        said.to_string(),
        r#"source(".sandhill/compare/changed.R", keep.source = FALSE)"#
    );
}

/// Find changed genes' own R code, on both tables, in a real R with DESeq2.
#[test]
fn the_changed_genes_run_on_both_tables_in_r() {
    let Some(rscript) = crate::agents::find("Rscript") else {
        skips::test(skips::r());
        return;
    };
    if !r_has(&rscript, &["DESeq2", "jsonlite"]) {
        return;
    }
    // 400 genes in six samples; every tenth changes three-fold in KO, and
    // the full pipeline's counts differ a little from the quick count's.
    let mut quick = String::from("gene_id\tgene_name\tS1\tS2\tS3\tS4\tS5\tS6\n");
    let mut pipeline = quick.clone();
    let mut seed = 12_345_u64;
    let mut noise = move || {
        // A small fixed generator: within 25% either way.
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        0.75 + 0.5 * ((seed >> 33) as f64 / f64::from(u32::MAX))
    };
    for gene in 0..400u32 {
        let base = f64::from(50 + (gene * 37) % 900);
        let mut q = format!("ENSG{gene:05}.1\tG{gene}");
        let mut p = q.clone();
        for sample in 0..6u32 {
            let ko = sample >= 3 && gene % 10 == 0;
            let value = (if ko { base * 3. } else { base } * noise()).round();
            q.push_str(&format!("\t{value}"));
            p.push_str(&format!("\t{}", value + f64::from((gene + sample) % 4)));
        }
        quick.push_str(&q);
        quick.push('\n');
        pipeline.push_str(&p);
        pipeline.push('\n');
    }
    let (_dir, project) = project_with(&quick, &pipeline);
    let changed = run_changed(&project, &settings(None), Some(&rscript)).unwrap();
    let c = &changed.comparisons[0];
    assert!(c.both >= 30, "{changed:?}");
    assert!(c.only_quick + c.only_pipeline < 10, "{changed:?}");
    assert!(c.fold_change_correlation.unwrap() > 0.95, "{changed:?}");
    for route in [ReadsRoute::Quick, ReadsRoute::Pipeline] {
        assert!(
            project
                .join(route_folder(route))
                .join("changed_KO_vs_WT.csv")
                .is_file()
        );
    }
    assert!(project.join(CHANGED_TABLE).is_file());
}
