//! The Bulk ATAC-seq map (`docs/design/metro-map-plan.md`, phase 3): the two
//! lines of Sandhill's own map of nf-core/atacseq, each sample's and each
//! group's; and the study rows read from it.

use proptest::prelude::*;
use sandhill_proto::{
    AtacAssignment, AtacSample, PipelineStationRoute as Route, PipelineStationRowState as Row,
    PipelineStationState as State,
};

use super::super::SheetSample;
use super::super::events::{Task, TaskState};
use super::every_map_tests::*;
use super::*;

fn table() -> &'static Table {
    &ATACSEQ
}

// ---- The two lines --------------------------------------------------------------

fn atac(name: &str, group: &str, replicate: u32) -> SheetSample {
    SheetSample {
        name: name.into(),
        paired: true,
        lanes: vec![[format!("{name}_R1.fq.gz"), format!("{name}_R2.fq.gz")]],
        bytes: 1,
        atac: Some(AtacSample {
            assignment: AtacAssignment {
                sample: name.into(),
                group: group.into(),
                replicate,
                antibody: None,
                control: None,
                control_kind: None,
            },
            pipeline_group: group.to_ascii_uppercase(),
            pipeline_replicate: replicate,
        }),
    }
}

fn four() -> Vec<SheetSample> {
    vec![
        atac("K562_1", "K562", 1),
        atac("K562_2", "K562", 2),
        atac("HepG2_1", "HepG2", 1),
        atac("HepG2_2", "HepG2", 2),
    ]
}

fn task(process: &str, tag: &str, state: TaskState) -> Task {
    task_in("NFCORE_ATACSEQ:ATACSEQ", process, tag, state)
}

/// nf-core's tag for a sample: its group and replicate, `K562_REP1`.
fn sample_for_tag(samples: &[SheetSample]) -> impl Fn(&str) -> Option<String> {
    let names: Vec<(String, String)> = samples
        .iter()
        .filter_map(|s| Some((s.atac.as_ref()?.pipeline_sample(), s.name.clone())))
        .collect();
    move |tag: &str| {
        names
            .iter()
            .find(|(id, _)| id == tag)
            .map(|(_, name)| name.clone())
    }
}

fn fold_run(
    samples: &[SheetSample],
    tasks: Vec<Task>,
    running: bool,
    groups_pass: &[&str],
) -> sandhill_proto::PipelineMap {
    let run = RunOf {
        samples,
        groups_pass,
        spike_in: false,
    };
    stations(
        table(),
        &progress(tasks),
        &run,
        running,
        sample_for_tag(samples),
    )
}

fn rows_of(
    samples: &[SheetSample],
    tasks: Vec<Task>,
    running: bool,
    id: &str,
) -> sandhill_proto::PipelineStationDetail {
    station_rows(
        table(),
        &progress(tasks),
        &RunOf {
            samples,
            groups_pass: &[],
            spike_in: false,
        },
        running,
        id,
        RowsWith {
            sample_for_tag: sample_for_tag(samples),
            log_of: |_: &Task| None,
            now: 0,
        },
    )
}

const MACS3: &str = "MERGED_LIBRARY_CALL_ANNOTATE_PEAKS:MACS3_CALLPEAK";
const MACS3_GROUP: &str = "MERGED_REPLICATE_CALL_ANNOTATE_PEAKS:MACS3_CALLPEAK";

