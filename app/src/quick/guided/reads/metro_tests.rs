//! The metro map's places, route and words (`docs/design/metro-map-plan.md`,
//! phase 1).

use sandhill_proto::{
    PipelineMap, PipelineStation, PipelineStationRoute as Route, PipelineStationState as State,
    ReadsFailure, ReadsFailureKind, ReadsRunState, ReadsSampleProgress, ReadsSampleStage,
    ReadsStage,
};

use super::*;

/// The default route's stations, stopped at or passed, as the daemon's
/// table has them (no sample with lanes: cat FASTQ is passed).
const ROUTE: &[(&str, bool)] = &[
    ("fastq_in", true),
    ("cat_fastq", false),
    ("fastqc_raw", true),
    ("umi_tools_extract", false),
    ("trimgalore", true),
    ("fastqc_trimmed", false),
    ("bbsplit", false),
    ("ribodetector", false),
    ("fastqc_filtered", false),
    ("infer_strandedness", true),
    ("star", true),
    ("umi_tools_dedup", false),
    ("salmon_quant", true),
    ("tximport_ga", true),
    ("summarized_exp_ga", true),
    ("picard", true),
    ("bedtools", true),
    ("bedgraph", true),
    ("stringtie", true),
    ("rseqc", true),
    ("preseq", false),
    ("qualimap", true),
    ("dupradar", true),
    ("featurecounts", true),
    ("deseq2_pca", true),
    ("kraken2", false),
    ("multiqc_final", true),
    ("report_final", true),
];

/// A run's map with these stations' states; the others of the route
/// waiting, or passed and not in this run (8 samples).
pub(crate) fn map(states: &[(&str, State, u32, u32)]) -> PipelineMap {
    PipelineMap {
        method: None,
        more_lines: Vec::new(),
        pipeline: "nf-core/rnaseq".into(),
        release: "3.28.0".into(),
        commit: RNASEQ.commit.clone(),
        line: "star_salmon".into(),
        stations: ROUTE
            .iter()
            .map(|(id, stop)| {
                let (state, done, total) = states
                    .iter()
                    .find(|(s, ..)| s == id)
                    .map(|(_, st, d, t)| (*st, *d, *t))
                    .unwrap_or((
                        if *stop {
                            State::Waiting
                        } else {
                            State::NotInRun
                        },
                        0,
                        8,
                    ));
                PipelineStation {
                    id: (*id).into(),
                    route: if *stop { Route::Stop } else { Route::Pass },
                    state,
                    done,
                    total,
                    running: u32::from(state == State::Running),
                    reused: if state == State::Reused { done } else { 0 },
                    failed: if state == State::Failed {
                        vec!["A".into()]
                    } else {
                        Vec::new()
                    },
                    retrying: false,
                }
            })
            .collect(),
        unplaced: Vec::new(),
    }
}

#[test]
fn the_app_carries_the_daemons_map_file_of_the_pinned_commit() {
    let pin: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../crates/daemon/assets/quick/nf-core-rnaseq.json"
    ))
    .unwrap();
    assert_eq!(RNASEQ.commit, pin["commit"].as_str().unwrap());
    assert_eq!(RNASEQ.sections.len(), 5);
    assert_eq!(RNASEQ.stations.len(), 43);
    assert_eq!(RNASEQ.stretches.len(), 164);
    // Every station the route names is on the map.
    for (id, _) in ROUTE {
        assert!(RNASEQ.stations.iter().any(|s| s.id == *id), "{id}");
    }
}

#[test]
fn a_map_of_another_commit_or_pipeline_is_not_drawn() {
    let mut other = map(&[]);
    other.commit = "0".repeat(40);
    assert!(MapRun::pipeline(&other, true).is_none());
    let mut atac = map(&[]);
    atac.pipeline = "nf-core/atacseq".into();
    assert!(MapRun::pipeline(&atac, true).is_none());
    let run = MapRun::pipeline(&map(&[]), true).unwrap();
    assert_eq!(run.caption, "nf-core/rnaseq 3.28.0 · STAR and Salmon");
}

#[test]
fn a_line_runs_from_the_stop_before_through_the_stations_passed() {
    let run = MapRun::pipeline(&map(&[]), true).unwrap();
    let line = run.lines[0].clone();
    let star = run.stretches_on(&line, "star");
    assert_eq!(star.first().unwrap().start, "infer_strandedness");
    assert_eq!(star.last().unwrap().end, "star");
    let trim = run.stretches_on(&line, "trimgalore");
    assert_eq!(trim.first().unwrap().start, "fastqc_raw");
    assert!(trim.iter().any(|s| s.start == "umi_tools_extract"));
    let strand = run.stretches_on(&line, "infer_strandedness");
    assert_eq!(strand.first().unwrap().start, "trimgalore");
    assert!(strand.iter().any(|s| s.end == "ribodetector"));
    // The first stop has no stretch in.
    assert!(run.stretches_on(&line, "fastq_in").is_empty());
}

