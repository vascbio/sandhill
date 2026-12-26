//! Both counts, side by side, in each drawn state, from the background
//! program's comparison, drawn without a window; and the Counts pills'
//! lines for either way in use.

use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{
    GuidedAnalysis, GuidedInput, GuidedInputRole, GuidedKind, GuidedLanguage, GuidedReads,
    PIPELINE_COUNTS, PipelineRunState, PipelineStage, READS_COUNTS, ReadsCompareChanged,
    ReadsCompareChangedState, ReadsCompareComparison, ReadsCompareGene, ReadsCompareGenes,
    ReadsCompareSample, ReadsCompareWay, ReadsComparison, ReadsDifferReason, ReadsIndex,
    ReadsOrganism, ReadsRoute, ReadsRunState, ReadsSelection, ReadsStage,
};

use super::view::{COMPARE_CHANGED, CompareActions, ComparePage, section};
use super::*;
use crate::quick::guided::fading_tables::goes_on;
use crate::quick::guided::reads::ReadsGuide;

const LIMIT: Duration = Duration::from_secs(10);

const NAMES: [&str; 12] = [
    "WT_1", "WT_2", "WT_3", "WT_4", "WT_5", "WT_6", "KO_1", "KO_2", "KO_3", "KO_4", "KO_5", "KO_6",
];

fn gene(name: &str, quick: f64, pipeline: f64, chromosome: Option<&str>) -> ReadsCompareGene {
    ReadsCompareGene {
        gene_id: format!("ENSG-{name}"),
        gene_name: name.into(),
        quick_mean: quick,
        pipeline_mean: pipeline,
        reason: chromosome.map(|c| ReadsDifferReason::Copies {
            chromosome: c.into(),
        }),
    }
}

/// The drawings' study, counted both ways, the quick count's table in use.
fn drawn() -> ReadsComparison {
    let names: Vec<String> = NAMES.iter().map(|n| (*n).to_owned()).collect();
    let samples = NAMES
        .iter()
        .enumerate()
        .map(|(ix, name)| ReadsCompareSample {
            sample: (*name).into(),
            paired: true,
            reads: Some(30_800_000 + ix as u64 * 100_000),
            kept_quick: Some(96.2),
            kept_pipeline: Some(97.8),
            counted_quick: Some(93.0),
            aligned_pipeline: Some(92.0),
            library_quick: Some("ISR".into()),
            library_pipeline: Some("ISR".into()),
            correlation: Some(0.991 + ix as f64 * 0.0002),
        })
        .collect();
    ReadsComparison {
        quick: ReadsCompareWay {
            route: ReadsRoute::Quick,
            elapsed_seconds: Some(2 * 3600 + 41 * 60),
            genes: 62_754,
            samples: names.clone(),
            in_use: true,
        },
        pipeline: ReadsCompareWay {
            route: ReadsRoute::Pipeline,
            elapsed_seconds: Some(16 * 3600 + 42 * 60),
            genes: 61_228,
            samples: names.clone(),
            in_use: false,
        },
        samples,
        genes: ReadsCompareGenes {
            quick: 62_754,
            pipeline: 61_228,
            both: 61_228,
            only_quick: 1_526,
            only_quick_off_genome: Some(1_526),
            only_pipeline: 0,
            correlation_low: Some(0.991),
            correlation_high: Some(0.994),
            floor: 100.0,
        },
        figure: None,
        figure_note: None,
        differ: vec![
            gene("HLA-DRB1", 8412.0, 12960.0, Some("6")),
            gene("HLA-DQA1", 2108.0, 3377.0, Some("6")),
            gene("KIR2DL4", 210.0, 388.0, Some("19")),
            gene("SNORD3A", 5120.0, 1830.0, None),
            gene("MT-RNR2", 90_000.0, 80_000.0, None),
        ],
        only_pipeline_samples: Vec::new(),
        only_quick_samples: Vec::new(),
        quick_index: Some(ReadsIndex::Full),
        quick_fastp: Some("1.4.0".into()),
        quick_salmon: Some("2.12.0".into()),
        pipeline_release: "nf-core/rnaseq 3.28.0".into(),
        pipeline_salmon: Some("2.11.0".into()),
        reference: Some("GENCODE 50".into()),
        changed_state: ReadsCompareChangedState::Done,
        changed: Some(ReadsCompareChanged {
            comparisons: vec![ReadsCompareComparison {
                name: "changed_KO_vs_WT".into(),
                label: Some("KO against WT".into()),
                both: 1198,
                only_quick: 42,
                only_pipeline: 37,
                near_cutoff: 60,
                fold_change_correlation: Some(0.991),
            }],
            samples: names,
            method: "DESeq2".into(),
        }),
        files: Vec::new(),
        in_report: false,
    }
}