#[test]
fn a_run_with_replicates_takes_both_lines_and_counts_groups_where_they_stop() {
    let samples = four();
    let m = fold_run(
        &samples,
        vec![
            task(MACS3, "K562_REP1", TaskState::Completed),
            task(MACS3, "K562_REP2", TaskState::Running),
            task(MACS3_GROUP, "K562", TaskState::Completed),
        ],
        true,
        &[],
    );
    assert_eq!(
        (m.line.as_str(), m.more_lines.clone()),
        ("samples", vec!["groups".to_owned()])
    );
    // MACS3 runs for the four samples and the two groups.
    let macs3 = station(&m, "macs3");
    assert_eq!(
        (macs3.state, macs3.done, macs3.total, macs3.running),
        (State::Running, 2, 6, 1)
    );
    // Merging is the groups' alone; filtering the samples'.
    assert_eq!(station(&m, "merge_groups").total, 2);
    assert_eq!(station(&m, "filtering").total, 4);
    // deepTools: the samples only, the groups' line passes it.
    assert_eq!(station(&m, "deeptools").total, 4);
    // A study station counts the study, and the groups together where
    // their line stops: the shared regions are made for each.
    assert_eq!(station(&m, "consensus").total, 2);
    assert_eq!(station(&m, "igv").total, 1);
    // Preseq is off by nf-core's defaults: passed.
    let preseq = station(&m, "preseq");
    assert_eq!((preseq.route, preseq.state), (Route::Pass, State::NotInRun));
    // The other aligners' stations aren't this run's.
    assert!(m.stations.iter().all(|s| s.id != "chromap"));
    // The popup names the groups after the samples.
    let rows: Vec<(String, Row)> = rows_of(
        &samples,
        vec![task(MACS3_GROUP, "K562", TaskState::Completed)],
        true,
        "macs3",
    )
    .rows
    .into_iter()
    .map(|r| (r.sample, r.state))
    .collect();
    assert_eq!(
        rows,
        vec![
            ("K562_1".into(), Row::Waiting),
            ("K562_2".into(), Row::Waiting),
            ("HepG2_1".into(), Row::Waiting),
            ("HepG2_2".into(), Row::Waiting),
            ("K562".into(), Row::Done),
            ("HepG2".into(), Row::Waiting),
        ]
    );
}

/// The real run showed Shared regions done while the groups' shared
/// regions were still to come.
#[test]
fn shared_regions_wait_for_the_groups_too() {
    let samples = four();
    let consensus = |process: &str| task(process, "consensus_peaks", TaskState::Completed);
    let m = fold_run(
        &samples,
        vec![consensus("MERGED_LIBRARY_CONSENSUS_PEAKS:MACS3_CONSENSUS")],
        true,
        &[],
    );
    let shared = station(&m, "consensus");
    assert_eq!(
        (shared.state, shared.done, shared.total),
        (State::PartDone, 1, 2)
    );
    let m = fold_run(
        &samples,
        vec![
            consensus("MERGED_LIBRARY_CONSENSUS_PEAKS:MACS3_CONSENSUS"),
            consensus("MERGED_REPLICATE_CONSENSUS_PEAKS:MACS3_CONSENSUS"),
        ],
        true,
        &[],
    );
    assert_eq!(station(&m, "consensus").state, State::Done);
    let rows: Vec<String> = rows_of(&samples, vec![], true, "consensus")
        .rows
        .into_iter()
        .map(|r| r.sample)
        .collect();
    assert_eq!(rows, ["", THE_GROUPS]);
}

/// The real run showed deepTools at 3 of 4 turn to 1 of 4: a sample's
/// fingerprint was done before its profile and heatmap were handed out.
/// A sample is done there once all three are.
#[test]
fn deeptools_waits_for_each_samples_two_plots() {
    let samples = four();
    let step = |name: &str, state| task(name, "K562_REP1", state);
    let fingerprint = step(
        "MERGED_LIBRARY_DEEPTOOLS_PLOTFINGERPRINT",
        TaskState::Completed,
    );
    let m = fold_run(&samples, vec![fingerprint.clone()], true, &[]);
    assert_eq!(station(&m, "deeptools").done, 0);
    // A run from before 2026-12-12 also drew the gene-body profile; it
    // isn't waited for, and it doesn't stand in for the heat map.
    let m = fold_run(
        &samples,
        vec![
            fingerprint.clone(),
            step(
                "MERGED_LIBRARY_BIGWIG_PLOT_DEEPTOOLS:DEEPTOOLS_PLOTPROFILE",
                TaskState::Completed,
            ),
        ],
        true,
        &[],
    );
    assert_eq!(station(&m, "deeptools").done, 0);
    // Today's run: the fingerprint and the heat map at gene starts.
    let m = fold_run(
        &samples,
        vec![
            fingerprint,
            step(
                "MERGED_LIBRARY_BIGWIG_PLOT_DEEPTOOLS:DEEPTOOLS_PLOTHEATMAP",
                TaskState::Completed,
            ),
        ],
        true,
        &[],
    );
    let deeptools = station(&m, "deeptools");
    assert_eq!((deeptools.done, deeptools.total), (1, 4));
}