#[test]
fn the_legend_names_reused_and_failed_only_when_the_run_has_them() {
    let plain = MapRun::pipeline(&map(&[("star", State::Running, 5, 8)]), true).unwrap();
    let said: Vec<&str> = legend(&plain).iter().map(|(_, w)| *w).collect();
    assert_eq!(said, ["Done", "Running", "Waiting", "Not in this run"]);
    let both = MapRun::pipeline(
        &map(&[
            ("fastqc_raw", State::Reused, 8, 8),
            ("star", State::Failed, 5, 8),
        ]),
        false,
    )
    .unwrap();
    let said: Vec<&str> = legend(&both).iter().map(|(_, w)| *w).collect();
    assert_eq!(
        said,
        [
            "Done",
            "Running",
            "Waiting",
            "Reused",
            "Failed",
            "Not in this run"
        ]
    );
}

#[test]
fn names_are_placed_failed_first_and_waiting_last() {
    assert!(name_rank(State::Failed) < name_rank(State::Running));
    assert!(name_rank(State::Running) < name_rank(State::PartDone));
    assert!(name_rank(State::PartDone) < name_rank(State::Done));
    assert!(name_rank(State::Done) < name_rank(State::Waiting));
}

fn quick_state(stages: &[ReadsSampleStage], stage: ReadsStage) -> ReadsRunState {
    ReadsRunState {
        stage,
        samples: stages
            .iter()
            .enumerate()
            .map(|(i, s)| ReadsSampleProgress {
                name: format!("s{i}"),
                stage: *s,
                reads: None,
                percent_counted: None,
                library_type: None,
                message: None,
                cells: None,
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn the_quick_counts_map_follows_its_samples_and_study() {
    use ReadsSampleStage::*;
    let state = quick_state(
        &[Done, Done, Counting, Trimming, Waiting],
        ReadsStage::CountingSamples,
    );
    let run = quick(&state);
    let at = |id: &str| run.stations.iter().find(|s| s.id == id).unwrap().clone();
    assert_eq!((at("fastp").state, at("fastp").done), (State::Running, 3));
    assert_eq!((at("salmon").state, at("salmon").done), (State::Running, 2));
    assert_eq!(at("tximport").state, State::Waiting);
    assert!(run.running);
    let added = quick(&quick_state(&[Done, Done], ReadsStage::MakingReport));
    let at = |id: &str| added.stations.iter().find(|s| s.id == id).unwrap().clone();
    assert_eq!(at("salmon").state, State::Done);
    assert_eq!(at("tximport").state, State::Done);
    assert_eq!(at("multiqc").state, State::Running);
    assert_eq!(at("report").state, State::Waiting);
}

#[test]
fn a_quick_count_failure_marks_its_station() {
    use ReadsSampleStage::*;
    let mut state = quick_state(&[Done, Failed], ReadsStage::Failed);
    state.failures = vec![ReadsFailure {
        kind: ReadsFailureKind::DamagedFastq,
        sample: Some("s1".into()),
        file: None,
        message: String::new(),
        advice: String::new(),
        actions: Vec::new(),
    }];
    let run = quick(&state);
    let fastp = run.stations.iter().find(|s| s.id == "fastp").unwrap();
    assert_eq!(
        (fastp.state, fastp.failed.clone()),
        (State::Failed, vec!["s1".to_owned()])
    );
    assert!(!run.running);
    state.failures[0].kind = ReadsFailureKind::LowMapping;
    let run = quick(&state);
    assert_eq!(
        run.stations
            .iter()
            .find(|s| s.id == "salmon")
            .unwrap()
            .state,
        State::Failed
    );
}

// ---- The sections' titles on screen ------------------------------------------

/// The room the title test's page gives its map, in points (its bits).
static WIDTH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// The section titles' widths, as the page measured them.
static WIDTHS: std::sync::Mutex<Vec<(String, f32)>> = std::sync::Mutex::new(Vec::new());

/// The page's map at `width` points of room: the Post-processing title
/// ends inside the map, whatever the width (it ran past the right edge at
/// 1,512 points, phase 2's pictures).
fn titles_fit_at(width: f32) {
    use std::sync::{Arc, Mutex};

    use nsh_core::MountItem;
    use nsh_core::canvas::CanvasOp;
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;

    #[component]
    fn Page() -> impl IntoElement {
        let width = f32::from_bits(WIDTH.load(std::sync::atomic::Ordering::SeqCst));
        // The titles' widths, measured here, where the text is measured.
        let font = format!("600 {}px -apple-system", look::small());
        *WIDTHS.lock().unwrap() = RNASEQ
            .sections
            .iter()
            .map(|sec| {
                (
                    sec.label.clone(),
                    nsh_core::element::measure_text(&font, &sec.label).0,
                )
            })
            .collect();
        let run = MapRun::pipeline(&map(&[("star", State::Running, 5, 8)]), false).unwrap();
        view().w(px(width)).child(section(run, None))
    }

    WIDTH.store(width.to_bits(), std::sync::atomic::Ordering::SeqCst);
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<Page>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(width + 20.0), px(900.0));
    let mut app = Headless::start(config).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    app.observe(move |_, batch| {
        for item in &batch.items {
            if let MountItem::Canvas { drawing, .. } = item {
                let mut size = 0.0;
                for op in &drawing.ops {
                    match op {
                        CanvasOp::Font(font) => size = font.size.0,
                        CanvasOp::FillText { text, x, .. } => {
                            record
                                .lock()
                                .unwrap()
                                .push((text.to_string(), x.get(|_| 0.0), size));
                        }
                        _ => {}
                    }
                }
            }
        }
    });
    app.wait_for_within("id:pipeline-map", std::time::Duration::from_secs(10))
        .unwrap();
    app.wait_until("the map drawn", std::time::Duration::from_secs(10), |_| {
        seen.lock()
            .unwrap()
            .iter()
            .any(|(t, ..)| t == "Post-processing")
    })
    .unwrap();
    let (_, map_width, _) = RNASEQ.fit(f64::from(width));
    for sec in &RNASEQ.sections {
        let x = seen
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|(t, ..)| *t == sec.label)
            .map(|(_, x, _)| *x)
            .unwrap_or_else(|| panic!("{} not drawn", sec.label));
        let wide = WIDTHS
            .lock()
            .unwrap()
            .iter()
            .find(|(t, _)| *t == sec.label)
            .map(|(_, w)| *w)
            .expect("measured");
        let end = x + wide;
        assert!(
            f64::from(end) <= map_width - PAD + 0.5,
            "{} ends at {end} in a map {map_width} wide at {width}",
            sec.label
        );
    }
}

#[test]
fn the_sections_titles_end_inside_the_map_at_the_pages_widths() {
    // The 1,512-point window's column (1,100, the widest), and narrower.
    for width in [1100.0, 860.0, 700.0] {
        titles_fit_at(width);
    }
}

// ---- The Bulk ATAC-seq map (phase 3) ---------------------------------------------

/// The default ATAC run's stations on its two lines, as the daemon's table
/// has them (Preseq passed).
const ATAC_ROUTE: &[(&str, bool)] = &[
    ("fastq_in", true),
    ("fastqc", true),
    ("trimgalore", true),
    ("bwa", true),
    ("picard", true),
    ("filtering", true),
    ("merge_groups", true),
    ("picard_metrics", true),
    ("preseq", false),
    ("bigwig", true),
    ("deeptools", true),
    ("macs3", true),
    ("homer", true),
    ("ataqv", true),
    ("consensus", true),
    ("featurecounts", true),
    ("deseq2", true),
    ("igv", true),
    ("multiqc", true),
    ("report_final", true),
];

/// An ATAC run's map with these stations' states, the others waiting.
pub(crate) fn atac_map(states: &[(&str, State, u32, u32)]) -> PipelineMap {
    PipelineMap {
        method: None,
        more_lines: vec!["groups".into()],
        pipeline: "nf-core/atacseq".into(),
        release: "2.2.0dev".into(),
        commit: ATACSEQ.commit.clone(),
        line: "samples".into(),
        stations: ATAC_ROUTE
            .iter()
            .map(|(id, stop)| {
                let (state, done, total) = states
                    .iter()
                    .find(|(s, ..)| s == id)
                    .map(|(_, st, d, t)| (*st, *d, *t))
                    .unwrap_or((
                        if *stop {
                            State::Waiting
                        } else {
                            State::NotInRun
                        },
                        0,
                        6,
                    ));
                PipelineStation {
                    id: (*id).into(),
                    route: if *stop { Route::Stop } else { Route::Pass },
                    state,
                    done,
                    total,
                    running: u32::from(state == State::Running),
                    reused: 0,
                    failed: Vec::new(),
                    retrying: false,
                }
            })
            .collect(),
        unplaced: Vec::new(),
    }
}

#[test]
fn the_app_carries_the_daemons_atac_map_of_the_pinned_commit() {
    let pin: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../crates/daemon/assets/quick/nf-core-atacseq.json"
    ))
    .unwrap();
    assert_eq!(ATACSEQ.commit, pin["commit"].as_str().unwrap());
    let run = MapRun::pipeline(&atac_map(&[]), true).expect("an ATAC run's map is drawn");
    assert!(std::ptr::eq(run.data, &*ATACSEQ));
    assert_eq!(
        run.caption,
        "nf-core/atacseq 2.2.0dev · BWA and MACS3, narrow peaks"
    );
    assert_eq!(run.lines, ["samples", "groups"]);
}