#[test]
fn the_comparisons_words_are_the_drawings() {
    let c = drawn();
    assert_eq!(
        card_lines(&c, Way::Quick),
        ["fastp and Salmon 2.12.0", "Counted in 2h 41m"]
    );
    assert_eq!(
        card_lines(&c, Way::Pipeline),
        ["nf-core/rnaseq 3.28.0", "Counted in 16h 42m"]
    );
    assert_eq!(
        per_gene(&c.genes),
        "62,754 genes in the quick count’s table and 61,228 in the full pipeline’s; 61,228 in both. The 1,526 only in the quick count are on the genome’s patches and alternative versions."
    );
    assert_eq!(
        agreement(&c).unwrap(),
        "Each sample’s two counts agree closely: the correlation of their logs is 0.99 in every sample."
    );
    assert_eq!(
        differ_rows(&c.differ),
        [
            [
                "HLA-DRB1",
                "8,412",
                "12,960",
                "In the quick count it shares its reads with its copies on alternative versions of chromosome 6."
            ],
            ["HLA-DQA1", "2,108", "3,377", "The same, on chromosome 6."],
            ["KIR2DL4", "210", "388", "The same, on chromosome 19."],
            ["SNORD3A", "5,120", "1,830", "Not known."],
        ]
        .map(|row| row.map(String::from))
    );
    let found = &c.changed.as_ref().unwrap().comparisons[0];
    assert_eq!(
        changed_intro(found),
        "Find changed genes on both tables, with the same groups and settings (KO against WT):"
    );
    assert_eq!(
        changed_sentence(found),
        "1,198 found both ways; 42 only with the quick count, 37 only with the full pipeline, most near the cut-off. The fold changes of the 1,198 agree closely: a correlation of 0.99."
    );
    assert_eq!(
        changed_running(Some(1_000), 1_100),
        "Finding changed genes on both tables, with the same groups and settings · 1m 40s so far"
    );
    assert_eq!(
        expected(&c),
        [
            "Two trimmers: fastp in the quick count, Trim Galore in the full pipeline.",
            "Two ways of placing reads: Salmon alone, with the genome as a decoy, or STAR aligning to the genome and Salmon counting from the alignments.",
            "Salmon 2.12.0 in the quick count, 2.11.0 in the full pipeline.",
            "Genes on the genome’s patches and alternative versions, which only the quick count keeps. Where such a gene also has a copy on the main chromosomes, the quick count shares the reads between them, as for HLA-DRB1, HLA-DQA1 and KIR2DL4 above.",
            "Samples left out one way only: none here.",
        ]
    );
    assert_eq!(
        after_line(Way::Pipeline),
        "Your samples and the steps after it now read the full pipeline’s table. They run again when you continue."
    );
    assert_eq!(
        library_both(Some("ISR"), Some("ISR")),
        "paired, stranded (reverse)"
    );
    assert_eq!(saved(&c), "Saved in results/compare/: the tables.");
}

#[test]
fn the_comparisons_other_words() {
    let mut c = drawn();
    c.genes.only_quick_off_genome = Some(1_500);
    c.genes.only_pipeline = 3;
    assert_eq!(
        per_gene(&c.genes),
        "62,754 genes in the quick count’s table and 61,228 in the full pipeline’s; 61,228 in both. Of the 1,526 only in the quick count, 1,500 are on the genome’s patches and alternative versions. 3 are only in the full pipeline’s."
    );
    c.genes.only_quick_off_genome = None;
    assert!(per_gene(&c.genes).contains(" 1,526 are only in the quick count’s."));
    c.genes.correlation_low = Some(0.9);
    c.samples[8].correlation = Some(0.9);
    assert_eq!(
        agreement(&c).unwrap(),
        "Each sample’s two counts: the correlation of their logs is 0.90 to 0.99, lowest in KO_3."
    );
    c.quick_index = Some(ReadsIndex::Small);
    c.only_pipeline_samples = vec!["KO_2".into()];
    c.differ.retain(|g| g.reason.is_none());
    let lines = expected(&c);
    assert!(lines[1].contains("Salmon alone, against the transcripts only"));
    assert!(lines[3].ends_with("shares the reads between them."));
    assert_eq!(
        lines[4],
        "Samples left out one way only: KO_2, left out of the quick count."
    );
    let quiet = ReadsCompareComparison {
        name: "changed".into(),
        label: None,
        both: 12,
        only_quick: 0,
        only_pipeline: 0,
        near_cutoff: 0,
        fold_change_correlation: Some(0.8),
    };
    assert_eq!(
        changed_intro(&quiet),
        "Find changed genes on both tables, with the same groups and settings:"
    );
    assert_eq!(
        changed_sentence(&quiet),
        "12 found both ways; none only one way. The fold changes of the 12 have a correlation of 0.80."
    );
    assert_eq!(
        after_line(Way::Quick),
        "Your samples and the steps after it now read the quick count’s table. They run again when you continue."
    );
    assert_eq!(
        library_both(Some("ISR"), Some("IU")),
        "paired, stranded (reverse); paired, unstranded"
    );
}

