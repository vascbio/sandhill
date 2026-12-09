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