#[test]
fn an_atac_run_draws_its_groups_line_beside_the_samples() {
    let run = MapRun::pipeline(&atac_map(&[]), true).unwrap();
    // The groups' line runs from Filtering into Merge replicates, then into
    // the groups' tracks, peaks and shared regions.
    for id in ["merge_groups", "bigwig", "macs3", "homer", "consensus"] {
        assert!(
            !run.stretches_on("groups", id).is_empty(),
            "groups into {id}"
        );
    }
    assert!(run.stretches_on("samples", "merge_groups").is_empty());
    assert!(!run.stretches_on("samples", "picard_metrics").is_empty());
    // A run without merged groups draws the samples' line alone.
    let mut one = atac_map(&[]);
    one.more_lines.clear();
    let run = MapRun::pipeline(&one, true).unwrap();
    assert!(run.stretches_on("groups", "macs3").is_empty() || run.lines == ["samples"]);
    assert_eq!(run.lines, ["samples"]);
}

// ---- The ChIP-seq map (phase 4) ---------------------------------------------------

/// A ChIP-seq run's stations with Sandhill's settings, as the daemon's
/// table has them (Preseq passed; both lines stop from FastQC to the
/// cross-correlation, the samples' alone after).
const CHIP_ROUTE: &[(&str, bool)] = &[
    ("fastq_in", true),
    ("fastqc", true),
    ("trimgalore", true),
    ("bwa", true),
    ("picard", true),
    ("filtering", true),
    ("picard_metrics", true),
    ("preseq", false),
    ("bigwig", true),
    ("deeptools", true),
    ("crosscorrelation", true),
    ("macs3", true),
    ("homer", true),
    ("consensus", true),
    ("featurecounts", true),
    ("deseq2", true),
    ("igv", true),
    ("multiqc", true),
    ("report_final", true),
];