fn actions() -> CompareActions {
    CompareActions {
        use_counts: Rc::new(|_| {}),
        report: Rc::new(|_| {}),
        changed: Rc::new(|| {}),
    }
}

fn page(c: &ReadsComparison) -> ComparePage<'_> {
    ComparePage {
        comparison: c,
        chosen: None,
        busy: false,
        error: None,
        figure: None,
        now: 1_100,
    }
}

fn drawing(id: &str, page: ComparePage) -> View {
    view()
        .w(px(1000.0))
        .test_id(id)
        .child(section(page, &actions()))
}

#[component]
fn States() -> impl IntoElement {
    let before = Box::leak(Box::new(drawn()));
    let after = Box::leak(Box::new({
        let mut c = drawn();
        c.quick.in_use = false;
        c.pipeline.in_use = true;
        c.in_report = true;
        c
    }));
    let running = Box::leak(Box::new({
        let mut c = drawn();
        c.changed_state = ReadsCompareChangedState::Running {
            started_at: Some(1_000),
        };
        c
    }));
    let waiting = Box::leak(Box::new({
        let mut c = drawn();
        c.changed_state = ReadsCompareChangedState::WaitingForSettings;
        c.changed = None;
        c
    }));
    let failed = Box::leak(Box::new({
        let mut c = drawn();
        c.changed_state = ReadsCompareChangedState::Failed {
            message: "DESeq2 isn't installed in the analysis's R.".into(),
        };
        c.changed = None;
        c
    }));
    let ready = Box::leak(Box::new({
        let mut c = drawn();
        c.changed_state = ReadsCompareChangedState::Ready;
        c.changed = None;
        c.figure_note =
            Some("Each gene’s mean count, both ways skipped. R stopped while drawing it.".into());
        c
    }));
    let mut chosen = page(after);
    chosen.chosen = Some(Way::Pipeline);
    let mut refused = page(before);
    refused.error = Some("Wait for counting to finish before choosing the counts.");
    view()
        .child(drawing("before", page(before)))
        .child(drawing("after", chosen))
        .child(drawing("running", page(running)))
        .child(drawing("waiting", page(waiting)))
        .child(drawing("failed", page(failed)))
        .child(drawing("ready", page(ready)))
        .child(drawing("refused", refused))
}

fn config<C: Component>(height: f32) -> EngineConfig
where
    C::Props: Default,
{
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<C>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1100.0), px(height));
    config
}

fn headless<C: Component>(height: f32) -> Headless
where
    C::Props: Default,
{
    crate::quick::guided::fading_tables::start(config::<C>(height))
}

fn has(app: &Headless, query: &str) -> bool {
    app.screen().matches(query).unwrap()
}

fn all(app: &Headless, id: &str, lines: &[&str]) {
    for words in lines {
        assert!(
            has(app, &format!("id:{id} >> text:{words}")),
            "{id}: {words}"
        );
    }
}