/// Picard joins a sample's files, then marks copied reads; Merge replicates
/// joins a group's samples, then marks them again: a unit whose join is
/// done isn't done there until its marking is.
#[test]
fn picard_and_merge_replicates_wait_for_their_marking() {
    let samples = four();
    let m = fold_run(
        &samples,
        vec![
            task(
                "PICARD_MERGESAMFILES_LIBRARY",
                "K562_REP1",
                TaskState::Completed,
            ),
            task(
                "PICARD_MERGESAMFILES_REPLICATE",
                "K562",
                TaskState::Completed,
            ),
        ],
        true,
        &[],
    );
    assert_eq!(station(&m, "picard").done, 0);
    assert_eq!(station(&m, "merge_groups").done, 0);
    let m = fold_run(
        &samples,
        vec![
            task(
                "PICARD_MERGESAMFILES_LIBRARY",
                "K562_REP1",
                TaskState::Completed,
            ),
            task(
                "MERGED_LIBRARY_MARKDUPLICATES_PICARD:PICARD_MARKDUPLICATES",
                "K562_REP1",
                TaskState::Completed,
            ),
            task(
                "PICARD_MERGESAMFILES_REPLICATE",
                "K562",
                TaskState::Completed,
            ),
            task(
                "MERGED_REPLICATE_MARKDUPLICATES_PICARD:PICARD_MARKDUPLICATES",
                "K562",
                TaskState::Completed,
            ),
        ],
        true,
        &[],
    );
    assert_eq!(station(&m, "picard").done, 1);
    assert_eq!(station(&m, "merge_groups").done, 1);
    // BWA's alignment isn't done until it is sorted.
    let bwa = |more: bool| {
        let mut tasks = vec![task(
            "FASTQ_ALIGN_BWA:BWA_MEM",
            "K562_REP1",
            TaskState::Completed,
        )];
        if more {
            tasks.push(task(
                "FASTQ_ALIGN_BWA:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_SORT",
                "K562_REP1",
                TaskState::Completed,
            ));
        }
        station(&fold_run(&samples, tasks, true, &[]), "bwa").done
    };
    assert_eq!((bwa(false), bwa(true)), (0, 1));
}

/// The FASTQ mark lights once nf-core has checked the sample sheet.
#[test]
fn the_fastq_mark_follows_the_sheets_check() {
    let m = fold_run(
        &four(),
        vec![task(
            "INPUT_CHECK:SAMPLESHEET_CHECK",
            "",
            TaskState::Completed,
        )],
        true,
        &[],
    );
    let mark = station(&m, "fastq_in");
    assert_eq!((mark.state, mark.done, mark.total), (State::Done, 1, 1));
}

#[test]
fn groups_of_one_sample_take_no_groups_line() {
    let samples = vec![atac("K562_1", "K562", 1), atac("HepG2_1", "HepG2", 1)];
    let m = fold_run(&samples, vec![], true, &[]);
    assert!(m.more_lines.is_empty());
    assert_eq!(station(&m, "macs3").total, 2);
    // Merging replicates is off this run's lines: not listed.
    assert!(m.stations.iter().all(|s| s.id != "merge_groups"));
    // Nor does the page have a row for the groups' tracks.
    let run = RunOf {
        samples: &samples,
        groups_pass: &[],
        spike_in: false,
    };
    let row = |step| row_in_run(table(), &run, step);
    assert!(!row(sandhill_proto::PipelineStudyStep::GroupTracks));
    assert!(row(sandhill_proto::PipelineStudyStep::MakingReport));
}

#[test]
fn without_the_groups_tracks_bigwig_counts_the_samples() {
    let m = fold_run(&four(), vec![], true, &["bigwig"]);
    assert_eq!(station(&m, "bigwig").total, 4);
    assert_eq!(station(&m, "macs3").total, 6);
}

#[test]
fn the_studys_own_step_at_a_station_of_samples_isnt_a_unit() {
    let samples = four();
    let mut tasks: Vec<Task> = samples
        .iter()
        .map(|s| {
            let row = s.atac.as_ref().unwrap();
            task(MACS3, &row.pipeline_sample(), TaskState::Completed)
        })
        .collect();
    tasks.push(task(MACS3_GROUP, "K562", TaskState::Completed));
    tasks.push(task(MACS3_GROUP, "HEPG2", TaskState::Completed));
    // The plot of every sample's peaks, still running.
    tasks.push(task(
        "MERGED_LIBRARY_CALL_ANNOTATE_PEAKS:PLOT_MACS3_QC",
        "",
        TaskState::Running,
    ));
    let m = fold_run(&samples, tasks.clone(), true, &[]);
    let macs3 = station(&m, "macs3");
    assert_eq!(
        (macs3.state, macs3.done, macs3.total, macs3.running),
        (State::Running, 6, 6, 1)
    );
    let rows = rows_of(&samples, tasks.clone(), true, "macs3").rows;
    assert_eq!(rows.len(), 7);
    assert_eq!((rows[6].sample.as_str(), rows[6].state), ("", Row::Running));
    // Once it ends the station is done.
    let last = tasks.len() - 1;
    tasks[last].state = TaskState::Completed;
    let m = fold_run(&samples, tasks, false, &[]);
    assert_eq!(station(&m, "macs3").state, State::Done);
}