/// A ChIP-seq run's map with these stations' states, the others waiting.
pub(crate) fn chip_map(states: &[(&str, State, u32, u32)]) -> PipelineMap {
    let mut map = atac_map(states);
    map.pipeline = "nf-core/chipseq".into();
    map.commit = CHIPSEQ.commit.clone();
    map.more_lines = vec!["controls".into()];
    map.stations = CHIP_ROUTE
        .iter()
        .map(|(id, stop)| {
            let (state, done, total) = states
                .iter()
                .find(|(s, ..)| s == id)
                .map(|(_, st, d, t)| (*st, *d, *t))
                .unwrap_or((
                    if *stop {
                        State::Waiting
                    } else {
                        State::NotInRun
                    },
                    0,
                    6,
                ));
            PipelineStation {
                id: (*id).into(),
                route: if *stop { Route::Stop } else { Route::Pass },
                state,
                done,
                total,
                running: u32::from(state == State::Running),
                reused: 0,
                failed: Vec::new(),
                retrying: false,
            }
        })
        .collect();
    map
}

#[test]
fn the_app_carries_the_daemons_chip_map_of_the_pinned_commit() {
    let pin: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../crates/daemon/assets/quick/nf-core-chipseq.json"
    ))
    .unwrap();
    assert_eq!(CHIPSEQ.commit, pin["commit"].as_str().unwrap());
    let run = MapRun::pipeline(&chip_map(&[]), true).expect("a ChIP-seq run's map is drawn");
    assert!(std::ptr::eq(run.data, &*CHIPSEQ));
    // The legend line names the controls' line.
    assert_eq!(
        run.caption,
        "nf-core/chipseq 2.2.0dev · BWA and MACS3 · controls in blue"
    );
    assert_eq!(run.lines, ["samples", "controls"]);
}