#[test]
fn both_counts_side_by_side_in_each_state() {
    let mut app = headless::<States>(12_000.0);
    app.wait_for_within("id:before >> text:Both counts, side by side", LIMIT)
        .unwrap();
    all(
        &app,
        "before",
        &[
            HEADING,
            "Quick count",
            "Full pipeline",
            "fastp and Salmon 2.12.0",
            "Counted in 2h 41m",
            "nf-core/rnaseq 3.28.0",
            "Counted in 16h 42m",
            IN_USE,
            PER_SAMPLE,
            "Read pairs",
            "Kept, quick",
            "Aligned, full",
            "Library type, both",
            "paired, stranded (reverse)",
            PER_GENE,
            "62,754 genes in the quick count’s table and 61,228 in the full pipeline’s; 61,228 in both. The 1,526 only in the quick count are on the genome’s patches and alternative versions.",
            "Each sample’s two counts agree closely: the correlation of their logs is 0.99 in every sample.",
            DIFFER,
            "HLA-DRB1",
            "12,960",
            "In the quick count it shares its reads with its copies on alternative versions of chromosome 6.",
            "The same, on chromosome 19.",
            "Not known.",
            CHANGED,
            "Find changed genes on both tables, with the same groups and settings (KO against WT):",
            "Found both ways",
            "1,198",
            "Only the quick count",
            "Only the full pipeline",
            "1,198 found both ways; 42 only with the quick count, 37 only with the full pipeline, most near the cut-off. The fold changes of the 1,198 agree closely: a correlation of 0.99.",
            EXPECTED,
            "Two trimmers: fastp in the quick count, Trim Galore in the full pipeline.",
            "Samples left out one way only: none here.",
            NO_WINNER,
            "Saved in results/compare/: the tables.",
            REPORT_TICK,
        ],
    );
    // The quick count's card says it is in use; the other offers itself.
    assert!(has(&app, "id:before >> id:compare-use-pipeline"));
    assert!(!has(&app, "id:before >> id:compare-use-quick"));
    assert!(has(&app, "id:before >> id:compare-sample-11"));
    // Four of the genes that differ most are shown.
    assert!(has(&app, "id:before >> id:compare-differ-3"));
    assert!(!has(&app, "id:before >> text:MT-RNR2"));
    assert!(!has(&app, "id:before >> id:compare-after"));

    // After Use These Counts on the full pipeline's card.
    all(
        &app,
        "after",
        &[
            "Your samples and the steps after it now read the full pipeline’s table. They run again when you continue.",
            IN_USE,
        ],
    );
    assert!(has(&app, "id:after >> id:compare-use-quick"));
    assert!(!has(&app, "id:after >> id:compare-use-pipeline"));

    all(
        &app,
        "running",
        &[
            "Finding changed genes on both tables, with the same groups and settings · 1m 40s so far",
        ],
    );
    assert!(!has(&app, "id:running >> text:Found both ways"));
    all(&app, "waiting", &[WAITING_FOR_SETTINGS]);
    all(
        &app,
        "failed",
        &["DESeq2 isn't installed in the analysis's R.", "Try Again"],
    );
    assert!(has(&app, "id:failed >> id:compare-changed-again"));
    all(
        &app,
        "ready",
        &[
            COMPARE_CHANGED,
            "Each gene’s mean count, both ways skipped. R stopped while drawing it.",
        ],
    );
    all(
        &app,
        "refused",
        &["Wait for counting to finish before choosing the counts."],
    );
}

fn analysis(counts: &str) -> GuidedAnalysis {
    let mut analysis = GuidedAnalysis {
        figure_colours: None,
        version: 1,
        kind: GuidedKind::BulkRnaseq,
        language: GuidedLanguage::R,
        name: "KO vs WT".into(),
        inputs: vec![GuidedInput {
            role: GuidedInputRole::Counts,
            file: counts.into(),
            source: counts.into(),
            bytes: Some(1),
            sha256: String::new(),
            downloaded: None,
            sample: None,
        }],
        reads: Some(GuidedReads {
            selection: ReadsSelection {
                organism: ReadsOrganism::Human,
                samples: Vec::new(),
                sample_sheet: None,
                reference: None,
            },
            reference: None,
            tools: Vec::new(),
            counts: Some(counts.into()),
            pipeline: None,
            compare_in_report: false,
            fastq_checksum_issues: Default::default(),
            atac: None,
            counted_in: None,
            made: Vec::new(),
        }),
        imaging: None,
        qpcr: None,
        blots: None,
        geo_symbol_package: None,
        steps: Vec::new(),
        report_file: None,
        report_sha256: None,
        design: None,
    };
    analysis.add_missing_steps();
    analysis
}

fn pipeline_state(stage: PipelineStage, counted: bool) -> PipelineRunState {
    PipelineRunState {
        stage,
        started_at: Some(1),
        counts: counted.then(|| PIPELINE_COUNTS.into()),
        ..PipelineRunState::default()
    }
}

fn quick_state(stage: ReadsStage, counted: bool) -> ReadsRunState {
    ReadsRunState {
        stage,
        started_at: Some(1),
        counts: counted.then(|| READS_COUNTS.into()),
        ..ReadsRunState::default()
    }
}

