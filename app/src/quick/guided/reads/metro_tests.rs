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
fn a_dot_travels_from_the_stop_before_through_the_stations_passed() {
    let run = MapRun::pipeline(&map(&[]), true).unwrap();
    let star = run.stretches_into("star");
    assert_eq!(star.first().unwrap().start, "infer_strandedness");
    assert_eq!(star.last().unwrap().end, "star");
    let trim = run.stretches_into("trimgalore");
    assert_eq!(trim.first().unwrap().start, "fastqc_raw");
    assert!(trim.iter().any(|s| s.start == "umi_tools_extract"));
    let strand = run.stretches_into("infer_strandedness");
    assert_eq!(strand.first().unwrap().start, "trimgalore");
    assert!(strand.iter().any(|s| s.end == "ribodetector"));
    // The first stop has no stretch in.
    assert!(run.stretches_into("fastq_in").is_empty());
}

#[test]
fn a_dots_points_run_evenly_from_one_station_to_the_next() {
    let run = MapRun::pipeline(&map(&[]), true).unwrap();
    let (s, ..) = RNASEQ.fit(800.0);
    let points = dot_points(&run, "star", Frame::at_scale(s), 48);
    assert_eq!(points.len(), 48);
    let at = |id: &str| {
        let st = RNASEQ.stations.iter().find(|st| st.id == id).unwrap();
        RNASEQ.at(Frame::at_scale(s), st.x, st.y)
    };
    let close = |a: (f32, f32), b: (f32, f32), within: f32| {
        (a.0 - b.0).abs() <= within && (a.1 - b.1).abs() <= within
    };
    assert!(close(points[0], at("infer_strandedness"), 12.0));
    assert!(close(points[47], at("star"), 12.0));
    // Evenly: no step is more than twice another.
    let steps: Vec<f32> = points
        .windows(2)
        .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
        .collect();
    let (least, most) = steps
        .iter()
        .fold((f32::MAX, 0.0f32), |(a, b), s| (a.min(*s), b.max(*s)));
    assert!(most <= least * 2.0 + 0.5, "{least} to {most}");
}

#[test]
fn a_trip_starts_where_the_clock_is_and_comes_back_to_it() {
    let values: Vec<f32> = (0..11).map(|i| i as f32 * 10.0).collect();
    for phase in [0.0, 0.25, 0.5, 0.93] {
        let frames = motion::trip_frames(&values, phase);
        let first = frames.first().unwrap();
        let last = frames.last().unwrap();
        assert_eq!(first.offset, Some(0.0));
        assert!((first.value - phase * 100.0).abs() < 0.01, "{phase}");
        assert_eq!(last.offset, Some(1.0));
        assert!((last.value - first.value).abs() < 0.01 || phase == 0.0);
        let offsets: Vec<f32> = frames.iter().map(|f| f.offset.unwrap()).collect();
        assert!(offsets.windows(2).all(|w| w[0] <= w[1]), "{offsets:?}");
    }
    assert_eq!(motion::along(&[(0.0, 0.0), (10.0, 0.0)], 0.6), (6.0, 0.0));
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
    // A dot into a groups-only station travels on the groups' line.
    assert_eq!(run.stretches_into("merge_groups")[0].line, "groups");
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
    // A dot into a station travels on the samples' line first.
    assert_eq!(run.stretches_into("macs3")[0].line, "samples");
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