#[test]
fn a_chip_run_draws_its_controls_line_as_far_as_macs3() {
    let run = MapRun::pipeline(&chip_map(&[]), true).unwrap();
    for id in [
        "fastqc",
        "bwa",
        "picard",
        "filtering",
        "picard_metrics",
        "bigwig",
        "crosscorrelation",
        "macs3",
    ] {
        assert!(
            !run.stretches_on("controls", id).is_empty(),
            "controls into {id}"
        );
        assert!(
            !run.stretches_on("samples", id).is_empty(),
            "samples into {id}"
        );
    }
    // After MACS3 the samples' line goes on alone.
    for id in ["homer", "consensus", "featurecounts", "deseq2", "igv"] {
        assert!(run.stretches_on("controls", id).is_empty(), "{id}");
        assert!(!run.stretches_on("samples", id).is_empty(), "{id}");
    }
}

/// The CUT&RUN and CUT&Tag route as the daemon's table has it for the
/// CUT&Tag tutorial's sheet (two samples, two IgG, *E. coli* named): SEACR
/// stops, MACS2 and the heat maps are passed; the controls' duplicates
/// removed.
const CUT_ROUTE: &[(&str, bool)] = &[
    ("fastq_in", true),
    ("cat_fastq", false),
    ("fastqc", false),
    ("trimgalore", true),
    ("bowtie2", true),
    ("spikein", true),
    ("filtering", true),
    ("preseq", true),
    ("picard", true),
    ("dedup", true),
    ("bigwig", true),
    ("deeptools", true),
    ("correlation", true),
    ("seacr", true),
    ("macs2", false),
    ("peak_checks", true),
    ("fraglen", true),
    ("consensus", true),
    ("heatmaps", false),
    ("igv", true),
    ("multiqc", true),
    ("report_final", true),
];

/// A CUT&Tag run's map with these stations' states, the others waiting.
pub(crate) fn cut_map(states: &[(&str, State, u32, u32)]) -> PipelineMap {
    let mut map = chip_map(states);
    map.pipeline = "nf-core/cutandrun".into();
    map.release = "3.3.0dev".into();
    map.commit = CUTANDRUN.commit.clone();
    map.method = Some(sandhill_proto::ChipMethod::CutTag);
    map.stations = CUT_ROUTE
        .iter()
        .map(|(id, stop)| {
            let (state, done, total) = states
                .iter()
                .find(|(s, ..)| s == id)
                .map(|(_, st, d, t)| (*st, *d, *t))
                .unwrap_or((
                    if *stop {
                        State::Waiting
                    } else {
                        State::NotInRun
                    },
                    0,
                    4,
                ));
            PipelineStation {
                id: (*id).into(),
                route: if *stop { Route::Stop } else { Route::Pass },
                state,
                done,
                total,
                running: u32::from(state == State::Running),
                reused: 0,
                failed: Vec::new(),
                retrying: false,
            }
        })
        .collect();
    map
}

/// The same map with input DNA as the controls: MACS2 stops, SEACR passed.
fn with_macs2(mut map: PipelineMap) -> PipelineMap {
    for st in &mut map.stations {
        match st.id.as_str() {
            "seacr" => (st.route, st.state) = (Route::Pass, State::NotInRun),
            "macs2" => (st.route, st.state) = (Route::Stop, State::Waiting),
            _ => {}
        }
    }
    map
}

#[test]
fn the_app_carries_the_daemons_cut_map_of_the_pinned_commit() {
    let pin: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../crates/daemon/assets/quick/nf-core-cutandrun.json"
    ))
    .unwrap();
    assert_eq!(CUTANDRUN.commit, pin["commit"].as_str().unwrap());
    let run = MapRun::pipeline(&cut_map(&[]), true).expect("a CUT&Tag run's map is drawn");
    assert!(std::ptr::eq(run.data, &*CUTANDRUN));
    assert_eq!(run.lines, ["samples", "controls"]);
    // nf-core runs CUT&RUN and CUT&Tag alike: the legend line names the
    // method, the peak finder and what the blue line's controls are.
    assert_eq!(
        run.caption,
        "nf-core/cutandrun 3.3.0dev · CUT&Tag · Bowtie2 and SEACR · IgG in blue"
    );
    let mut cut_run = with_macs2(cut_map(&[]));
    cut_run.method = Some(sandhill_proto::ChipMethod::CutRun);
    assert_eq!(
        MapRun::pipeline(&cut_run, true).unwrap().caption,
        "nf-core/cutandrun 3.3.0dev · CUT&RUN · Bowtie2 and MACS2 · input DNA in blue"
    );
    let mut alone = cut_map(&[]);
    alone.more_lines.clear();
    alone.method = None;
    assert_eq!(
        MapRun::pipeline(&alone, true).unwrap().caption,
        "nf-core/cutandrun 3.3.0dev · Bowtie2 and SEACR · no control"
    );
}

