//! The Bulk ATAC-seq map (`docs/design/metro-map-plan.md`, phase 3):
//! Sandhill's own map of nf-core/atacseq and its table, against the pin's
//! steps; and the two lines, each sample's and each group's.

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use sandhill_proto::{
    AtacAssignment, AtacSample, PipelineStationRoute as Route, PipelineStationRowState as Row,
    PipelineStationState as State,
};

use super::super::events::{Progress, Task, TaskState};
use super::super::{ATAC_PIN, SheetSample};
use super::*;

const PIN_STEPS: &str = "nf-core-atacseq-2.2.0dev-steps.txt";
const REAL_RUN: &str = "nf-core-atacseq-2.2.0dev-default-run.txt";
const GRAPH: &str = "nf-core-atacseq-2.2.0dev-preview-graph.txt";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/pipeline")
}

/// A recorded list's names, and its commit from its first line.
fn list(file: &str) -> Option<(String, Vec<String>)> {
    let text = std::fs::read_to_string(fixtures().join(file)).ok()?;
    let commit = text
        .lines()
        .next()
        .and_then(|l| {
            l.split_whitespace()
                .map(|w| w.trim_end_matches(','))
                .find(|w| w.len() == 40)
        })
        .unwrap_or_default()
        .to_owned();
    let names = text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| l.trim().to_owned())
        .collect();
    Some((commit, names))
}

fn map() -> &'static MetroMap {
    &ATACSEQ_MAP
}

fn table() -> &'static Table {
    &ATACSEQ
}

fn scope() -> String {
    map().scope.clone()
}

// ---- The map, its pin and its table -----------------------------------------

#[test]
fn the_map_and_its_list_are_of_the_pinned_commit() {
    assert_eq!(
        map().commit,
        ATAC_PIN.commit,
        "the map file is of another commit"
    );
    assert_eq!(map().release, ATAC_PIN.release);
    assert_eq!(map().pipeline, ATAC_PIN.name);
    let (commit, names) = list(PIN_STEPS).expect("the pin's list of every step");
    assert_eq!(commit, ATAC_PIN.commit);
    assert_eq!(names.len(), 116);
}

#[test]
fn every_step_the_pin_can_run_has_one_place() {
    let (_, names) = list(PIN_STEPS).unwrap();
    let nowhere: Vec<&String> = names
        .iter()
        .filter(|n| place(table(), n).is_none())
        .collect();
    assert!(nowhere.is_empty(), "steps with no place: {nowhere:#?}");
}

#[test]
fn every_step_a_station_needs_is_a_step_of_the_pin() {
    let (_, names) = list(PIN_STEPS).unwrap();
    for (station, needs) in ATACSEQ.needs {
        for ending in *needs {
            assert!(
                names.iter().any(|n| n.ends_with(&format!(":{ending}"))
                    && place(table(), n) == Some(Place::Station(station))),
                "{station} needs {ending}, which no step of the pin is"
            );
        }
    }
}

#[test]
fn every_rule_of_the_table_places_a_step_of_the_pin() {
    let (_, names) = list(PIN_STEPS).unwrap();
    let scope = scope();
    for (ending, _) in ATACSEQ.helpers {
        assert!(
            names.iter().any(|n| matches(&scope, n, ending)),
            "no step of the pin ends with {ending}"
        );
    }
    for (segment, _) in ATACSEQ.under {
        assert!(
            names.iter().any(|n| n.split(':').any(|s| s == *segment)),
            "no step of the pin runs in {segment}"
        );
    }
    for prefix in ATACSEQ.group_steps {
        assert!(
            names
                .iter()
                .any(|n| n.split(':').any(|s| s.starts_with(prefix))),
            "no step of the pin is a group's: {prefix}"
        );
    }
    for (_, id) in ATACSEQ.helpers.iter().chain(ATACSEQ.under) {
        assert!(map().stations.iter().any(|s| s.id == *id), "{id}");
    }
    for line in ATACSEQ.lines {
        for (id, _) in line.route {
            assert!(map().stations.iter().any(|s| s.id == *id), "{id}");
        }
    }
    for id in ATACSEQ.study {
        assert!(map().stations.iter().any(|s| s.id == *id), "{id}");
    }
}

#[test]
fn every_stop_has_steps_in_the_pin_on_its_own_line() {
    let (_, names) = list(PIN_STEPS).unwrap();
    for line in ATACSEQ.lines {
        for (id, stop) in line.route.iter().filter(|(_, stop)| *stop) {
            let _ = stop;
            if map()
                .stations
                .iter()
                .any(|s| s.id == *id && s.steps.is_empty())
            {
                continue; // a file mark
            }
            let here: Vec<&String> = names
                .iter()
                .filter(|n| place(table(), n) == Some(Place::Station(id)))
                .collect();
            let of_groups = |n: &&&String| {
                n.split(':')
                    .any(|s| ATACSEQ.group_steps.iter().any(|g| s.starts_with(g)))
            };
            let mine = if line.kind == LineKind::Groups {
                here.iter().filter(of_groups).count()
            } else {
                here.iter().filter(|n| !of_groups(n)).count()
            };
            assert!(mine > 0, "{} stops at {id} with none of its steps", line.id);
        }
    }
}

