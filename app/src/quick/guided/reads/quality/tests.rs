//! Read quality in each drawn state, for either way: the quick count's
//! (two figures) and the full pipeline's (four figures, the genome
//! measures), drawn without a window from the background program's
//! measurements.

use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{
    GuidedOutcome, ReadsQuality, ReadsQualityCheck, ReadsQualityCheckKind, ReadsQualitySample,
    ReadsRoute,
};

use super::{QualityActions, QualityPage, body, footer};
use crate::quick::guided::fading_tables::goes_on;

const LIMIT: Duration = Duration::from_secs(10);

const NAMES: [&str; 12] = [
    "WT_1", "WT_2", "WT_3", "WT_4", "WT_5", "WT_6", "KO_1", "KO_2", "KO_3", "KO_4", "KO_5", "KO_6",
];

fn actions() -> QualityActions {
    QualityActions {
        way: Rc::new(|_| {}),
        open_report: Rc::new(|| {}),
        also_run: Rc::new(|| {}),
        also_count: Rc::new(|| {}),
        leave_out: Rc::new(|_| {}),
        next: Rc::new(|| {}),
    }
}

fn check(kind: ReadsQualityCheckKind, sample: Option<&str>, text: &str) -> ReadsQualityCheck {
    ReadsQualityCheck {
        kind,
        outcome: if sample.is_some() {
            GuidedOutcome::Warning
        } else {
            GuidedOutcome::Pass
        },
        sample: sample.map(str::to_owned),
        text: text.into(),
    }
}

/// The drawings' study, measured by the full pipeline: KO_3 has 23.8% of
/// its reads on ribosomal RNA genes.
fn pipeline_quality() -> ReadsQuality {
    let samples = NAMES
        .iter()
        .enumerate()
        .map(|(ix, name)| ReadsQualitySample {
            sample: (*name).into(),
            paired: true,
            reads: Some(30_800_000 + ix as u64 * 100_000),
            percent_kept: Some(97.8),
            percent_aligned: Some(if *name == "KO_3" { 84.0 } else { 92.0 }),
            library_type: Some("ISR".into()),
            library_type_label: Some("paired-end, stranded (reverse)".into()),
            library_type_confirmed: Some(true),
            percent_duplicated: Some(47.0),
            percent_ribosomal: Some(if *name == "KO_3" { 23.8 } else { 2.0 }),
            percent_mitochondrial: Some(4.1),
            percent_exonic: Some(87.0),
            percent_intronic: Some(9.0),
            percent_intergenic: Some(4.0),
            ..Default::default()
        })
        .collect();
    ReadsQuality {
        route: ReadsRoute::Pipeline,
        summary: "30.8 to 31.9 million read pairs per sample; 84% to 92% uniquely aligned; all paired-end, stranded (reverse).".into(),
        samples,
        median_reads: Some(30_800_000.0),
        median_percent_counted: Some(92.0),
        warning_count: 1,
        checks: vec![
            check(
                ReadsQualityCheckKind::Aligned,
                None,
                "Uniquely aligned: 84% to 92%, at least 70% in every sample.",
            ),
            check(
                ReadsQualityCheckKind::LibraryType,
                None,
                "Library type: paired-end, stranded (reverse), the same in every sample; RSeQC agrees with nf-core's guess.",
            ),
            check(
                ReadsQualityCheckKind::Intergenic,
                None,
                "Between genes: 4% to 6% of the reads, under one in five in every sample.",
            ),
            check(
                ReadsQualityCheckKind::Ribosomal,
                Some("KO_3"),
                "KO_3: 23.8% of its reads are on ribosomal RNA genes, above 20%. The depletion or poly-A selection didn't work well for this sample.",
            ),
        ],
        table: "results/pipeline/read_quality.tsv".into(),
        figures: Vec::new(),
        figure_notes: Vec::new(),
        multiqc_report: Some(sandhill_proto::PIPELINE_MULTIQC.into()),
    }
}

/// The same study counted the quick way.
fn quick_quality() -> ReadsQuality {
    let mut q = pipeline_quality();
    q.route = ReadsRoute::Quick;
    q.summary =
        "12 samples, 28 to 34 million read pairs each; 85% to 94% counted; all paired-end, stranded (reverse).".into();
    for s in &mut q.samples {
        s.percent_counted = Some(93.0);
        s.percent_aligned = None;
        s.percent_exonic = None;
        s.percent_intronic = None;
        s.percent_intergenic = None;
        s.library_type_confirmed = None;
    }
    q.median_percent_counted = Some(93.0);
    q.checks = vec![check(
        ReadsQualityCheckKind::Counted,
        None,
        "Share counted: 85% to 94%, above 70% in every sample.",
    )];
    q.warning_count = 0;
    q.multiqc_report = Some("results/reads/multiqc_report.html".into());
    q
}