#[test]
fn a_cut_run_draws_its_controls_line_as_far_as_its_peak_finder() {
    let run = MapRun::pipeline(&cut_map(&[]), true).unwrap();
    for id in [
        "trimgalore",
        "bowtie2",
        "spikein",
        "filtering",
        "preseq",
        "picard",
        "dedup",
        "bigwig",
        "deeptools",
        "seacr",
    ] {
        assert!(
            !run.stretches_on("controls", id).is_empty(),
            "controls into {id}"
        );
        assert!(
            !run.stretches_on("samples", id).is_empty(),
            "samples into {id}"
        );
    }
    for id in ["peak_checks", "fraglen", "consensus", "igv", "multiqc"] {
        assert!(run.stretches_on("controls", id).is_empty(), "{id}");
        assert!(!run.stretches_on("samples", id).is_empty(), "{id}");
    }
    // Against input DNA the controls' line runs on, past SEACR, to MACS2.
    let macs2 = MapRun::pipeline(&with_macs2(cut_map(&[])), true).unwrap();
    let into = macs2.stretches_on("controls", "macs2");
    assert_eq!(
        (into.first().map(|s| s.start.as_str()), into.len()),
        (Some("correlation"), 2)
    );
}

// ---- A working station, still (Q1295), green (2026-12-18) ---------------------

/// What the map drawn for `run` strokes, as the canvas's drawing ops say:
/// whether it drew a ring in the running green at 40%, 2 points wide, and
/// whether anything at all was stroked or filled in the cyan `busy`, or
/// with a dash.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Drawn {
    map: bool,
    green_ring: bool,
    cyan: bool,
    dashed_station: bool,
}

fn drawn(run: MapRun) -> Drawn {
    use std::sync::{Arc, Mutex};

    use nsh_core::MountItem;
    use nsh_core::canvas::{CanvasOp, Num, Paint};
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;

    static RUN: Mutex<Option<MapRun>> = Mutex::new(None);
    static SERIAL: Mutex<()> = Mutex::new(());

    #[component]
    fn Page() -> impl IntoElement {
        let run = RUN.lock().unwrap().take().expect("a run");
        view().w(px(1100.0)).child(section(run, None))
    }

    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    *RUN.lock().unwrap() = Some(run);
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<Page>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1120.0), px(900.0));
    let mut app = Headless::start(config).unwrap();
    let rgb_of = |c: Hsla| {
        let c = c.to_rgb();
        [
            (c.r * 255.0).round() as u8,
            (c.g * 255.0).round() as u8,
            (c.b * 255.0).round() as u8,
        ]
    };
    let p = look::palette();
    let (green, cyan) = (
        [rgb_of(p.running.light), rgb_of(p.running.dark)],
        [rgb_of(p.busy.light), rgb_of(p.busy.dark)],
    );
    let rgb = |c: u32| [(c >> 24) as u8, (c >> 16) as u8, (c >> 8) as u8];
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 1);
    let seen = Arc::new(Mutex::new(Drawn::default()));
    let record = seen.clone();
    app.observe(move |_, batch| {
        for item in &batch.items {
            if let MountItem::Canvas { drawing, .. } = item {
                let (mut stroke, mut fill, mut width, mut dashed) = (0u32, 0u32, 0.0f32, false);
                for op in &drawing.ops {
                    let mut s = record.lock().unwrap();
                    match op {
                        CanvasOp::StrokeStyle(Paint::Color(c)) => stroke = c.0,
                        CanvasOp::FillStyle(Paint::Color(c)) => fill = c.0,
                        CanvasOp::LineWidth(Num::Const(w)) => width = *w,
                        CanvasOp::LineDash(d) => dashed = !d.is_empty(),
                        CanvasOp::Stroke(_) => {
                            // The map was drawn; and a green ring among it.
                            s.map = true;
                            let alpha = (stroke & 0xff) as f32 / 255.0;
                            let colour = rgb(stroke);
                            if green.iter().any(|g| near(colour, *g))
                                && (alpha - 0.4).abs() < 0.01
                                && width == 2.0
                            {
                                s.green_ring = true;
                            }
                            if cyan.iter().any(|c| near(colour, *c)) {
                                s.cyan = true;
                            }
                            // A section's box is the map's only dash.
                            if dashed && green.iter().any(|g| near(colour, *g)) {
                                s.dashed_station = true;
                            }
                        }
                        CanvasOp::Fill(..) | CanvasOp::FillRect(_)
                            if cyan.iter().any(|c| near(rgb(fill), *c)) =>
                        {
                            s.cyan = true;
                        }
                        _ => {}
                    }
                }
            }
        }
    });
    app.wait_for_within("id:pipeline-map", std::time::Duration::from_secs(10))
        .unwrap();
    app.wait_until("the map drawn", std::time::Duration::from_secs(10), |_| {
        seen.lock().unwrap().map
    })
    .unwrap();
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    *seen.lock().unwrap()
}

