//! The ChIP-seq map (`docs/design/metro-map-plan.md`, phase 4): Sandhill's
//! own map of nf-core/chipseq and its table, against the pin's steps; the
//! two lines, each sample's and each control's; the stations nf-core runs
//! only for some sheets; and the study rows read from the map.

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use sandhill_proto::{
    AtacAssignment, AtacSample, ChipControlKind, PipelineStationRoute as Route,
    PipelineStationRowState as Row, PipelineStationState as State, PipelineStepState as Step,
    PipelineStudyStep as Study,
};

use super::super::events::{Progress, Task, TaskState};
use super::super::{CHIP_PIN, SheetSample};
use super::*;

const PIN_STEPS: &str = "nf-core-chipseq-2.2.0dev-steps.txt";
const REAL_RUN: &str = "nf-core-chipseq-2.2.0dev-default-run.txt";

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
    &CHIPSEQ_MAP
}

fn table() -> &'static Table {
    &CHIPSEQ
}

// ---- The map, its pin and its table -----------------------------------------

#[test]
fn the_map_and_its_list_are_of_the_pinned_commit() {
    assert_eq!(
        map().commit,
        CHIP_PIN.commit,
        "the map file is of another commit"
    );
    assert_eq!(map().release, CHIP_PIN.release);
    assert_eq!(map().pipeline, CHIP_PIN.name);
    let (commit, names) = list(PIN_STEPS).expect("the pin's list of every step");
    assert_eq!(commit, CHIP_PIN.commit);
    assert_eq!(names.len(), 88);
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
    for (station, needs) in CHIPSEQ.needs {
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
    let scope = map().scope.clone();
    for (ending, _) in CHIPSEQ.helpers {
        assert!(
            names.iter().any(|n| matches(&scope, n, ending)),
            "no step of the pin ends with {ending}"
        );
    }
    for (segment, _) in CHIPSEQ.under {
        assert!(
            names.iter().any(|n| n.split(':').any(|s| s == *segment)),
            "no step of the pin runs in {segment}"
        );
    }
    let ids = CHIPSEQ
        .helpers
        .iter()
        .chain(CHIPSEQ.under)
        .map(|(_, id)| *id)
        .chain(
            CHIPSEQ
                .lines
                .iter()
                .flat_map(|l| l.route.iter().map(|(id, _)| *id)),
        )
        .chain(CHIPSEQ.study.iter().copied())
        .chain(CHIPSEQ.when.iter().map(|(id, _)| *id))
        .chain(CHIPSEQ.needs.iter().map(|(id, _)| *id))
        .chain(
            CHIPSEQ
                .rows
                .iter()
                .flat_map(|(_, parts)| parts.iter().map(|(id, _)| *id)),
        );
    for id in ids {
        assert!(map().stations.iter().any(|s| s.id == id), "{id}");
    }
}

#[test]
fn every_stop_has_steps_in_the_pin() {
    let (_, names) = list(PIN_STEPS).unwrap();
    for line in CHIPSEQ.lines {
        for (id, _) in line.route.iter().filter(|(_, stop)| *stop) {
            if map()
                .stations
                .iter()
                .any(|s| s.id == *id && s.steps.is_empty())
            {
                continue; // a file mark
            }
            assert!(
                names
                    .iter()
                    .any(|n| place(table(), n) == Some(Place::Station(id))),
                "{} stops at {id} with none of its steps",
                line.id
            );
        }
    }
}

/// When the real run's list is recorded: every step it ran has a place,
/// and none ran at a station the run passes.
#[test]
fn the_real_runs_steps_fit_the_route() {
    let Some((commit, names)) = list(REAL_RUN) else {
        return;
    };
    assert_eq!(commit, CHIP_PIN.commit);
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

/// A CTCF sample of `group`, against `control`.
fn chip(name: &str, group: &str, replicate: u32, control: &str) -> SheetSample {
    SheetSample {
        name: name.into(),
        paired: false,
        lanes: vec![[format!("{name}.fq.gz"), String::new()]],
        bytes: 1,
        atac: Some(AtacSample {
            assignment: AtacAssignment {
                sample: name.into(),
                group: group.into(),
                replicate,
                antibody: Some("CTCF".into()),
                control: Some(control.into()),
                control_kind: None,
            },
            pipeline_group: group.to_ascii_uppercase(),
            pipeline_replicate: replicate,
        }),
    }
}

/// An input DNA control, with nf-core's name for it.
fn input(name: &str, pipeline_group: &str) -> SheetSample {
    SheetSample {
        name: name.into(),
        paired: false,
        lanes: vec![[format!("{name}.fq.gz"), String::new()]],
        bytes: 1,
        atac: Some(AtacSample {
            assignment: AtacAssignment {
                sample: name.into(),
                group: String::new(),
                replicate: 0,
                antibody: None,
                control: None,
                control_kind: Some(ChipControlKind::InputDna),
            },
            pipeline_group: pipeline_group.into(),
            pipeline_replicate: 1,
        }),
    }
}

/// The real run's shape: CTCF in K562 and GM12878, two replicates each, and
/// each cell line's input DNA (K562's from two files).
fn six() -> Vec<SheetSample> {
    let mut k562_input = input("K562_input", "K562_INPUT");
    k562_input
        .lanes
        .push(["K562_input_2.fq.gz".into(), String::new()]);
    vec![
        chip("K562_1", "K562", 1, "K562_input"),
        chip("K562_2", "K562", 2, "K562_input"),
        chip("GM12878_1", "GM12878", 1, "GM12878_input"),
        chip("GM12878_2", "GM12878", 2, "GM12878_input"),
        k562_input,
        input("GM12878_input", "GM12878_INPUT"),
    ]
}

fn task(process: &str, tag: &str, state: TaskState) -> Task {
    Task {
        process: format!("NFCORE_CHIPSEQ:CHIPSEQ:{process}"),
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

/// nf-core's tag for a sample or a control: `K562_REP1`, `K562_INPUT_REP1`;
/// a sample's separate files `_T1`, `_T2` after it.
fn sample_for_tag(samples: &[SheetSample]) -> impl Fn(&str) -> Option<String> {
    let names: Vec<(String, String)> = samples
        .iter()
        .filter_map(|s| Some((s.atac.as_ref()?.pipeline_sample(), s.name.clone())))
        .collect();
    move |tag: &str| {
        let stem = tag
            .rsplit_once("_T")
            .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            .map_or(tag, |(id, _)| id);
        names
            .iter()
            .find(|(id, _)| id == stem)
            .map(|(_, name)| name.clone())
    }
}

fn run(samples: &[SheetSample]) -> RunOf<'_> {
    RunOf {
        samples,
        groups_pass: &[],
        spike_in: false,
    }
}

fn fold_run(samples: &[SheetSample], tasks: Vec<Task>, running: bool) -> PipelineMap {
    stations(
        table(),
        &progress(tasks),
        &run(samples),
        running,
        sample_for_tag(samples),
    )
}

fn rows_of(
    samples: &[SheetSample],
    tasks: Vec<Task>,
    running: bool,
    id: &str,
) -> PipelineStationDetail {
    station_rows(
        table(),
        &progress(tasks),
        &run(samples),
        running,
        id,
        RowsWith {
            sample_for_tag: sample_for_tag(samples),
            log_of: |_: &Task| None,
            now: 0,
        },
    )
}

fn station<'a>(m: &'a PipelineMap, id: &str) -> &'a PipelineStation {
    m.stations
        .iter()
        .find(|s| s.id == id)
        .unwrap_or_else(|| panic!("{id} is not listed"))
}

fn names(detail: &PipelineStationDetail) -> Vec<String> {
    detail.rows.iter().map(|r| r.sample.clone()).collect()
}

const MACS3: &str = "BAM_PEAKS_CALL_QC_ANNOTATE_MACS3_HOMER:MACS3_CALLPEAK";
const CONSENSUS: &str = "BED_CONSENSUS_QUANTIFY_QC_BEDTOOLS_FEATURECOUNTS_DESEQ2";

#[test]
fn a_run_with_controls_takes_both_lines_and_counts_each_where_it_stops() {
    let samples = six();
    let m = fold_run(
        &samples,
        vec![
            task(MACS3, "K562_REP1", TaskState::Completed),
            task(MACS3, "K562_REP2", TaskState::Running),
            task(
                "PHANTOMPEAKQUALTOOLS",
                "K562_INPUT_REP1",
                TaskState::Completed,
            ),
        ],
        true,
    );
    assert_eq!(
        (m.line.as_str(), m.more_lines.clone()),
        ("samples", vec!["controls".to_owned()])
    );
    // MACS3 calls the four samples' peaks; the controls' line ends there.
    let macs3 = station(&m, "macs3");
    assert_eq!(
        (macs3.state, macs3.done, macs3.total, macs3.running),
        (State::Running, 1, 4, 1)
    );
    // Both lines stop from FastQC to the cross-correlation.
    for id in [
        "fastqc",
        "trimgalore",
        "bwa",
        "picard",
        "filtering",
        "picard_metrics",
        "bigwig",
        "crosscorrelation",
    ] {
        assert_eq!(station(&m, id).total, 6, "{id}");
    }
    assert_eq!(station(&m, "crosscorrelation").done, 1);
    // deepTools draws each sample's fingerprint against its control.
    assert_eq!(station(&m, "deeptools").total, 4);
    assert_eq!(station(&m, "homer").total, 4);
    // The antibody's shared regions, counts and DESeq2's check: once.
    for id in ["consensus", "featurecounts", "deseq2", "igv", "multiqc"] {
        let s = station(&m, id);
        assert_eq!((s.route, s.total), (Route::Stop, 1), "{id}");
    }
    let preseq = station(&m, "preseq");
    assert_eq!((preseq.route, preseq.state), (Route::Pass, State::NotInRun));
    assert!(m.stations.iter().all(|s| s.id != "chromap"));
    // The popups: every library where both lines stop, in the sheet's
    // order; the samples alone at MACS3.
    assert_eq!(
        names(&rows_of(&samples, vec![], true, "filtering")),
        [
            "K562_1",
            "K562_2",
            "GM12878_1",
            "GM12878_2",
            "K562_input",
            "GM12878_input"
        ]
    );
    assert_eq!(
        names(&rows_of(&samples, vec![], true, "macs3")),
        ["K562_1", "K562_2", "GM12878_1", "GM12878_2"]
    );
    // A control's separate files are one unit.
    let m = fold_run(
        &samples,
        vec![
            task(
                "FASTQ_ALIGN_BWA:BWA_MEM",
                "K562_INPUT_REP1_T1",
                TaskState::Completed,
            ),
            task(
                "FASTQ_ALIGN_BWA:BWA_MEM",
                "K562_INPUT_REP1_T2",
                TaskState::Running,
            ),
        ],
        true,
    );
    let bwa = station(&m, "bwa");
    assert_eq!((bwa.done, bwa.running, bwa.total), (0, 1, 6));
}

/// nf-core joins an antibody's peaks only with more than one sample, and
/// checks how they group with DESeq2 only with more than one group and a
/// group with replicates (`ext.when`): Nextflow writes no step for them
/// otherwise, so the map passes them rather than wait.
#[test]
fn stations_nf_core_skips_for_the_sheet_are_passed() {
    let route_of = |samples: &[SheetSample], id: &str| {
        let m = fold_run(samples, vec![], false);
        let s = station(&m, id);
        (s.route, s.total)
    };
    // Two groups with replicates: all three.
    let samples = six();
    for id in ["consensus", "featurecounts", "deseq2"] {
        assert_eq!(route_of(&samples, id), (Route::Stop, 1), "{id}");
    }
    // One group with replicates: no DESeq2.
    let one_group = vec![
        chip("K562_1", "K562", 1, "K562_input"),
        chip("K562_2", "K562", 2, "K562_input"),
        input("K562_input", "K562_INPUT"),
    ];
    assert_eq!(route_of(&one_group, "consensus"), (Route::Stop, 1));
    assert_eq!(route_of(&one_group, "featurecounts"), (Route::Stop, 1));
    assert_eq!(route_of(&one_group, "deseq2"), (Route::Pass, 0));
    // Two groups of one sample: shared regions, no DESeq2.
    let ones = vec![
        chip("K562_1", "K562", 1, "K562_input"),
        chip("GM12878_1", "GM12878", 1, "K562_input"),
        input("K562_input", "K562_INPUT"),
    ];
    assert_eq!(route_of(&ones, "consensus"), (Route::Stop, 1));
    assert_eq!(route_of(&ones, "deseq2"), (Route::Pass, 0));
    // One sample: neither.
    let one = vec![
        chip("K562_1", "K562", 1, "K562_input"),
        input("K562_input", "K562_INPUT"),
    ];
    for id in ["consensus", "featurecounts", "deseq2"] {
        assert_eq!(route_of(&one, id), (Route::Pass, 0), "{id}");
    }
    // The controls don't count as samples here.
    let with_two_controls = vec![
        chip("K562_1", "K562", 1, "K562_input"),
        input("K562_input", "K562_INPUT"),
        input("K562_input_2", "K562_INPUT"),
    ];
    assert_eq!(route_of(&with_two_controls, "consensus"), (Route::Pass, 0));
    // A passed station's state is "not in this run", never waiting.
    let m = fold_run(&one_group, vec![], true);
    assert_eq!(station(&m, "deseq2").state, State::NotInRun);
}

/// As on the ATAC map: Picard joins a sample's files, then marks copied
/// reads; BWA's alignment is sorted after it; Filtering ends with the
/// filtered file's index, straight after the filter for single-end reads
/// and after leaving out orphans for paired-end ones.
#[test]
fn picard_bwa_and_filtering_wait_for_their_last_step() {
    let samples = six();
    let done = |names: &[&str], id: &str| {
        let tasks = names
            .iter()
            .map(|n| task(n, "K562_REP1", TaskState::Completed))
            .collect();
        station(&fold_run(&samples, tasks, true), id).done
    };
    assert_eq!(done(&["PICARD_MERGESAMFILES"], "picard"), 0);
    assert_eq!(
        done(
            &[
                "PICARD_MERGESAMFILES",
                "BAM_MARKDUPLICATES_PICARD:PICARD_MARKDUPLICATES"
            ],
            "picard"
        ),
        1
    );
    assert_eq!(done(&["FASTQ_ALIGN_BWA:BWA_MEM"], "bwa"), 0);
    assert_eq!(
        done(
            &[
                "FASTQ_ALIGN_BWA:BWA_MEM",
                "FASTQ_ALIGN_BWA:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_SORT"
            ],
            "bwa"
        ),
        1
    );
    assert_eq!(
        done(&["BAM_FILTER_BAMTOOLS:BAMTOOLS_FILTER"], "filtering"),
        0
    );
    assert_eq!(
        done(
            &[
                "BAM_FILTER_BAMTOOLS:BAMTOOLS_FILTER",
                "BAM_FILTER_BAMTOOLS:SAMTOOLS_INDEX"
            ],
            "filtering"
        ),
        1
    );
    assert_eq!(
        done(
            &[
                "BAM_FILTER_BAMTOOLS:BAMTOOLS_FILTER",
                "BAM_FILTER_BAMTOOLS:SAMTOOLS_SORT",
                "BAM_FILTER_BAMTOOLS:BAM_REMOVE_ORPHANS"
            ],
            "filtering"
        ),
        0
    );
    assert_eq!(
        done(
            &[
                "BAM_FILTER_BAMTOOLS:BAMTOOLS_FILTER",
                "BAM_FILTER_BAMTOOLS:SAMTOOLS_SORT",
                "BAM_FILTER_BAMTOOLS:BAM_REMOVE_ORPHANS",
                "BAM_FILTER_BAMTOOLS:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_INDEX"
            ],
            "filtering"
        ),
        1
    );
}

/// The antibody's steps are tagged with its name: they are the study's.
/// Its annotation joins Shared regions, not HOMER; the plots of every
/// sample's peaks show at MACS3 and HOMER without counting.
#[test]
fn the_antibodys_steps_are_the_studys() {
    let samples = six();
    let tasks = vec![
        task(
            &format!("{CONSENSUS}:MACS3_CONSENSUS"),
            "CTCF",
            TaskState::Completed,
        ),
        task(
            &format!("{CONSENSUS}:HOMER_ANNOTATEPEAKS"),
            "CTCF",
            TaskState::Running,
        ),
        task(
            "BAM_PEAKS_CALL_QC_ANNOTATE_MACS3_HOMER:PLOT_MACS3_QC",
            "",
            TaskState::Running,
        ),
        task("INPUT_CHECK:SAMPLESHEET_CHECK", "", TaskState::Completed),
    ];
    let m = fold_run(&samples, tasks.clone(), true);
    let consensus = station(&m, "consensus");
    assert_eq!(
        (consensus.state, consensus.total, consensus.running),
        (State::Running, 1, 1)
    );
    assert_eq!(station(&m, "homer").running, 0);
    let macs3 = station(&m, "macs3");
    assert_eq!((macs3.state, macs3.total), (State::Running, 4));
    let fastq = station(&m, "fastq_in");
    assert_eq!((fastq.state, fastq.done, fastq.total), (State::Done, 1, 1));
    assert_eq!(names(&rows_of(&samples, tasks, true, "consensus")), [""]);
}

// ---- The run page's study rows, read from the map ------------------------------------

fn study_of(samples: &[SheetSample], tasks: Vec<Task>, running: bool, step: Study) -> Option<Step> {
    study_row(
        table(),
        &progress(tasks),
        &run(samples),
        running,
        step,
        sample_for_tag(samples),
    )
}

#[test]
fn the_study_rows_say_what_the_map_does() {
    let samples = six();
    let shared = task(
        &format!("{CONSENSUS}:MACS3_CONSENSUS"),
        "CTCF",
        TaskState::Completed,
    );
    // The shared regions made, their counts still to come: the row waits,
    // as featureCounts does on the map.
    assert_eq!(
        study_of(
            &samples,
            vec![shared.clone()],
            true,
            Study::ConsensusRegions
        ),
        Some(Step::Waiting)
    );
    let counted = vec![
        shared,
        task(
            &format!("{CONSENSUS}:SUBREAD_FEATURECOUNTS"),
            "CTCF",
            TaskState::Completed,
        ),
    ];
    assert_eq!(
        study_of(&samples, counted, true, Study::ConsensusRegions),
        Some(Step::Done)
    );
    assert_eq!(
        study_of(
            &samples,
            vec![task(
                &format!("{CONSENSUS}:DESEQ2_QC"),
                "CTCF",
                TaskState::Running
            )],
            true,
            Study::ComparingSamples
        ),
        Some(Step::Running)
    );
    assert_eq!(
        study_of(
            &samples,
            vec![task(
                "BAM_PEAKS_CALL_QC_ANNOTATE_MACS3_HOMER:PLOT_HOMER_ANNOTATEPEAKS",
                "",
                TaskState::Running
            )],
            true,
            Study::MakingReport
        ),
        Some(Step::Running)
    );
}

/// A row whose stations nf-core won't run for this sheet has no part in
/// the run: the page leaves it out rather than say it waits for ever.
#[test]
fn a_row_nf_core_wont_run_leaves_the_page() {
    let in_run = |samples: &[SheetSample], step| row_in_run(table(), &run(samples), step);
    let samples = six();
    assert!(in_run(&samples, Study::ConsensusRegions));
    assert!(in_run(&samples, Study::ComparingSamples));
    assert!(in_run(&samples, Study::MakingReport));
    let one_group = vec![
        chip("K562_1", "K562", 1, "K562_input"),
        chip("K562_2", "K562", 2, "K562_input"),
        input("K562_input", "K562_INPUT"),
    ];
    assert!(in_run(&one_group, Study::ConsensusRegions));
    assert!(!in_run(&one_group, Study::ComparingSamples));
    let one = vec![
        chip("K562_1", "K562", 1, "K562_input"),
        input("K562_input", "K562_INPUT"),
    ];
    assert!(!in_run(&one, Study::ConsensusRegions));
    assert!(!in_run(&one, Study::ComparingSamples));
    assert!(in_run(&one, Study::MakingReport));
    // The ATAC map's group tracks have no part without a merged group.
    let atac_ones = [&one[0]].map(|s| {
        let mut s = s.clone();
        let row = s.atac.as_mut().unwrap();
        row.assignment.antibody = None;
        row.assignment.control = None;
        s
    });
    assert!(!row_in_run(&ATACSEQ, &run(&atac_ones), Study::GroupTracks));
    assert!(row_in_run(&ATACSEQ, &run(&atac_ones), Study::MakingReport));
}

// ---- Property tests ------------------------------------------------------------------

fn any_task() -> impl Strategy<Value = Task> {
    const NAMES: &[&str] = &[
        "INPUT_CHECK:SAMPLESHEET_CHECK",
        "FASTQ_FASTQC_UMITOOLS_TRIMGALORE:FASTQC",
        "FASTQ_FASTQC_UMITOOLS_TRIMGALORE:TRIMGALORE",
        "FASTQ_ALIGN_BWA:BWA_MEM",
        "FASTQ_ALIGN_BWA:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_SORT",
        "PICARD_MERGESAMFILES",
        "BAM_MARKDUPLICATES_PICARD:PICARD_MARKDUPLICATES",
        "BAM_FILTER_BAMTOOLS:BAMTOOLS_FILTER",
        "BAM_FILTER_BAMTOOLS:SAMTOOLS_INDEX",
        "PICARD_COLLECTMULTIPLEMETRICS",
        "BAM_BEDGRAPH_BIGWIG_BEDTOOLS_UCSC:UCSC_BEDGRAPHTOBIGWIG",
        "DEEPTOOLS_PLOTFINGERPRINT",
        "PHANTOMPEAKQUALTOOLS",
        "MULTIQC_CUSTOM_PHANTOMPEAKQUALTOOLS",
        "BAM_PEAKS_CALL_QC_ANNOTATE_MACS3_HOMER:MACS3_CALLPEAK",
        "BAM_PEAKS_CALL_QC_ANNOTATE_MACS3_HOMER:FRIP_SCORE",
        "BAM_PEAKS_CALL_QC_ANNOTATE_MACS3_HOMER:HOMER_ANNOTATEPEAKS",
        "BAM_PEAKS_CALL_QC_ANNOTATE_MACS3_HOMER:PLOT_MACS3_QC",
        "BED_CONSENSUS_QUANTIFY_QC_BEDTOOLS_FEATURECOUNTS_DESEQ2:MACS3_CONSENSUS",
        "BED_CONSENSUS_QUANTIFY_QC_BEDTOOLS_FEATURECOUNTS_DESEQ2:SUBREAD_FEATURECOUNTS",
        "BED_CONSENSUS_QUANTIFY_QC_BEDTOOLS_FEATURECOUNTS_DESEQ2:DESEQ2_QC",
        "IGV",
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
            Just("GM12878_REP1"),
            Just("K562_INPUT_REP1"),
            Just("K562_INPUT_REP1_T2"),
            Just("GM12878_INPUT_REP1"),
            Just("CTCF"),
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

/// Any sheet of one antibody: one to three groups of one to three samples,
/// and one or two controls.
fn any_sheet() -> impl Strategy<Value = Vec<SheetSample>> {
    (proptest::collection::vec(1usize..4, 1..4), 1usize..3).prop_map(|(groups, controls)| {
        let mut out = Vec::new();
        for (g, size) in groups.iter().enumerate() {
            for r in 1..=*size {
                let name = format!("G{g}_{r}");
                out.push(chip(&name, &format!("G{g}"), r as u32, "C0"));
            }
        }
        for c in 0..controls {
            out.push(input(&format!("C{c}"), &format!("C{c}_INPUT")));
        }
        out
    })
}

proptest! {
    /// For any mix of the two lines' steps: a station's done count never
    /// passes its total, its state follows its counts, and its popup has a
    /// row for each unit it counts (one more at most, for a step of the
    /// whole study at a station of samples), its done rows the map's.
    #[test]
    fn both_lines_count_their_units(
        tasks in proptest::collection::vec(any_task(), 0..40),
        running in any::<bool>(),
    ) {
        let samples = six();
        let m = fold_run(&samples, tasks.clone(), running);
        for s in &m.stations {
            prop_assert!(s.done <= s.total, "{}: {} of {}", s.id, s.done, s.total);
            prop_assert_eq!(s.state == State::Failed, !s.failed.is_empty(), "{}", s.id);
            if s.state != State::Failed {
                prop_assert_eq!(s.state == State::Running, s.running > 0, "{}", s.id);
            }
            if !running {
                prop_assert_eq!(s.running, 0);
            }
            let study = CHIPSEQ.study.contains(&s.id.as_str()) || s.id == "report_final";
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

    /// A control is never one of the units of a station only the samples'
    /// line stops at (deepTools, MACS3, HOMER), unless a step there ran
    /// for it; and it is one of every station both lines stop at.
    #[test]
    fn a_control_counts_only_where_its_line_stops(
        tasks in proptest::collection::vec(any_task(), 0..40),
        running in any::<bool>(),
    ) {
        let samples = six();
        let for_tag = sample_for_tag(&samples);
        for id in ["deeptools", "macs3", "homer"] {
            let rows = names(&rows_of(&samples, tasks.clone(), running, id));
            for control in ["K562_input", "GM12878_input"] {
                let ran = tasks.iter().any(|t| {
                    place(table(), &t.process) == Some(Place::Station(id))
                        && t.tag.as_deref().and_then(&for_tag).as_deref() == Some(control)
                });
                prop_assert_eq!(rows.iter().any(|r| r == control), ran, "{} at {}", control, id);
            }
        }
        for id in ["fastqc", "bwa", "picard", "filtering", "bigwig", "crosscorrelation"] {
            let rows = names(&rows_of(&samples, tasks.clone(), running, id));
            prop_assert!(rows.iter().any(|r| r == "K562_input"), "{}", id);
            prop_assert!(rows.iter().any(|r| r == "GM12878_input"), "{}", id);
        }
    }

    /// For any sheet, the stations nf-core runs only for some sheets are
    /// stops exactly as its own rule says, in plain words: shared regions
    /// and their counts with more than one sample, DESeq2's check with two
    /// groups or more and one of them with two samples or more; and a study
    /// row has a part in the run exactly when one of its stations does.
    #[test]
    fn the_sheet_decides_the_antibodys_stations(samples in any_sheet()) {
        let ips: Vec<&SheetSample> = samples.iter().filter(|s| !is_control(s)).collect();
        let mut sizes: BTreeMap<String, usize> = BTreeMap::new();
        for s in &ips {
            *sizes.entry(s.atac.as_ref().unwrap().pipeline_group.clone()).or_default() += 1;
        }
        let shared = ips.len() > 1;
        let deseq2 = sizes.len() >= 2 && sizes.values().any(|n| *n >= 2);
        let m = fold_run(&samples, vec![], false);
        let stop = |id: &str| station(&m, id).route == Route::Stop;
        prop_assert_eq!(stop("consensus"), shared);
        prop_assert_eq!(stop("featurecounts"), shared);
        prop_assert_eq!(stop("deseq2"), deseq2);
        let r = run(&samples);
        prop_assert_eq!(row_in_run(table(), &r, Study::ConsensusRegions), shared);
        prop_assert_eq!(row_in_run(table(), &r, Study::ComparingSamples), deseq2);
        prop_assert!(row_in_run(table(), &r, Study::MakingReport));
    }

    /// Each study row the map reads says what the popup rows of the units
    /// it covers say: failed if one of them failed, running if one runs,
    /// done only when every one is done or reused.
    #[test]
    fn each_study_row_says_what_its_units_do(
        tasks in proptest::collection::vec(any_task(), 0..40),
        running in any::<bool>(),
    ) {
        let samples = six();
        let m = fold_run(&samples, tasks.clone(), running);
        for (step, parts) in CHIPSEQ.rows {
            let mut covered = Vec::new();
            for (id, part) in *parts {
                let Some(s) = m.stations.iter().find(|s| s.id == *id) else { continue };
                if s.route != Route::Stop {
                    continue;
                }
                let rows = rows_of(&samples, tasks.clone(), running, id).rows;
                covered.extend(rows.into_iter().filter(|r| match part {
                    Part::All => {
                        CHIPSEQ.study.contains(id)
                            || !r.sample.is_empty()
                            || matches!(r.state, Row::Failed | Row::Running | Row::TryingAgain)
                    }
                    Part::Groups => false,
                    Part::Study => r.sample.is_empty() && !CHIPSEQ.study.contains(id),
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
            prop_assert_eq!(study_of(&samples, tasks.clone(), running, *step), want, "{:?}", step);
        }
    }
}

// ---- The study's own steps at stations of samples --------------------------------------

/// The real run's end: the plots of every sample's peaks at MACS3 and HOMER
/// finished, IGV and MultiQC too, while their rows and Making the report
/// said waiting: the study's own step there has none of the station's own
/// steps, so it never counted as done.
#[test]
fn the_studys_plots_are_done_once_they_finish() {
    let samples = six();
    let mut tasks: Vec<Task> = ["K562_REP1", "K562_REP2", "GM12878_REP1", "GM12878_REP2"]
        .iter()
        .flat_map(|tag| {
            [
                task(MACS3, tag, TaskState::Completed),
                task(
                    "BAM_PEAKS_CALL_QC_ANNOTATE_MACS3_HOMER:HOMER_ANNOTATEPEAKS",
                    tag,
                    TaskState::Completed,
                ),
            ]
        })
        .collect();
    tasks.extend([
        task(
            "BAM_PEAKS_CALL_QC_ANNOTATE_MACS3_HOMER:PLOT_MACS3_QC",
            "",
            TaskState::Completed,
        ),
        task(
            "BAM_PEAKS_CALL_QC_ANNOTATE_MACS3_HOMER:PLOT_HOMER_ANNOTATEPEAKS",
            "",
            TaskState::Completed,
        ),
        task("IGV", "", TaskState::Completed),
        task("MULTIQC", "", TaskState::Completed),
    ]);
    for id in ["macs3", "homer"] {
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

fn any_finished_task() -> impl Strategy<Value = Task> {
    (any_task(), any::<bool>()).prop_map(|(mut t, cached)| {
        t.state = if cached {
            TaskState::Cached
        } else {
            TaskState::Completed
        };
        t.retried = false;
        t
    })
}

proptest! {
    /// Once every step has finished, the study's own row at a station of
    /// samples reads done, and Making the report is done once IGV and
    /// MultiQC are.
    #[test]
    fn finished_study_steps_read_done(
        tasks in proptest::collection::vec(any_finished_task(), 0..40),
    ) {
        let samples = six();
        for id in ["macs3", "homer"] {
            let rows = rows_of(&samples, tasks.clone(), false, id).rows;
            if let Some(study) = rows.iter().find(|r| r.sample.is_empty()) {
                prop_assert!(matches!(study.state, Row::Done | Row::Reused), "{}: {:?}", id, study.state);
            }
        }
        let mut with_report = tasks;
        with_report.push(task("IGV", "", TaskState::Completed));
        with_report.push(task("MULTIQC", "", TaskState::Completed));
        prop_assert_eq!(
            study_of(&samples, with_report, false, Study::MakingReport),
            Some(Step::Done)
        );
    }
}

/// The shrunk counterexample `finished_study_steps_read_done` found with
/// the fix switched off: one finished step at MACS3 with no sample's tag
/// (FRiP's, here untagged) made the study's row there, which read
/// waiting for ever. It reads done.
#[test]
fn an_untagged_finished_step_at_macs3_reads_done() {
    let tasks = vec![task(
        "BAM_PEAKS_CALL_QC_ANNOTATE_MACS3_HOMER:FRIP_SCORE",
        "",
        TaskState::Completed,
    )];
    let rows = rows_of(&six(), tasks, false, "macs3").rows;
    let study = rows
        .iter()
        .find(|r| r.sample.is_empty())
        .expect("the study's row");
    assert_eq!(study.state, Row::Done);
}

// ---- A step that failed before it started ---------------------------------------------

/// The real run's first attempt: the server couldn't fetch MACS3's image,
/// so no MACS3 step ever started and the map marked nothing.
fn image_failure(step: &str, sample: Option<&str>) -> sandhill_proto::PipelineFailure {
    sandhill_proto::PipelineFailure {
        kind: sandhill_proto::PipelineFailureKind::Network,
        sample: sample.map(str::to_owned),
        step: Some(step.into()),
        tool: Some("MACS3".into()),
        message: "This server couldn't fetch the image for MACS3.".into(),
        advice: String::new(),
        actions: Vec::new(),
        step_log: None,
        file: None,
        reason: None,
        image: Some("docker://community.wave.seqera.io/library/macs3".into()),
    }
}

fn with_failures(tasks: Vec<Task>, failures: Vec<sandhill_proto::PipelineFailure>) -> Progress {
    let mut p = progress(tasks);
    p.failures = failures;
    p.stage = sandhill_proto::PipelineStage::Failed;
    p
}

fn map_of(samples: &[SheetSample], p: &Progress, running: bool) -> PipelineMap {
    stations(table(), p, &run(samples), running, sample_for_tag(samples))
}

fn popup_of(
    samples: &[SheetSample],
    p: &Progress,
    running: bool,
    id: &str,
) -> PipelineStationDetail {
    station_rows(
        table(),
        p,
        &run(samples),
        running,
        id,
        RowsWith {
            sample_for_tag: sample_for_tag(samples),
            log_of: |_: &Task| None,
            now: 0,
        },
    )
}

#[test]
fn a_step_that_never_started_turns_its_station_red() {
    let samples = six();
    let filtered = vec![
        task(
            "BAM_FILTER_BAMTOOLS:BAMTOOLS_FILTER",
            "K562_REP1",
            TaskState::Completed,
        ),
        task(
            "BAM_FILTER_BAMTOOLS:SAMTOOLS_INDEX",
            "K562_REP1",
            TaskState::Completed,
        ),
    ];
    // No sample named: MACS3 failed for every sample it serves.
    let p = with_failures(
        filtered.clone(),
        vec![image_failure("MACS3_CALLPEAK", None)],
    );
    let m = map_of(&samples, &p, false);
    let macs3 = station(&m, "macs3");
    assert_eq!(macs3.state, State::Failed);
    // Named in the map's order, as for a step that failed while it ran.
    assert_eq!(macs3.failed, ["GM12878_1", "GM12878_2", "K562_1", "K562_2"]);
    let rows = popup_of(&samples, &p, false, "macs3").rows;
    assert_eq!(rows.len(), 4);
    assert!(
        rows.iter()
            .all(|r| r.state == Row::Failed && r.seconds.is_none() && r.log.is_none())
    );
    // The other stations as they were.
    assert_eq!(station(&m, "filtering").state, State::PartDone);
    assert_eq!(station(&m, "homer").state, State::Waiting);
    // A failure naming its sample fails that sample alone.
    let p = with_failures(
        filtered.clone(),
        vec![image_failure("MACS3_CALLPEAK", Some("K562_2"))],
    );
    let m = map_of(&samples, &p, false);
    assert_eq!(station(&m, "macs3").failed, ["K562_2"]);
    // A step that ran shows its own state, not the failure's.
    let mut ran = filtered;
    ran.push(task(MACS3, "K562_REP1", TaskState::Completed));
    let p = with_failures(ran, vec![image_failure("MACS3_CALLPEAK", None)]);
    let m = map_of(&samples, &p, false);
    assert_ne!(station(&m, "macs3").state, State::Failed);
    // A study station's step fails the study.
    let p = with_failures(vec![], vec![image_failure("MULTIQC", None)]);
    let m = map_of(&samples, &p, false);
    assert_eq!(station(&m, "multiqc").failed, ["the study"]);
    assert_eq!(
        study_row(
            table(),
            &p,
            &run(&samples),
            false,
            Study::MakingReport,
            sample_for_tag(&samples)
        ),
        Some(Step::Failed)
    );
}

// ---- After Continue: the last known states ------------------------------------------

/// The real run's Continue and Try Again: the map was all waiting for 15
/// to 40 seconds until Nextflow reported the steps it reused. The record
/// keeps the earlier attempts' finished steps; the map reads them for a
/// unit until Nextflow reports anything for it.
#[test]
fn after_continue_the_map_keeps_its_last_known_states() {
    let folder = crate::quick::test_common::tempdir().unwrap();
    let project = folder.path();
    std::fs::create_dir_all(project.join(".sandhill/pipeline")).unwrap();
    let row = |hash: &str, process: &str, tag: &str, status: &str| {
        format!(
            "{{\"hash\":\"{hash}\",\"process\":\"NFCORE_CHIPSEQ:CHIPSEQ:{process}\",\"tag\":\"{tag}\",\"status\":\"{status}\",\"exit\":0,\"attempt\":1}}"
        )
    };
    let named = |process: &str, tag: &str| {
        format!("{{\"process\":\"NFCORE_CHIPSEQ:CHIPSEQ:{process}\",\"tag\":\"{tag}\"}}")
    };
    let lines = [
        "1\treset\t\t".to_owned(),
        "1\tbegin\t\t".to_owned(),
        format!(
            "2\ttask\taa/000001\t{}",
            row(
                "aa/000001",
                "FASTQ_ALIGN_BWA:BWA_MEM",
                "K562_REP1_T1",
                "COMPLETED"
            )
        ),
        format!(
            "2\ttask\taa/000002\t{}",
            row(
                "aa/000002",
                "FASTQ_ALIGN_BWA:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_SORT",
                "K562_REP1_T1",
                "COMPLETED"
            )
        ),
        format!(
            "3\ttask\taa/000003\t{}",
            row(
                "aa/000003",
                "FASTQ_ALIGN_BWA:BWA_MEM",
                "K562_REP2_T1",
                "ABORTED"
            )
        ),
        "4\tstage\tstopped\t".to_owned(),
        // Continue Finding Peaks: nothing reported yet.
        "5\tbegin\t\t".to_owned(),
        "5\tstage\trunning\t".to_owned(),
    ];
    let progress_file = project.join(".sandhill/pipeline/progress.tsv");
    std::fs::write(&progress_file, lines.join("\n") + "\n").unwrap();
    let p = super::super::events::read_progress(project).unwrap();
    assert!(p.tasks.is_empty());
    assert_eq!(p.before.len(), 2, "the finished steps, not the stopped one");
    let samples = six();
    let m = map_of(&samples, &p, true);
    let bwa = station(&m, "bwa");
    assert_eq!((bwa.done, bwa.total), (1, 6), "its last known count");
    let rows = popup_of(&samples, &p, true, "bwa").rows;
    assert_eq!(rows[0].state, Row::Done);
    assert_eq!(rows[1].state, Row::Waiting, "stopped there: it runs again");
    // Nextflow reports BWA reused for K562_REP1 (its steps cached), and
    // K562_REP2 running again.
    let more = [
        format!(
            "6\tcached\taa/000001\t{}",
            named("FASTQ_ALIGN_BWA:BWA_MEM", "K562_REP1_T1")
        ),
        format!(
            "6\tcached\taa/000002\t{}",
            named(
                "FASTQ_ALIGN_BWA:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_SORT",
                "K562_REP1_T1"
            )
        ),
        format!(
            "7\tsubmitted\tbb/000003\t{}",
            named("FASTQ_ALIGN_BWA:BWA_MEM", "K562_REP2_T1")
        ),
    ];
    std::fs::write(
        &progress_file,
        lines.join("\n") + "\n" + &more.join("\n") + "\n",
    )
    .unwrap();
    let p = super::super::events::read_progress(project).unwrap();
    let rows = popup_of(&samples, &p, true, "bwa").rows;
    assert_eq!(rows[0].state, Row::Reused);
    assert_eq!(rows[1].state, Row::Running);
    // A new start forgets the earlier attempts.
    std::fs::write(
        &progress_file,
        lines.join("\n") + "\n9\treset\t\t\n9\tbegin\t\t\n",
    )
    .unwrap();
    assert!(
        super::super::events::read_progress(project)
            .unwrap()
            .before
            .is_empty()
    );
}

fn any_failure() -> impl Strategy<Value = sandhill_proto::PipelineFailure> {
    (
        prop_oneof![
            Just("MACS3_CALLPEAK"),
            Just("PHANTOMPEAKQUALTOOLS"),
            Just("FRIP_SCORE"),
            Just("DESEQ2_QC"),
            Just("MULTIQC"),
            Just("SOMETHING_NEW"),
        ],
        prop_oneof![Just(None), Just(Some("K562_1")), Just(Some("K562_input")),],
    )
        .prop_map(|(step, sample)| image_failure(step, sample))
}

proptest! {
    /// For any mix of steps and failures: a station is failed exactly when
    /// its popup has a failed row, for the same units; and a failure naming
    /// a step no task ran turns that step's station red.
    #[test]
    fn the_map_and_its_popups_agree_on_failures(
        tasks in proptest::collection::vec(any_task(), 0..30),
        failures in proptest::collection::vec(any_failure(), 0..3),
        running in any::<bool>(),
    ) {
        let samples = six();
        let p = with_failures(tasks.clone(), failures.clone());
        let m = map_of(&samples, &p, running);
        for s in &m.stations {
            let rows = popup_of(&samples, &p, running, &s.id).rows;
            let mut failed: Vec<String> = rows
                .iter()
                .filter(|r| r.state == Row::Failed)
                .map(|r| if r.sample.is_empty() { "the study".to_owned() } else { r.sample.clone() })
                .collect();
            failed.sort();
            let mut said = s.failed.clone();
            said.sort();
            prop_assert_eq!(&said, &failed, "{}", s.id);
            prop_assert_eq!(s.state == State::Failed, !s.failed.is_empty(), "{}", s.id);
        }
        for f in &failures {
            let step = f.step.as_deref().unwrap();
            let ran = tasks.iter().any(|t| t.process.rsplit(':').next() == Some(step));
            let Some(id) = station_of_step(table(), step, &run(&samples)) else { continue };
            if !ran && station(&m, id).route == Route::Stop {
                prop_assert_eq!(station(&m, id).state, State::Failed, "{} at {}", step, id);
            }
        }
    }

    /// Keeping the earlier attempts' steps never changes a unit Nextflow has
    /// reported anything for in this attempt: its popup row reads as it
    /// would with nothing kept.
    #[test]
    fn earlier_steps_never_change_a_reported_unit(
        tasks in proptest::collection::vec(any_task(), 0..30),
        earlier in proptest::collection::vec(any_finished_task(), 0..30),
        running in any::<bool>(),
    ) {
        let samples = six();
        let now = progress(tasks);
        let mut kept = progress(Vec::new());
        kept.tasks = now.tasks.clone();
        kept.before = earlier
            .into_iter()
            .enumerate()
            .map(|(i, t)| (format!("before-{i:04}"), t))
            .collect();
        let for_tag = sample_for_tag(&samples);
        for s in &map_of(&samples, &now, running).stations {
            let plain = popup_of(&samples, &now, running, &s.id).rows;
            let with = popup_of(&samples, &kept, running, &s.id).rows;
            for row in &plain {
                let reported = now.tasks.values().any(|t| {
                    place(table(), &t.process) == Some(Place::Station(s.id.as_str()))
                        && t.tag.as_deref().and_then(&for_tag).unwrap_or_default() == row.sample
                });
                if reported {
                    let other = with.iter().find(|r| r.sample == row.sample);
                    prop_assert_eq!(other.map(|r| r.state), Some(row.state), "{} {}", s.id, row.sample);
                }
            }
        }
    }
}