fn any_task() -> impl Strategy<Value = Task> {
    const NAMES: &[&str] = &[
        "FASTQ_FASTQC_UMITOOLS_TRIMGALORE:FASTQC",
        "FASTQ_FASTQC_UMITOOLS_TRIMGALORE:TRIMGALORE",
        "FASTQ_ALIGN_BWA:BWA_MEM",
        "FASTQ_ALIGN_BWA:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_SORT",
        "PICARD_MERGESAMFILES_LIBRARY",
        "MERGED_LIBRARY_FILTER_BAM:BAMTOOLS_FILTER",
        "PICARD_MERGESAMFILES_REPLICATE",
        "MERGED_REPLICATE_MARKDUPLICATES_PICARD:PICARD_MARKDUPLICATES",
        "MERGED_LIBRARY_BAM_TO_BIGWIG:UCSC_BEDGRAPHTOBIGWIG",
        "MERGED_LIBRARY_DEEPTOOLS_PLOTFINGERPRINT",
        "MERGED_LIBRARY_BIGWIG_PLOT_DEEPTOOLS:DEEPTOOLS_PLOTPROFILE",
        "MERGED_LIBRARY_BIGWIG_PLOT_DEEPTOOLS:DEEPTOOLS_COMPUTEMATRIX_SCALE_REGIONS",
        "MERGED_REPLICATE_BAM_TO_BIGWIG:UCSC_BEDGRAPHTOBIGWIG",
        "MERGED_LIBRARY_CALL_ANNOTATE_PEAKS:MACS3_CALLPEAK",
        "MERGED_REPLICATE_CALL_ANNOTATE_PEAKS:MACS3_CALLPEAK",
        "MERGED_LIBRARY_CALL_ANNOTATE_PEAKS:PLOT_MACS3_QC",
        "MERGED_LIBRARY_CONSENSUS_PEAKS:MACS3_CONSENSUS",
        "MERGED_REPLICATE_CONSENSUS_PEAKS:DESEQ2_QC",
        "MULTIQC",
        "PREPARE_GENOME:BWA_INDEX",
        "SOMETHING_NEW",
    ];
    (
        0..NAMES.len(),
        prop_oneof![
            Just(""),
            Just("K562_REP1"),
            Just("K562_REP2"),
            Just("HEPG2_REP1"),
            Just("K562"),
            Just("HEPG2"),
            Just("Z")
        ],
        prop_oneof![
            Just(TaskState::Running),
            Just(TaskState::Completed),
            Just(TaskState::Cached),
            Just(TaskState::Failed),
            Just(TaskState::Aborted),
        ],
        1u32..3,
        any::<bool>(),
    )
        .prop_map(|(n, tag, state, attempt, retried)| {
            let mut t = task(NAMES[n], tag, state);
            t.attempt = attempt;
            t.retried = retried;
            t
        })
}

proptest! {
    /// For any mix of the two lines' steps: a station's done count never
    /// passes its total, its state follows its counts, and its popup has
    /// a row for each unit it counts (one more at most, for a step of the
    /// whole study at a station of samples), its done and running rows
    /// the map's.
    #[test]
    fn both_lines_count_their_units(
        tasks in proptest::collection::vec(any_task(), 0..40),
        running in any::<bool>(),
    ) {
        let samples = four();
        let m = fold_run(&samples, tasks.clone(), running, &[]);
        both_lines_count_their_units_of(table(), &m, running, |id| rows_of(&samples, tasks.clone(), running, id))?;
    }
}

// ---- The run page's study rows, read from the map ------------------------------------

fn study_of(
    samples: &[SheetSample],
    tasks: Vec<Task>,
    running: bool,
    step: sandhill_proto::PipelineStudyStep,
) -> Option<sandhill_proto::PipelineStepState> {
    study_row(
        table(),
        &progress(tasks),
        &RunOf {
            samples,
            groups_pass: &[],
            spike_in: false,
        },
        running,
        step,
        sample_for_tag(samples),
    )
}