/// A working station has a still green ring while the run works (Juanjose,
/// 2026-12-13, Q1295, where a dot travelled in; cyan until 2026-12-18),
/// none once it stopped, and nothing else is ringed so; no cyan is drawn
/// and no station is dashed (Juanjose, 2026-12-18: "地铁图里的药丸也不要用青色",
/// "地铁的药丸不用虚线").
#[test]
fn a_working_station_is_ringed_green_while_the_run_works() {
    let states = [
        ("star", State::Running, 5, 8),
        ("salmon_quant", State::PartDone, 4, 8),
    ];
    let working = drawn(MapRun::pipeline(&map(&states), true).unwrap());
    assert!(working.green_ring, "{working:?}");
    assert!(!working.cyan, "{working:?}");
    assert!(!working.dashed_station, "{working:?}");
    let stopped = drawn(MapRun::pipeline(&map(&states), false).unwrap());
    assert!(!stopped.green_ring && !stopped.cyan, "{stopped:?}");
    let done = [("star", State::Done, 8, 8)];
    let done = drawn(MapRun::pipeline(&map(&done), true).unwrap());
    assert!(!done.green_ring && !done.cyan, "{done:?}");
}

/// The run page's map is still (Q1295): nothing on it loops, and the
/// legend's Running has its ring.
#[test]
fn the_map_of_a_working_run_is_still() {
    let (mut app, looped, _turn) = crate::look::motion::tests::watched(
        || {
            let run =
                MapRun::pipeline(&map(&[("star", State::Running, 5, 8)]), true).expect("drawn");
            view().w(px(1090.0)).child(section(run, None))
        },
        false,
    );
    app.wait_for_within("id:pipeline-map", std::time::Duration::from_secs(10))
        .unwrap();
    app.wait_for_within("id:metro-legend-ring", std::time::Duration::from_secs(10))
        .unwrap();
    app.wait(std::time::Duration::from_millis(500)).unwrap();
    assert!(!looped.load(std::sync::atomic::Ordering::SeqCst));
    assert!(!app.screen().matches("id:metro-dot").unwrap());
}

// ---- The empty space (Juanjose, 2026-12-13, Q1308–Q1312) -------------------------

/// The page's map fills the column (Q1311): as wide as the room, at most 2
/// points per unit and 560 points tall; the quick count's line runs across
/// the column, at most 1,100 points (Q1312).
#[test]
fn the_page_map_fills_the_column_at_most_2_points_per_unit_and_560_tall() {
    for data in [&*RNASEQ, &*ATACSEQ, &*CHIPSEQ, &*CUTANDRUN] {
        for room in [640.0, 954.0, 1792.0, 3000.0] {
            let (s, w, h) = data.fit(room);
            assert!(s <= 2.0 + 1e-9, "{s} at {room}");
            assert!(h <= 560.0 + 1e-6, "{h} tall at {room}");
            assert!(w <= room + 1e-6, "{w} wide at {room}");
            assert!(
                (w - room).abs() < 0.5 || (h - 560.0).abs() < 0.5 || (s - 2.0).abs() < 1e-9,
                "neither the room's width, 560 tall nor 2 per unit: {s} {w} {h} at {room}"
            );
            assert_eq!(data.size_at(s), (w, h));
        }
    }
    // Packed, the CUT&Tag map fills the 2,560-point window's whole column.
    let (_, w, _) = CUTANDRUN.fit(1792.0);
    assert!((w - 1792.0).abs() < 0.5, "{w}");
    // The quick count's small map: the column's width up to 1,100 points,
    // its stations and names at full size wherever it is drawn (Q1312).
    for (room, wide) in [
        (360.0, 360.0),
        (732.0, 732.0),
        (954.0, 954.0),
        (1792.0, 1100.0),
    ] {
        let (frame, w, h) = QUICK.page_frame(room);
        assert!((w - wide).abs() < 0.5, "{w} at {room}");
        assert_eq!(frame.s, 1.0);
        assert!(frame.sx <= 1.0 && (frame.sx * 1084.0 + 16.0 - w).abs() < 1.0);
        assert_eq!(h, QUICK.size_at(1.0).1);
    }
}