fn drawn(id: &str, page: QualityPage, counted: bool) -> View {
    view()
        .w(px(1000.0))
        .test_id(id)
        .child(body(page, &actions()))
        .child(footer(counted, &actions()))
}

fn page<'a>(route: ReadsRoute, quality: Option<&'a ReadsQuality>) -> QualityPage<'a> {
    QualityPage {
        library_samples: Default::default(),
        route,
        quality,
        figures: Vec::new(),
        pills: None,
        also_run: false,
        also_count: false,
        compare: None,
        leave_out: None,
        left_out: Vec::new(),
        wide: false,
        experiments: Vec::new(),
        run_samples: None,
    }
}

#[component]
fn States() -> impl IntoElement {
    let full = Box::leak(Box::new(pipeline_quality()));
    let quick = Box::leak(Box::new(quick_quality()));
    let mut also = page(ReadsRoute::Quick, Some(quick));
    also.also_run = true;
    let mut both = page(ReadsRoute::Pipeline, Some(full));
    both.pills = Some(Some(
        "The quick count’s table is in use. Both are compared at the end of this step.".into(),
    ));
    let mut left = page(ReadsRoute::Pipeline, Some(full));
    left.left_out = vec!["KO_3".into()];
    let mut also_count = page(ReadsRoute::Pipeline, Some(full));
    also_count.also_count = true;
    view()
        .child(drawn("full", page(ReadsRoute::Pipeline, Some(full)), true))
        .child(drawn("quick", page(ReadsRoute::Quick, Some(quick)), true))
        .child(drawn("also", also, true))
        .child(drawn("waiting", page(ReadsRoute::Pipeline, None), false))
        .child(drawn("waiting-quick", page(ReadsRoute::Quick, None), false))
        .child(drawn("both", both, true))
        .child(drawn("left", left, true))
        .child(drawn("also-count", also_count, true))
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
fn read_quality_for_both_ways() {
    let mut app = headless::<States>(9000.0);
    app.wait_for_within("id:full >> text:Read quality", LIMIT)
        .unwrap();
    all(
        &app,
        "full",
        &[
            "How each sample’s reads were trimmed, aligned and counted, from the measurements nf-core’s tools made.",
            "30.8 to 31.9 million read pairs per sample; 84% to 92% uniquely aligned; all paired-end, stranded (reverse).",
            "Samples",
            "Median read pairs",
            "30.8 M",
            "Median aligned",
            "92%",
            "Warning",
            "Uniquely aligned: 84% to 92%, at least 70% in every sample.",
            "Library type: paired-end, stranded (reverse), the same in every sample; RSeQC agrees with nf-core’s guess.",
            "Between genes: 4% to 6% of the reads, under one in five in every sample.",
            "KO_3: 23.8% of its reads are on ribosomal RNA genes, above 20%. The depletion or poly-A selection didn’t work well for this sample.",
            "Leave Out a Sample…",
            "What to look at",
            "The share uniquely aligned, usually at least 70% for a good library on the right organism (under 50% is a warning, and under 30% the step asks whether the organism is right); reads per sample, where under a third of the median is a warning; the library type, the same in every sample; ribosomal RNA, where above 20% means the depletion or poly-A selection didn’t work well; reads between genes, where more than one in five suggests DNA in the RNA; coverage along genes, even from one end to the other in a good library. A high duplicated share is normal in RNA-seq for highly expressed genes, and never a warning by itself.",
            "Aligned",
            "Exons",
            "Introns",
            "Between genes",
            "23.8%",
            "87%",
            "Open the Full Report",
            "nf-core’s MultiQC page, with every figure the pipeline’s tools made, in the Viewer.",
            "Ready to continue",
        ],
    );
    assert!(has(&app, "id:full >> id:quality-table"));
    assert!(!has(&app, "id:full >> id:quality-also-run"));
    assert!(!has(
        &app,
        "id:full >> text:This way counts without aligning the reads, so there are no alignments to open in a genome browser."
    ));
    all(
        &app,
        "quick",
        &[
            "How each sample’s reads were trimmed and counted, from fastp’s and Salmon’s own measurements.",
            "Median counted",
            "Counted",
            "Library type",
            "paired-end, stranded (reverse)",
            "The share counted, usually above 70% for a good library on the right organism; reads per sample, where under a third of the median is a warning; the library type, the same in every sample; ribosomal RNA, where above 20% means the depletion or poly-A selection didn’t work well. A high duplicated share is normal in RNA-seq for highly expressed genes, and never a warning by itself.",
            "MultiQC’s page, with every figure fastp and Salmon made, in the Viewer.",
            "This way counts without aligning the reads, so there are no alignments to open in a genome browser.",
        ],
    );
    assert!(!has(&app, "id:quick >> text:Exons"));
    assert!(!has(&app, "id:quick >> id:quality-also-run"));
    // After a quick count on a server: Also Run the Full Pipeline….
    assert!(has(
        &app,
        "id:also >> id:quality-also-run >> text:Also Run the Full Pipeline…"
    ));
    all(
        &app,
        "waiting",
        &[
            "Read quality shows once the reads are counted.",
            "What this step makes",
            "Read pairs per sample",
            "Compare the size of each library and how much of it aligned.",
            "Reads on ribosomal RNA genes",
            "Where the reads fall",
            "Reads in exons, in introns and between genes: many between genes suggests DNA in the RNA.",
            "Coverage along genes",
            "See whether reads cover genes evenly from one end to the other.",
            "Read each sample’s reads, trimming, alignment and where its reads fall.",
            "Finish the earlier steps first.",
        ],
    );
    all(
        &app,
        "waiting-quick",
        &[
            "Compare the size of each library and how much of it was counted.",
            "Read each sample’s reads, trimming, counting and library type.",
        ],
    );
    assert!(!has(&app, "id:waiting-quick >> text:Where the reads fall"));
    assert!(has(&app, "id:both >> id:counts-pills"));
    all(
        &app,
        "both",
        &["The quick count’s table is in use. Both are compared at the end of this step."],
    );
    // The full pipeline's counts in use: Also Count the Quick Way….
    all(
        &app,
        "also-count",
        &[
            "The same reads can also be counted the quick way, in a few hours, to compare the two.",
            "Also Count the Quick Way…",
        ],
    );
    assert!(has(&app, "id:also-count >> id:quality-also-count"));
    assert!(!has(&app, "id:full >> id:quality-also-count"));
    // A sample already left out gets no Leave Out a Sample….
    assert!(!has(&app, "id:left >> text:Leave Out a Sample…"));
}

#[test]
fn the_table_copies_a_cell_under_each_column_name() {
    let mut app = headless::<States>(9000.0);
    app.wait_for_within("id:full >> id:quality-table", LIMIT)
        .unwrap();
    let quality =
        crate::quick::guided::copying::whole_table(&mut app, "id:full >> id:quality-table");
    assert_eq!(quality.len(), 1 + 12);
    assert_eq!(
        quality[..2],
        [
            "Sample | Read pairs | Kept | Aligned | Duplicated | Ribosomal RNA | Mitochondrial | Exons | Introns | Between genes",
            "WT_1 | 30.8 M | 97.8% | 92% | 47% | 2.0% | 4.1% | 87% | 9% | 4%"
        ]
    );
}

#[component]
fn Narrow() -> impl IntoElement {
    let quick = Box::leak(Box::new(quick_quality()));
    view()
        .w(px(480.0))
        .child(body(page(ReadsRoute::Quick, Some(quick)), &actions()))
}

#[test]
fn the_table_scrolls_on_a_narrow_page() {
    let mut app = headless::<Narrow>(3000.0);
    goes_on(&mut app, "id:quality-table");
}

/// Both ways and a single-cell count, with long names.
#[component]
fn LongNames() -> impl IntoElement {
    use crate::quick::guided::whole_tables::LONG;
    let named = |mut quality: ReadsQuality| -> &'static ReadsQuality {
        quality.samples.truncate(2);
        for (row, name) in quality.samples.iter_mut().zip(LONG) {
            row.sample = name.into();
            row.percent_ribosomal = Some(100.0);
        }
        Box::leak(Box::new(quality))
    };
    let mut cells = quick_quality();
    cells.route = ReadsRoute::SingleCell;
    for row in &mut cells.samples {
        row.cells = Some(crate::quick::guided::reads::tests::cell_metrics());
    }
    let mut full = page(ReadsRoute::Pipeline, Some(named(pipeline_quality())));
    full.experiments = vec![(
        "LNCaP shTP53 with R1881 for 24 hours".into(),
        LONG.map(str::to_string).to_vec(),
    )];
    view()
        .child(drawn("full", full, true))
        .child(drawn(
            "quick",
            page(ReadsRoute::Quick, Some(named(quick_quality()))),
            true,
        ))
        .child(drawn(
            "cells",
            page(ReadsRoute::SingleCell, Some(named(cells))),
            true,
        ))
}

#[test]
fn the_table_cuts_nothing_at_any_size() {
    crate::quick::guided::whole_tables::nothing_cut(
        &["full", "quick", "cells"].map(|id| format!("id:{id} >> id:quality-table")),
        || config::<LongNames>(4000.0),
    );
}