/// The real run's rows said "Consensus regions and counts: Done" while the
/// map said Shared regions 1 of 2: the samples' shared regions and counts
/// were made, the groups' not yet handed out.
#[test]
fn the_consensus_row_waits_for_the_groups_shared_regions_as_the_map_does() {
    use sandhill_proto::{PipelineStepState as Step, PipelineStudyStep as Study};
    let samples = four();
    let made = |process: &str| task(process, "consensus_peaks", TaskState::Completed);
    let samples_only = vec![
        made("MERGED_LIBRARY_CONSENSUS_PEAKS:MACS3_CONSENSUS"),
        made("MERGED_LIBRARY_CONSENSUS_PEAKS:SUBREAD_FEATURECOUNTS"),
    ];
    assert_eq!(
        study_of(
            &samples,
            samples_only.clone(),
            true,
            Study::ConsensusRegions
        ),
        Some(Step::Waiting)
    );
    let m = fold_run(&samples, samples_only.clone(), true, &[]);
    assert_eq!(station(&m, "consensus").state, State::PartDone);
    let mut both = samples_only;
    both.push(made("MERGED_REPLICATE_CONSENSUS_PEAKS:MACS3_CONSENSUS"));
    both.push(made(
        "MERGED_REPLICATE_CONSENSUS_PEAKS:SUBREAD_FEATURECOUNTS",
    ));
    assert_eq!(
        study_of(&samples, both, true, Study::ConsensusRegions),
        Some(Step::Done)
    );
    // A group's peaks still being called keeps Comparing the samples running.
    let comparing = vec![
        task(
            "PICARD_MERGESAMFILES_REPLICATE",
            "K562",
            TaskState::Completed,
        ),
        task(
            "MERGED_REPLICATE_MARKDUPLICATES_PICARD:PICARD_MARKDUPLICATES",
            "K562",
            TaskState::Completed,
        ),
        task(MACS3_GROUP, "K562", TaskState::Running),
    ];
    assert_eq!(
        study_of(&samples, comparing, true, Study::ComparingSamples),
        Some(Step::Running)
    );
    // With no group of two, Comparing the samples is DESeq2's alone.
    let ones = vec![atac("K562_1", "K562", 1), atac("HepG2_1", "HepG2", 1)];
    assert_eq!(
        study_of(
            &ones,
            vec![made("MERGED_LIBRARY_CONSENSUS_PEAKS:DESEQ2_QC")],
            false,
            Study::ComparingSamples
        ),
        Some(Step::Done)
    );
    // The plot of every sample's peaks belongs to the report.
    assert_eq!(
        study_of(
            &samples,
            vec![task(
                "MERGED_LIBRARY_CALL_ANNOTATE_PEAKS:PLOT_MACS3_QC",
                "",
                TaskState::Running
            )],
            true,
            Study::MakingReport
        ),
        Some(Step::Running)
    );
}

/// The shrunk counterexample `the_study_rows_say_what_the_map_does` found:
/// a step at Shared regions tagged with a sample, running, made the map's
/// station work while the row, which counted only the units Shared regions
/// expects, said waiting. The row counts every unit the map does.
#[test]
fn a_study_row_counts_every_unit_the_map_does() {
    use sandhill_proto::{PipelineStepState as Step, PipelineStudyStep as Study};
    let samples = four();
    let tasks = vec![task(
        "MERGED_LIBRARY_CONSENSUS_PEAKS:MACS3_CONSENSUS",
        "K562_REP1",
        TaskState::Running,
    )];
    let m = fold_run(&samples, tasks.clone(), true, &[]);
    assert_eq!(station(&m, "consensus").state, State::Running);
    assert_eq!(
        study_of(&samples, tasks, true, Study::ConsensusRegions),
        Some(Step::Running)
    );
}

proptest! {
    /// For any mix of the two lines' steps, each study row the map reads
    /// says what the popup rows of the units it covers say: failed if one
    /// of them failed, running if one runs, done only when every one is
    /// done or reused; and a row is never done while a station it covers
    /// whole isn't.
    #[test]
    fn the_study_rows_say_what_the_map_does(
        tasks in proptest::collection::vec(any_task(), 0..40),
        running in any::<bool>(),
    ) {
        use sandhill_proto::PipelineStepState as Step;
        let samples = four();
        let m = fold_run(&samples, tasks.clone(), running, &[]);
        let groups: Vec<String> = merged_groups(&samples).into_iter().map(|(_, n)| n).collect();
        for (step, parts) in ATACSEQ.rows {
            let rows = |id: &str| rows_of(&samples, tasks.clone(), running, id);
            let want = said_by_the_units(table(), &m, parts, &groups, rows);
            let got = study_of(&samples, tasks.clone(), running, *step);
            prop_assert_eq!(got, want, "{:?}", step);
            if got == Some(Step::Done) {
                for (id, part) in *parts {
                    if *part != Part::All {
                        continue;
                    }
                    if let Some(s) = m.stations.iter().find(|s| s.id == *id && s.route == Route::Stop) {
                        prop_assert!(
                            matches!(s.state, State::Done | State::Reused),
                            "{:?} done while {} is {:?}", step, id, s.state
                        );
                    }
                }
            }
        }
    }
}