/// Names and box titles grow with the map from one point per unit, to a
/// third larger at most (16 points at Interface size 14), and the titles'
/// room above the boxes with them.
#[test]
fn names_grow_with_the_map_to_a_third_larger() {
    assert_eq!(text_scale(0.5), 1.0);
    assert_eq!(text_scale(1.0), 1.0);
    assert!((text_scale(1.2) - 1.2).abs() < 1e-12);
    assert!((text_scale(2.0) - 4.0 / 3.0).abs() < 1e-12);
    assert!(map_top(2.0) > map_top(1.0));
    assert!((map_top(1.0) - (10.0 + f64::from(look::small()))).abs() < 1e-9);
}

/// Every station name is drawn on Sandhill's packed maps (Q1308), on the
/// page at its narrowest, at 1,512 and at 2,560 points, and in the tab at
/// both widths (where every station is named), at the size the scale
/// gives it; Bulk RNA-seq's, as nf-core drew it (Q1309), at 2,560.
#[test]
fn every_station_name_is_drawn_at_the_pages_and_the_tabs_widths() {
    use std::sync::{Arc, Mutex};

    use nsh_core::MountItem;
    use nsh_core::canvas::CanvasOp;
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;

    static ARGS: Mutex<Option<(PipelineMap, f64, bool)>> = Mutex::new(None);

    #[component]
    fn Drawn() -> impl IntoElement {
        let (map, s, every) = ARGS.lock().unwrap().clone().unwrap();
        let run = MapRun::pipeline(&map, false).unwrap();
        let (w, h) = run.data.size_at(s);
        view().w(px(w as f32)).h(px(h as f32)).child(
            canvas(move || draw(&run, Frame::at_scale(s), every))
                .size_full()
                .test_id("drawn-map"),
        )
    }

    let tab =
        |data: &MapData, width: f64| crate::panes::pipeline_map::fit_scale(data, (width, 1e9));
    let mut cases: Vec<(&str, PipelineMap, f64, bool)> = Vec::new();
    for (name, map, data) in [
        ("ATAC-seq", atac_map(&[]), &*ATACSEQ),
        ("ChIP-seq", chip_map(&[]), &*CHIPSEQ),
        ("CUT&Tag", cut_map(&[]), &*CUTANDRUN),
    ] {
        for room in [data.narrow_below, 954.0, 1792.0] {
            cases.push((name, map.clone(), data.fit(room).0, false));
        }
        for width in [1210.0, 2048.0] {
            cases.push((name, map.clone(), tab(data, width), true));
        }
    }
    cases.push(("Bulk RNA-seq", map(&[]), RNASEQ.fit(1792.0).0, false));
    cases.push(("Bulk RNA-seq", map(&[]), tab(&RNASEQ, 2048.0), true));
    let mut missing = Vec::new();
    for (name, map, s, every) in cases {
        *ARGS.lock().unwrap() = Some((map.clone(), s, every));
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<Drawn>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(3200.0), px(1200.0));
        let mut app = Headless::start(config).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = seen.clone();
        app.observe(move |_, batch| {
            for item in &batch.items {
                if let MountItem::Canvas { drawing, .. } = item {
                    let mut size = 0.0;
                    for op in &drawing.ops {
                        match op {
                            CanvasOp::Font(font) => size = font.size.0,
                            CanvasOp::FillText { text, .. } => {
                                record.lock().unwrap().push((text.to_string(), size));
                            }
                            _ => {}
                        }
                    }
                }
            }
        });
        app.wait_for_within("id:drawn-map", std::time::Duration::from_secs(10))
            .unwrap();
        let run = MapRun::pipeline(&map, false).unwrap();
        // Drawn once its boxes' titles are (always drawn, before the names).
        let last = run.data.sections.last().unwrap().label.clone();
        app.wait_until("the map drawn", std::time::Duration::from_secs(10), |_| {
            seen.lock().unwrap().iter().any(|(t, _)| *t == last)
        })
        .unwrap();
        let size = look::small() * text_scale(s) as f32;
        let drawn = seen.lock().unwrap().clone();
        for st in &run.data.stations {
            let Some(nm) = &st.name else { continue };
            if !every && run.state(&st.id) == State::NotInRun {
                continue;
            }
            if !drawn
                .iter()
                .any(|(t, sz)| *t == nm.text && (sz - size).abs() < 0.01)
            {
                missing.push(format!(
                    "{name} {} at {s:.2}{}",
                    nm.text,
                    if every { " (tab)" } else { "" }
                ));
            }
        }
    }
    assert!(missing.is_empty(), "names left out: {missing:?}");
}