/// Nextflow's own graph of a default run (its preview, the names rebuilt
/// from its subworkflows): every step has a place, and none sits at a
/// station the run passes.
#[test]
fn every_step_of_nextflows_graph_has_a_place() {
    let (commit, names) = list(GRAPH).expect("the preview graph's steps");
    assert_eq!(commit, ATAC_PIN.commit);
    let nowhere: Vec<&String> = names
        .iter()
        .filter(|n| place(table(), n).is_none())
        .collect();
    assert!(nowhere.is_empty(), "{nowhere:#?}");
    let passed: Vec<&String> = names
        .iter()
        .filter(|n| matches!(place(table(), n), Some(Place::Station(id)) if !stops(table(), id)))
        .collect();
    assert!(passed.is_empty(), "{passed:#?}");
}

/// When the real run's list is recorded: every step it ran has a place,
/// and the stations the lines stop at all had steps.
#[test]
fn the_real_runs_steps_fit_the_route() {
    let Some((commit, names)) = list(REAL_RUN) else {
        return;
    };
    assert_eq!(commit, ATAC_PIN.commit);
    let nowhere: Vec<&String> = names
        .iter()
        .filter(|n| place(table(), n).is_none())
        .collect();
    assert!(nowhere.is_empty(), "{nowhere:#?}");
    let passed: Vec<(&String, &str)> = names
        .iter()
        .filter_map(|n| match place(table(), n) {
            Some(Place::Station(id)) if !stops(table(), id) => Some((n, id)),
            _ => None,
        })
        .collect();
    assert!(
        passed.is_empty(),
        "steps ran at stations the run passes: {passed:#?}"
    );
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
    Task {
        process: format!("NFCORE_ATACSEQ:ATACSEQ:{process}"),
        tag: (!tag.is_empty()).then(|| tag.to_owned()),
        state,
        exit: None,
        attempt: 1,
        workdir: None,
        retried: false,
        submitted_at: 0,
        ended_at: None,
        realtime_ms: None,
    }
}

fn progress(tasks: Vec<Task>) -> Progress {
    let mut p = Progress::default();
    for (i, t) in tasks.into_iter().enumerate() {
        p.tasks.insert(format!("{i:04}"), t);
    }
    p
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

fn station<'a>(
    m: &'a sandhill_proto::PipelineMap,
    id: &str,
) -> &'a sandhill_proto::PipelineStation {
    m.stations
        .iter()
        .find(|s| s.id == id)
        .unwrap_or_else(|| panic!("{id} is not listed"))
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
        for s in &m.stations {
            prop_assert!(s.done <= s.total, "{}: {} of {}", s.id, s.done, s.total);
            prop_assert_eq!(s.state == State::Failed, !s.failed.is_empty(), "{}", s.id);
            if s.state != State::Failed {
                prop_assert_eq!(s.state == State::Running, s.running > 0, "{}", s.id);
            }
            if !running {
                prop_assert_eq!(s.running, 0);
            }
            let study = ATACSEQ.study.contains(&s.id.as_str()) || s.id == "report_final";
            let detail = rows_of(&samples, tasks.clone(), running, &s.id);
            let units = detail.rows.iter().filter(|r| study || !r.sample.is_empty());
            prop_assert_eq!(units.clone().count() as u32, s.total, "{}", s.id);
            prop_assert_eq!(
                units.filter(|r| matches!(r.state, Row::Done | Row::Reused)).count() as u32,
                s.done,
                "{}",
                s.id
            );
            prop_assert!(detail.rows.len() as u32 <= s.total + 1, "{}", s.id);
        }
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
            let mut covered = Vec::new();
            for (id, part) in *parts {
                let Some(s) = m.stations.iter().find(|s| s.id == *id) else { continue };
                if s.route != Route::Stop {
                    continue;
                }
                let rows = rows_of(&samples, tasks.clone(), running, id).rows;
                covered.extend(rows.into_iter().filter(|r| match part {
                    Part::All => {
                        ATACSEQ.study.contains(id)
                            || !r.sample.is_empty()
                            || matches!(r.state, Row::Failed | Row::Running | Row::TryingAgain)
                    }
                    Part::Groups => groups.contains(&r.sample),
                    Part::Study => r.sample.is_empty() && !ATACSEQ.study.contains(id),
                }).map(|r| r.state));
            }
            let want = if covered.is_empty() {
                None
            } else if covered.contains(&Row::Failed) {
                Some(Step::Failed)
            } else if covered.iter().any(|s| matches!(s, Row::Running | Row::TryingAgain)) {
                Some(Step::Running)
            } else if covered.iter().all(|s| matches!(s, Row::Done | Row::Reused)) {
                Some(Step::Done)
            } else {
                Some(Step::Waiting)
            };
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