/// As the real ChIP-seq run showed: the study's plots at MACS3, HOMER and
/// ataqv are done once they finish, and Making the report with them.
#[test]
fn the_studys_plots_are_done_once_they_finish() {
    use sandhill_proto::{PipelineStepState as Step, PipelineStudyStep as Study};
    let samples = four();
    let tasks = vec![
        task(
            "MERGED_LIBRARY_CALL_ANNOTATE_PEAKS:PLOT_MACS3_QC",
            "",
            TaskState::Completed,
        ),
        task(
            "MERGED_LIBRARY_CALL_ANNOTATE_PEAKS:PLOT_HOMER_ANNOTATEPEAKS",
            "",
            TaskState::Completed,
        ),
        task("MERGED_LIBRARY_ATAQV_MKARV", "", TaskState::Completed),
        task("IGV", "", TaskState::Completed),
        task("MULTIQC", "", TaskState::Completed),
    ];
    for id in ["macs3", "homer", "ataqv"] {
        let rows = rows_of(&samples, tasks.clone(), false, id).rows;
        let study = rows
            .iter()
            .find(|r| r.sample.is_empty())
            .expect("the study's row");
        assert_eq!(study.state, Row::Done, "{id}");
    }
    assert_eq!(
        study_of(&samples, tasks, false, Study::MakingReport),
        Some(Step::Done)
    );
}

/// MACS3's image couldn't be fetched: no MACS3 step started, so MACS3
/// fails for the samples and the groups it serves, and Comparing the
/// samples (the groups' peaks) fails with it, by the same rule.
#[test]
fn a_step_that_never_started_fails_its_station_and_its_row() {
    use sandhill_proto::{PipelineStepState as Step, PipelineStudyStep as Study};
    let samples = four();
    let mut p = progress(vec![]);
    p.failures.push(sandhill_proto::PipelineFailure {
        kind: sandhill_proto::PipelineFailureKind::Network,
        sample: None,
        step: Some("MACS3_CALLPEAK".into()),
        tool: Some("MACS3".into()),
        message: "This server couldn't fetch the image for MACS3.".into(),
        advice: String::new(),
        actions: Vec::new(),
        step_log: None,
        file: None,
        reason: None,
        image: None,
    });
    let run = RunOf {
        samples: &samples,
        groups_pass: &[],
        spike_in: false,
    };
    let m = stations(table(), &p, &run, false, sample_for_tag(&samples));
    let macs3 = m.stations.iter().find(|s| s.id == "macs3").unwrap();
    assert_eq!(macs3.state, State::Failed);
    assert_eq!(macs3.failed.len(), 6, "four samples and two groups");
    assert_eq!(
        study_row(
            table(),
            &p,
            &run,
            false,
            Study::ComparingSamples,
            sample_for_tag(&samples)
        ),
        Some(Step::Failed)
    );
}

/// After Continue without the groups' tracks, a group's track finished
/// before isn't kept at bigWig tracks: the station counts the samples.
#[test]
fn kept_steps_are_only_the_units_a_station_still_serves() {
    let samples = four();
    let mut p = progress(vec![]);
    p.before.insert(
        "aa/000001".into(),
        task(
            "MERGED_REPLICATE_BAM_TO_BIGWIG:UCSC_BEDGRAPHTOBIGWIG",
            "K562",
            TaskState::Completed,
        ),
    );
    p.before.insert(
        "aa/000002".into(),
        task(
            "MERGED_LIBRARY_BAM_TO_BIGWIG:UCSC_BEDGRAPHTOBIGWIG",
            "K562_REP1",
            TaskState::Completed,
        ),
    );
    let run = RunOf {
        samples: &samples,
        groups_pass: &["bigwig"],
        spike_in: false,
    };
    let m = stations(table(), &p, &run, true, sample_for_tag(&samples));
    let bigwig = m.stations.iter().find(|s| s.id == "bigwig").unwrap();
    assert_eq!((bigwig.done, bigwig.total), (1, 4));
}