#[test]
fn the_pills_say_which_table_is_in_use_and_when_the_two_are_compared() {
    use crate::quick::guided::view::pills_note;
    let note = |a: &GuidedAnalysis, g: &ReadsGuide, picked, quality| {
        pills_note(a, g, picked, quality).unwrap()
    };
    // The quick count first, as drawn.
    let quick = analysis(READS_COUNTS);
    let mut guide = ReadsGuide::default();
    assert_eq!(
        note(&quick, &guide, Way::Pipeline, false),
        "The quick count is done; its table is in use."
    );
    guide.pipeline.state = Some(pipeline_state(PipelineStage::Running, false));
    assert_eq!(
        note(&quick, &guide, Way::Pipeline, false),
        "The quick count’s table stays in use; Read quality compares the two once the pipeline is done."
    );
    guide.pipeline.state = Some(pipeline_state(PipelineStage::Done, true));
    assert_eq!(
        note(&quick, &guide, Way::Quick, true),
        "The quick count’s table is in use. Both are compared at the end of this step."
    );
    assert_eq!(
        note(&quick, &guide, Way::Pipeline, false),
        "The quick count’s table is in use."
    );

    // The full pipeline first, and Also Count the Quick Way….
    let full = analysis(PIPELINE_COUNTS);
    let mut guide = ReadsGuide::default();
    guide.pipeline.state = Some(pipeline_state(PipelineStage::Done, true));
    assert_eq!(
        note(&full, &guide, Way::Quick, false),
        "The full pipeline is done; its table is in use."
    );
    guide.state = Some(quick_state(ReadsStage::CountingSamples, false));
    assert_eq!(
        note(&full, &guide, Way::Quick, false),
        "The full pipeline’s table stays in use; Read quality compares the two once the quick count is done."
    );
    guide.state = Some(quick_state(ReadsStage::Done, true));
    assert_eq!(
        note(&full, &guide, Way::Pipeline, true),
        "The full pipeline’s table is in use. Both are compared at the end of this step."
    );
}

#[test]
fn the_rail_names_the_quick_count_beside_the_full_pipeline() {
    let mut state = quick_state(ReadsStage::CountingSamples, false);
    state.completed_samples = 4;
    state.samples = NAMES
        .iter()
        .enumerate()
        .map(|(ix, name)| sandhill_proto::ReadsSampleProgress {
            name: (*name).into(),
            stage: match ix {
                0..4 => sandhill_proto::ReadsSampleStage::Done,
                4 => sandhill_proto::ReadsSampleStage::Counting,
                _ => sandhill_proto::ReadsSampleStage::Waiting,
            },
            reads: None,
            percent_counted: None,
            library_type: None,
            message: None,
            cells: None,
        })
        .collect();
    let line = crate::quick::guided::reads::words::rail_beside(&state).unwrap();
    assert!(
        line.starts_with("Full pipeline in use · quick count: sample 5 of 12"),
        "{line}"
    );
}

#[test]
fn the_tables_copy_a_cell_under_each_column_name() {
    use crate::quick::guided::copying::whole_table;
    let mut app = headless::<States>(12_000.0);
    app.wait_for_within("id:before >> id:compare-samples", LIMIT)
        .unwrap();
    let samples = whole_table(&mut app, "id:before >> id:compare-samples");
    assert_eq!(
        samples[..2],
        [
            "Sample | Read pairs | Kept, quick | Kept, full | Counted, quick | Aligned, full | Library type, both",
            "WT_1 | 30.8 M | 96.2% | 97.8% | 93.0% | 92.0% | paired, stranded (reverse)"
        ]
    );
    let differ = whole_table(&mut app, "id:before >> id:compare-differ");
    assert_eq!(differ[0], "Gene | Quick count | Full pipeline | Why");
    assert_eq!(differ[4], "SNORD3A | 5,120 | 1,830 | Not known.");
}

#[component]
fn Narrow() -> impl IntoElement {
    let both = Box::leak(Box::new(drawn()));
    view().w(px(480.0)).child(section(page(both), &actions()))
}

#[test]
fn the_samples_table_scrolls_on_a_narrow_page() {
    let mut app = headless::<Narrow>(3000.0);
    goes_on(&mut app, "id:compare-samples");
}

#[component]
fn LongNames() -> impl IntoElement {
    let mut c = drawn();
    c.samples.truncate(2);
    for (row, name) in (c.samples.iter_mut()).zip(crate::quick::guided::whole_tables::LONG) {
        row.sample = name.into();
        row.library_pipeline = Some("ISF".into());
    }
    c.differ[4].gene_name = "ENSG00000289901.2".into();
    let both = Box::leak(Box::new(c));
    view().child(drawing("both", page(both)))
}

#[test]
fn the_tables_cut_nothing_at_any_size() {
    crate::quick::guided::whole_tables::nothing_cut(
        &["id:compare-samples", "id:compare-differ"],
        || config::<LongNames>(3000.0),
    );
}
