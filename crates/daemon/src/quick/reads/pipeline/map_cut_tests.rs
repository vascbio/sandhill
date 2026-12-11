//! The CUT&RUN and CUT&Tag map (`docs/design/metro-map-plan.md`, phase 5):
//! Sandhill's own map of nf-core/cutandrun and its table, against the pin's
//! steps; the two lines, each sample's and each control's; the stations the
//! run's sheet and settings decide (the spike-in, SEACR or MACS2, the
//! duplicates removed from the controls only, the comparison and the merged
//! peaks); the reads' mark; and the study rows read from the map.

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use sandhill_proto::{
    AtacAssignment, AtacSample, ChipControlKind, PipelineStationRoute as Route,
    PipelineStationRowState as Row, PipelineStationState as State, PipelineStepState as Step,
    PipelineStudyStep as Study,
};

use super::super::events::{Progress, Task, TaskState};
use super::super::{CUT_PIN, SheetSample, cutrun};
use super::*;

const PIN_STEPS: &str = "nf-core-cutandrun-3.3.0dev-steps.txt";
const REAL_RUN: &str = "nf-core-cutandrun-3.3.0dev-tutorial-run.txt";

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
    &CUTANDRUN_MAP
}

fn table() -> &'static Table {
    &CUTANDRUN
}

// ---- The map, its pin and its table -----------------------------------------

#[test]
fn the_map_and_its_list_are_of_the_pinned_commit() {
    assert_eq!(
        map().commit,
        CUT_PIN.commit,
        "the map file is of another commit"
    );
    assert_eq!(map().release, CUT_PIN.release);
    assert_eq!(map().pipeline, CUT_PIN.name);
    let (commit, names) = list(PIN_STEPS).expect("the pin's list of every step");
    assert_eq!(commit, CUT_PIN.commit);
    assert_eq!(names.len(), 110);
}

/// Where each of the pin's 110 steps belongs, written out for itself and
/// not by the table's rules: the same tool names (`AWK`, `SAMTOOLS_SORT`,
/// `PICARD_MARKDUPLICATES`) run in many subworkflows, and the table takes
/// the first rule that fits.
const EVERY_STEP: &[(&str, &str)] = &[
    (
        "ALIGN_BOWTIE2:BAM_SORT_STATS_SAMTOOLS:BAM_STATS_SAMTOOLS:SAMTOOLS_FLAGSTAT",
        "bowtie2",
    ),
    (
        "ALIGN_BOWTIE2:BAM_SORT_STATS_SAMTOOLS:BAM_STATS_SAMTOOLS:SAMTOOLS_IDXSTATS",
        "bowtie2",
    ),
    (
        "ALIGN_BOWTIE2:BAM_SORT_STATS_SAMTOOLS:BAM_STATS_SAMTOOLS:SAMTOOLS_STATS",
        "bowtie2",
    ),
    (
        "ALIGN_BOWTIE2:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_INDEX",
        "bowtie2",
    ),
    (
        "ALIGN_BOWTIE2:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_SORT",
        "bowtie2",
    ),
    (
        "ALIGN_BOWTIE2:BAM_SORT_STATS_SAMTOOLS_SPIKEIN:BAM_STATS_SAMTOOLS:SAMTOOLS_FLAGSTAT",
        "spikein",
    ),
    (
        "ALIGN_BOWTIE2:BAM_SORT_STATS_SAMTOOLS_SPIKEIN:BAM_STATS_SAMTOOLS:SAMTOOLS_IDXSTATS",
        "spikein",
    ),
    (
        "ALIGN_BOWTIE2:BAM_SORT_STATS_SAMTOOLS_SPIKEIN:BAM_STATS_SAMTOOLS:SAMTOOLS_STATS",
        "spikein",
    ),
    (
        "ALIGN_BOWTIE2:BAM_SORT_STATS_SAMTOOLS_SPIKEIN:SAMTOOLS_INDEX",
        "spikein",
    ),
    (
        "ALIGN_BOWTIE2:BAM_SORT_STATS_SAMTOOLS_SPIKEIN:SAMTOOLS_SORT",
        "spikein",
    ),
    ("ALIGN_BOWTIE2:BOWTIE2_SPIKEIN_ALIGN", "spikein"),
    ("ALIGN_BOWTIE2:BOWTIE2_TARGET_ALIGN", "bowtie2"),
    ("AWK_EXTRACT_SUMMITS", "seacr"),
    ("AWK_NAME_PEAK_BED", "peak_checks"),
    ("CAT_FASTQ", "cat_fastq"),
    ("CONSENSUS_PEAKS:AWK", "consensus"),
    ("CONSENSUS_PEAKS:BEDTOOLS_MERGE", "consensus"),
    ("CONSENSUS_PEAKS:SORT", "consensus"),
    ("CONSENSUS_PEAKS_ALL:AWK", "consensus"),
    ("CONSENSUS_PEAKS_ALL:BEDTOOLS_MERGE", "consensus"),
    ("CONSENSUS_PEAKS_ALL:SORT", "consensus"),
    (
        "DEDUPLICATE_LINEAR:BAM_SORT_STATS_SAMTOOLS:BAM_STATS_SAMTOOLS:SAMTOOLS_FLAGSTAT",
        "dedup",
    ),
    (
        "DEDUPLICATE_LINEAR:BAM_SORT_STATS_SAMTOOLS:BAM_STATS_SAMTOOLS:SAMTOOLS_IDXSTATS",
        "dedup",
    ),
    (
        "DEDUPLICATE_LINEAR:BAM_SORT_STATS_SAMTOOLS:BAM_STATS_SAMTOOLS:SAMTOOLS_STATS",
        "dedup",
    ),
    (
        "DEDUPLICATE_LINEAR:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_INDEX",
        "dedup",
    ),
    (
        "DEDUPLICATE_LINEAR:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_SORT",
        "dedup",
    ),
    ("DEDUPLICATE_LINEAR:BEDTOOLS_BAMTOBED", "dedup"),
    ("DEDUPLICATE_LINEAR:FIND_UNIQUE_READS", "dedup"),
    ("DEDUPLICATE_LINEAR:SAMTOOLS_SORT", "dedup"),
    ("DEDUPLICATE_LINEAR:SAMTOOLS_VIEW", "dedup"),
    (
        "DEDUPLICATE_PICARD:BAM_SORT_STATS_SAMTOOLS:BAM_STATS_SAMTOOLS:SAMTOOLS_FLAGSTAT",
        "dedup",
    ),
    (
        "DEDUPLICATE_PICARD:BAM_SORT_STATS_SAMTOOLS:BAM_STATS_SAMTOOLS:SAMTOOLS_IDXSTATS",
        "dedup",
    ),
    (
        "DEDUPLICATE_PICARD:BAM_SORT_STATS_SAMTOOLS:BAM_STATS_SAMTOOLS:SAMTOOLS_STATS",
        "dedup",
    ),
    (
        "DEDUPLICATE_PICARD:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_INDEX",
        "dedup",
    ),
    (
        "DEDUPLICATE_PICARD:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_SORT",
        "dedup",
    ),
    ("DEDUPLICATE_PICARD:PICARD_MARKDUPLICATES", "dedup"),
    ("DEEPTOOLS_COMPUTEMATRIX_GENE", "heatmaps"),
    ("DEEPTOOLS_COMPUTEMATRIX_GENE_ALL", "heatmaps"),
    ("DEEPTOOLS_COMPUTEMATRIX_PEAKS", "heatmaps"),
    ("DEEPTOOLS_PLOTHEATMAP_GENE", "heatmaps"),
    ("DEEPTOOLS_PLOTHEATMAP_GENE_ALL", "heatmaps"),
    ("DEEPTOOLS_PLOTHEATMAP_PEAKS", "heatmaps"),
    ("DEEPTOOLS_QC:DEEPTOOLS_MULTIBAMSUMMARY", "correlation"),
    ("DEEPTOOLS_QC:DEEPTOOLS_PLOTCORRELATION", "correlation"),
    ("DEEPTOOLS_QC:DEEPTOOLS_PLOTFINGERPRINT", "deeptools"),
    ("DEEPTOOLS_QC:DEEPTOOLS_PLOTPCA", "correlation"),
    ("EXTRACT_BT2_SPIKEIN_META:AWK", "spikein"),
    ("EXTRACT_BT2_SPIKEIN_META:AWK_SCRIPT", "spikein"),
    ("EXTRACT_BT2_TARGET_META:AWK", "bowtie2"),
    ("EXTRACT_BT2_TARGET_META:AWK_SCRIPT", "bowtie2"),
    ("EXTRACT_FRAGMENTS:AWK", "fraglen"),
    ("EXTRACT_FRAGMENTS:BEDTOOLS_BAMTOBED", "fraglen"),
    ("EXTRACT_FRAGMENTS:CUT", "fraglen"),
    ("EXTRACT_FRAGMENTS:SAMTOOLS_SORT", "fraglen"),
    ("EXTRACT_PICARD_DUP_META:AWK", "picard"),
    ("EXTRACT_PICARD_DUP_META:AWK_SCRIPT", "picard"),
    ("FASTQC_TRIMGALORE:FASTQC", "fastqc"),
    ("FASTQC_TRIMGALORE:TRIMGALORE", "trimgalore"),
    (
        "FILTER_READS:BAM_STATS_SAMTOOLS:SAMTOOLS_FLAGSTAT",
        "filtering",
    ),
    (
        "FILTER_READS:BAM_STATS_SAMTOOLS:SAMTOOLS_IDXSTATS",
        "filtering",
    ),
    (
        "FILTER_READS:BAM_STATS_SAMTOOLS:SAMTOOLS_STATS",
        "filtering",
    ),
    ("FILTER_READS:SAMTOOLS_INDEX", "filtering"),
    ("FILTER_READS:SAMTOOLS_SORT", "filtering"),
    ("FILTER_READS:SAMTOOLS_VIEW", "filtering"),
    ("FRAG_LEN_HIST", "fraglen"),
    ("IGV_SESSION", "igv"),
    ("MACS2_CALLPEAK_IGG", "macs2"),
    ("MACS2_CALLPEAK_NOIGG", "macs2"),
    (
        "MARK_DUPLICATES_PICARD:BAM_SORT_STATS_SAMTOOLS:BAM_STATS_SAMTOOLS:SAMTOOLS_FLAGSTAT",
        "picard",
    ),
    (
        "MARK_DUPLICATES_PICARD:BAM_SORT_STATS_SAMTOOLS:BAM_STATS_SAMTOOLS:SAMTOOLS_IDXSTATS",
        "picard",
    ),
    (
        "MARK_DUPLICATES_PICARD:BAM_SORT_STATS_SAMTOOLS:BAM_STATS_SAMTOOLS:SAMTOOLS_STATS",
        "picard",
    ),
    (
        "MARK_DUPLICATES_PICARD:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_INDEX",
        "picard",
    ),
    (
        "MARK_DUPLICATES_PICARD:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_SORT",
        "picard",
    ),
    ("MARK_DUPLICATES_PICARD:PICARD_MARKDUPLICATES", "picard"),
    ("MULTIQC", "multiqc"),
    ("PEAK_QC:BEDTOOLS_INTERSECT", "peak_checks"),
    ("PEAK_QC:CALCULATE_PEAK_REPROD", "peak_checks"),
    ("PEAK_QC:CONSENSUS_PEAK_COUNTS", "consensus"),
    ("PEAK_QC:CUT_CALC_REPROD", "peak_checks"),
    ("PEAK_QC:PEAK_FRIP", "peak_checks"),
    ("PEAK_QC:PLOT_CONSENSUS_PEAKS", "peak_checks"),
    ("PEAK_QC:PRIMARY_PEAK_COUNTS", "peak_checks"),
    ("PEAK_TO_BED", "macs2"),
    ("PREPARE_GENOME:ANNOTATION_BEDTOOLS_SORT", "reference"),
    ("PREPARE_GENOME:BLACKLIST_AWK", "reference"),
    ("PREPARE_GENOME:BLACKLIST_BEDTOOLS_COMPLEMENT", "reference"),
    ("PREPARE_GENOME:BLACKLIST_BEDTOOLS_INTERSECT", "reference"),
    ("PREPARE_GENOME:BLACKLIST_BEDTOOLS_SORT", "reference"),
    ("PREPARE_GENOME:BOWTIE2_BUILD_SPIKEIN", "reference"),
    ("PREPARE_GENOME:BOWTIE2_BUILD_TARGET", "reference"),
    ("PREPARE_GENOME:GTF2BED", "reference"),
    ("PREPARE_GENOME:GUNZIP_BED", "reference"),
    ("PREPARE_GENOME:GUNZIP_FASTA", "reference"),
    ("PREPARE_GENOME:GUNZIP_GTF", "reference"),
    ("PREPARE_GENOME:GUNZIP_SPIKEIN_FASTA", "reference"),
    ("PREPARE_GENOME:SAMTOOLS_FAIDX", "reference"),
    ("PREPARE_GENOME:SPIKEIN_CHROMSIZES", "reference"),
    ("PREPARE_GENOME:TABIX_BGZIPTABIX", "reference"),
    ("PREPARE_GENOME:TARGET_CHROMSIZES", "reference"),
    ("PREPARE_GENOME:UNTAR_INDEX_SPIKEIN", "reference"),
    ("PREPARE_GENOME:UNTAR_INDEX_TARGET", "reference"),
    ("PREPARE_PEAKCALLING:BEDTOOLS_GENOMECOV", "bigwig"),
    ("PREPARE_PEAKCALLING:BEDTOOLS_SORT", "bigwig"),
    ("PREPARE_PEAKCALLING:DEEPTOOLS_BAMCOVERAGE", "bigwig"),
    ("PREPARE_PEAKCALLING:UCSC_BEDCLIP", "bigwig"),
    ("PREPARE_PEAKCALLING:UCSC_BEDGRAPHTOBIGWIG", "bigwig"),
    ("PRESEQ_LCEXTRAP", "preseq"),
    ("SAMTOOLS_CUSTOMVIEW", "fraglen"),
    ("SEACR_CALLPEAK_IGG", "seacr"),
    ("SEACR_CALLPEAK_NOIGG", "seacr"),
];

#[test]
fn every_step_the_pin_can_run_has_its_own_place() {
    let (_, names) = list(PIN_STEPS).unwrap();
    assert_eq!(names.len(), EVERY_STEP.len());
    for name in &names {
        let tail = name.strip_prefix("NFCORE_CUTANDRUN:CUTANDRUN:").unwrap();
        let want = EVERY_STEP
            .iter()
            .find(|(step, _)| *step == tail)
            .map(|(_, id)| *id)
            .unwrap_or_else(|| panic!("{tail} isn't written out"));
        let got = match place(table(), name) {
            Some(Place::Station(id)) => id,
            Some(Place::Reference) => "reference",
            None => "nowhere",
        };
        assert_eq!(got, want, "{tail}");
    }
}

#[test]
fn every_step_a_station_needs_is_a_step_of_the_pin() {
    let (_, names) = list(PIN_STEPS).unwrap();
    for (station, needs) in CUTANDRUN.needs {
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
    for (ending, _) in CUTANDRUN.helpers {
        assert!(
            names.iter().any(|n| matches(&scope, n, ending)),
            "no step of the pin ends with {ending}"
        );
    }
    for (segment, _) in CUTANDRUN.under {
        assert!(
            names.iter().any(|n| n.split(':').any(|s| s == *segment)),
            "no step of the pin runs in {segment}"
        );
    }
    let ids = CUTANDRUN
        .helpers
        .iter()
        .chain(CUTANDRUN.under)
        .map(|(_, id)| *id)
        .chain(
            CUTANDRUN
                .lines
                .iter()
                .flat_map(|l| l.route.iter().map(|(id, _)| *id)),
        )
        .chain(CUTANDRUN.study.iter().copied())
        .chain(CUTANDRUN.when.iter().map(|(id, _)| *id))
        .chain(CUTANDRUN.needs.iter().map(|(id, _)| *id))
        .chain(CUTANDRUN.start)
        .chain(
            CUTANDRUN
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
    for line in CUTANDRUN.lines {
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

/// When the real run's list is recorded (the CUT&Tag tutorial's H3K27me3,
/// two samples and two IgG, *E. coli* named): every step it ran has a
/// place, none ran at a station that run passes, and every station it
/// stops at had a step (its FastQC, a stop at first, had none: Trim Galore!
/// runs FastQC at the pin).
#[test]
fn the_real_runs_steps_fit_the_route() {
    let Some((commit, names)) = list(REAL_RUN) else {
        return;
    };
    assert_eq!(commit, CUT_PIN.commit);
    let nowhere: Vec<&String> = names
        .iter()
        .filter(|n| place(table(), n).is_none())
        .collect();
    assert!(nowhere.is_empty(), "{nowhere:#?}");
    let samples = tutorial();
    let route = route(table(), &run_with(&samples, true));
    let passed: Vec<(&String, &str)> = names
        .iter()
        .filter_map(|n| match place(table(), n) {
            Some(Place::Station(id))
                if !route.iter().any(|(r, p)| *r == id && *p == Route::Stop) =>
            {
                Some((n, id))
            }
            _ => None,
        })
        .collect();
    assert!(
        passed.is_empty(),
        "steps ran at stations the run passes: {passed:#?}"
    );
    let idle: Vec<&str> = route
        .iter()
        .filter(|(id, p)| {
            *p == Route::Stop
                && map()
                    .stations
                    .iter()
                    .any(|s| s.id == *id && !s.steps.is_empty())
                && !names
                    .iter()
                    .any(|n| place(table(), n) == Some(Place::Station(id)))
        })
        .map(|(id, _)| *id)
        .collect();
    assert!(idle.is_empty(), "stops with no step in the run: {idle:?}");
}

// ---- The sheets ------------------------------------------------------------------

/// A paired-end H3K27me3 sample of nf-core's group `group`, against
/// `control` when it has one.
fn sample(name: &str, group: &str, replicate: u32, control: Option<&str>) -> SheetSample {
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
                antibody: Some("H3K27me3".into()),
                control: control.map(str::to_owned),
                control_kind: None,
            },
            pipeline_group: group.into(),
            pipeline_replicate: replicate,
        }),
    }
}

/// A control of `kind`: nf-core's group for it is `<group>_<replicate>`.
fn control(name: &str, group: &str, replicate: u32, kind: ChipControlKind) -> SheetSample {
    SheetSample {
        name: name.into(),
        paired: true,
        lanes: vec![[format!("{name}_R1.fq.gz"), format!("{name}_R2.fq.gz")]],
        bytes: 1,
        atac: Some(AtacSample {
            assignment: AtacAssignment {
                sample: name.into(),
                group: String::new(),
                replicate: 0,
                antibody: None,
                control: None,
                control_kind: Some(kind),
            },
            pipeline_group: group.into(),
            pipeline_replicate: replicate,
        }),
    }
}

/// The real run's shape: the CUT&Tag tutorial's K562 H3K27me3, two
/// replicates, each against its IgG. nf-core names them `K562_R1`,
/// `K562_R2`, `IGG_1_R1` and `IGG_2_R1`.
fn tutorial() -> Vec<SheetSample> {
    vec![
        sample("K27me3_1", "K562", 1, Some("IgG_1")),
        sample("K27me3_2", "K562", 2, Some("IgG_2")),
        control("IgG_1", "IGG", 1, ChipControlKind::Igg),
        control("IgG_2", "IGG", 2, ChipControlKind::Igg),
    ]
}

/// The same with input DNA as the controls: MACS2's route (Q1229).
fn with_inputs() -> Vec<SheetSample> {
    vec![
        sample("K27me3_1", "K562", 1, Some("Input_1")),
        sample("K27me3_2", "K562", 2, Some("Input_2")),
        control("Input_1", "INPUT", 1, ChipControlKind::InputDna),
        control("Input_2", "INPUT", 2, ChipControlKind::InputDna),
    ]
}

fn task(process: &str, tag: &str, state: TaskState) -> Task {
    Task {
        process: format!("NFCORE_CUTANDRUN:CUTANDRUN:{process}"),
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

/// nf-core/cutandrun's tag for a sample or a control, as the run reads it.
fn sample_for_tag(samples: &[SheetSample]) -> impl Fn(&str) -> Option<String> + '_ {
    move |tag: &str| cutrun::sample_for_tag(tag, samples, &[]).map(str::to_owned)
}

fn run_with(samples: &[SheetSample], spike_in: bool) -> RunOf<'_> {
    RunOf {
        samples,
        groups_pass: &[],
        spike_in,
    }
}

fn run(samples: &[SheetSample]) -> RunOf<'_> {
    run_with(samples, false)
}

fn map_of(samples: &[SheetSample], p: &Progress, spike_in: bool, running: bool) -> PipelineMap {
    stations(
        table(),
        p,
        &run_with(samples, spike_in),
        running,
        sample_for_tag(samples),
    )
}

fn fold_run(samples: &[SheetSample], tasks: Vec<Task>, running: bool) -> PipelineMap {
    map_of(samples, &progress(tasks), false, running)
}

fn popup_of(
    samples: &[SheetSample],
    p: &Progress,
    spike_in: bool,
    running: bool,
    id: &str,
) -> PipelineStationDetail {
    station_rows(
        table(),
        p,
        &run_with(samples, spike_in),
        running,
        id,
        RowsWith {
            sample_for_tag: sample_for_tag(samples),
            log_of: |_: &Task| None,
            now: 0,
        },
    )
}

fn rows_of(
    samples: &[SheetSample],
    tasks: Vec<Task>,
    running: bool,
    id: &str,
) -> PipelineStationDetail {
    popup_of(samples, &progress(tasks), false, running, id)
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

fn part(m: &PipelineMap, id: &str) -> (Route, u32) {
    let s = station(m, id);
    (s.route, s.total)
}

// ---- The two lines ------------------------------------------------------------------

#[test]
fn a_run_with_igg_takes_both_lines_and_counts_each_where_it_stops() {
    let samples = tutorial();
    let m = fold_run(
        &samples,
        vec![
            task("SEACR_CALLPEAK_IGG", "K562_R1", TaskState::Completed),
            task("SEACR_CALLPEAK_IGG", "K562_R2", TaskState::Running),
            task(
                "DEDUPLICATE_PICARD:PICARD_MARKDUPLICATES",
                "IGG_1_R1",
                TaskState::Running,
            ),
        ],
        true,
    );
    assert_eq!(
        (m.line.as_str(), m.more_lines.clone()),
        ("samples", vec!["controls".to_owned()])
    );
    // Both lines stop from Trim Galore! to deepTools' fingerprints.
    for id in [
        "trimgalore",
        "bowtie2",
        "filtering",
        "preseq",
        "picard",
        "bigwig",
        "deeptools",
    ] {
        assert_eq!(part(&m, id), (Route::Stop, 4), "{id}");
    }
    // nf-core removes duplicates from the controls only.
    assert_eq!(part(&m, "dedup"), (Route::Stop, 2));
    assert_eq!(station(&m, "dedup").running, 1);
    assert_eq!(
        names(&rows_of(&samples, vec![], true, "dedup")),
        ["IgG_1", "IgG_2"]
    );
    // SEACR finds the two samples' peaks against their IgG; MACS2 isn't
    // this run's, and the controls' line ends at the peak finder.
    let seacr = station(&m, "seacr");
    assert_eq!(
        (
            seacr.route,
            seacr.state,
            seacr.done,
            seacr.total,
            seacr.running
        ),
        (Route::Stop, State::Running, 1, 2, 1)
    );
    assert_eq!(
        names(&rows_of(&samples, vec![], true, "seacr")),
        ["K27me3_1", "K27me3_2"]
    );
    let macs2 = station(&m, "macs2");
    assert_eq!((macs2.route, macs2.state), (Route::Pass, State::NotInRun));
    for id in ["peak_checks", "fraglen"] {
        assert_eq!(part(&m, id), (Route::Stop, 2), "{id}");
    }
    // Every library compared once, the merged peaks once.
    for id in ["correlation", "consensus", "igv", "multiqc"] {
        assert_eq!(part(&m, id), (Route::Stop, 1), "{id}");
    }
    // Lanes are joined only when a library has more than one; no spike-in
    // named; Sandhill turns the heat maps off; Trim Galore! runs FastQC.
    for id in ["cat_fastq", "spikein", "heatmaps", "fastqc"] {
        let s = station(&m, id);
        assert_eq!((s.route, s.state), (Route::Pass, State::NotInRun), "{id}");
    }
    // The popups: every library where both lines stop, in the sheet's order.
    assert_eq!(
        names(&rows_of(&samples, vec![], true, "bowtie2")),
        ["K27me3_1", "K27me3_2", "IgG_1", "IgG_2"]
    );
}

/// The real run's FastQC waited while Trim Galore! was done: at the pin,
/// FastQC runs as a step of its own only when trimming is skipped, and
/// Trim Galore! runs it before and after trimming. Sandhill always trims,
/// so FastQC is passed, and its own step, were it ever to run, lands there.
#[test]
fn trim_galore_runs_fastqc_itself() {
    let samples = tutorial();
    let m = fold_run(
        &samples,
        vec![
            task(
                "FASTQC_TRIMGALORE:TRIMGALORE",
                "K562_R1",
                TaskState::Completed,
            ),
            task(
                "FASTQC_TRIMGALORE:TRIMGALORE",
                "IGG_1_R1",
                TaskState::Completed,
            ),
        ],
        true,
    );
    let fastqc = station(&m, "fastqc");
    assert_eq!((fastqc.route, fastqc.state), (Route::Pass, State::NotInRun));
    let trim = station(&m, "trimgalore");
    assert_eq!((trim.route, trim.done, trim.total), (Route::Stop, 2, 4));
    assert_eq!(
        place(
            table(),
            "NFCORE_CUTANDRUN:CUTANDRUN:FASTQC_TRIMGALORE:FASTQC"
        ),
        Some(Place::Station("fastqc"))
    );
}

/// nf-core takes each sample's fragments from its alignment as soon as it
/// is ready: they belong to Fragment lengths, not to Peak checks, which
/// the real run lit before any peak was found.
#[test]
fn peak_checks_wait_for_the_peaks() {
    let samples = tutorial();
    let m = fold_run(
        &samples,
        vec![
            task(
                "EXTRACT_FRAGMENTS:SAMTOOLS_SORT",
                "K562_R1",
                TaskState::Running,
            ),
            task("SAMTOOLS_CUSTOMVIEW", "K562_R2", TaskState::Running),
        ],
        true,
    );
    let checks = station(&m, "peak_checks");
    assert_eq!((checks.state, checks.running), (State::Waiting, 0));
    let lengths = station(&m, "fraglen");
    assert_eq!((lengths.state, lengths.running), (State::Running, 2));
}

/// Input DNA as the controls: nf-core finds the peaks with MACS2, which the
/// controls' line runs to; SEACR is passed.
#[test]
fn input_dna_takes_macs2() {
    let samples = with_inputs();
    let m = fold_run(
        &samples,
        vec![
            task("MACS2_CALLPEAK_IGG", "K562_R1", TaskState::Completed),
            task("PEAK_TO_BED", "K562_R1", TaskState::Completed),
        ],
        true,
    );
    assert_eq!(m.more_lines, ["controls"]);
    let macs2 = station(&m, "macs2");
    assert_eq!(
        (macs2.route, macs2.state, macs2.done, macs2.total),
        (Route::Stop, State::PartDone, 1, 2)
    );
    let seacr = station(&m, "seacr");
    assert_eq!((seacr.route, seacr.state), (Route::Pass, State::NotInRun));
    assert_eq!(part(&m, "dedup"), (Route::Stop, 2));
    assert_eq!(
        names(&rows_of(&samples, vec![], true, "macs2")),
        ["K27me3_1", "K27me3_2"]
    );
}

/// No control: SEACR keeps each sample's strongest 5%; there is no
/// controls' line, and nothing to remove duplicates from.
#[test]
fn without_controls_one_line_and_seacr() {
    let samples = vec![
        sample("K27me3_1", "K562", 1, None),
        sample("K27me3_2", "K562", 2, None),
    ];
    let m = fold_run(
        &samples,
        vec![task("SEACR_CALLPEAK_NOIGG", "K562_R1", TaskState::Running)],
        true,
    );
    assert!(m.more_lines.is_empty());
    assert_eq!(station(&m, "seacr").running, 1);
    assert_eq!(part(&m, "seacr"), (Route::Stop, 2));
    assert_eq!(station(&m, "dedup").route, Route::Pass);
    assert_eq!(station(&m, "macs2").route, Route::Pass);
    assert_eq!(part(&m, "bowtie2"), (Route::Stop, 2));
}

/// With *E. coli* named, every library is aligned to it as well, its
/// sorting and Bowtie2's counts at the spike-in, not the genome's Bowtie2.
#[test]
fn the_spike_in_is_a_stop_when_named() {
    let samples = tutorial();
    let p = progress(vec![
        task(
            "ALIGN_BOWTIE2:BOWTIE2_SPIKEIN_ALIGN",
            "K562_R1",
            TaskState::Completed,
        ),
        task(
            "ALIGN_BOWTIE2:BAM_SORT_STATS_SAMTOOLS_SPIKEIN:SAMTOOLS_SORT",
            "K562_R1",
            TaskState::Completed,
        ),
        task(
            "ALIGN_BOWTIE2:BAM_SORT_STATS_SAMTOOLS_SPIKEIN:SAMTOOLS_INDEX",
            "K562_R1",
            TaskState::Completed,
        ),
        task(
            "EXTRACT_BT2_SPIKEIN_META:AWK",
            "IGG_1_R1",
            TaskState::Running,
        ),
    ]);
    let m = map_of(&samples, &p, true, true);
    let spike = station(&m, "spikein");
    assert_eq!(
        (spike.route, spike.done, spike.running, spike.total),
        (Route::Stop, 1, 1, 4)
    );
    let bowtie2 = station(&m, "bowtie2");
    assert_eq!((bowtie2.done, bowtie2.running), (0, 0));
    let off = map_of(&samples, &progress(vec![]), false, true);
    assert_eq!(station(&off, "spikein").route, Route::Pass);
}

/// nf-core compares every library only when there is more than one (the
/// controls counted), and merges the peaks only when more than one sample
/// has some: Nextflow writes no step otherwise, so the map passes them.
#[test]
fn stations_nf_core_skips_for_the_sheet_are_passed() {
    let route_of = |samples: &[SheetSample], id: &str| part(&fold_run(samples, vec![], false), id);
    let one = vec![sample("K27me3_1", "K562", 1, None)];
    assert_eq!(route_of(&one, "correlation"), (Route::Pass, 0));
    assert_eq!(route_of(&one, "consensus"), (Route::Pass, 0));
    let one_with_igg = vec![
        sample("K27me3_1", "K562", 1, Some("IgG_1")),
        control("IgG_1", "IGG", 1, ChipControlKind::Igg),
    ];
    assert_eq!(route_of(&one_with_igg, "correlation"), (Route::Stop, 1));
    assert_eq!(route_of(&one_with_igg, "consensus"), (Route::Pass, 0));
    let two = tutorial();
    assert_eq!(route_of(&two, "consensus"), (Route::Stop, 1));
    // A library in two lanes: cat FASTQ joins it, and only it.
    let mut lanes = tutorial();
    lanes[2]
        .lanes
        .push(["IgG_1_L2_R1.fq.gz".into(), "IgG_1_L2_R2.fq.gz".into()]);
    assert_eq!(route_of(&lanes, "cat_fastq"), (Route::Stop, 1));
    assert_eq!(
        names(&rows_of(&lanes, vec![], false, "cat_fastq")),
        ["IgG_1"]
    );
}

/// A library is done at a station only once the file the next one reads
/// is ready: the alignment, the marked and the deduplicated files sorted
/// and indexed, the filtered file indexed, the track made from its
/// bedGraph, the comparison's plots drawn, the merged peaks filtered.
#[test]
fn stations_wait_for_their_last_step() {
    let samples = tutorial();
    let cases: &[(&str, &str, &str, &str)] = &[
        (
            "bowtie2",
            "K562_R1",
            "ALIGN_BOWTIE2:BOWTIE2_TARGET_ALIGN",
            "ALIGN_BOWTIE2:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_INDEX",
        ),
        (
            "filtering",
            "K562_R1",
            "FILTER_READS:SAMTOOLS_VIEW",
            "FILTER_READS:SAMTOOLS_INDEX",
        ),
        (
            "picard",
            "IGG_1_R1",
            "MARK_DUPLICATES_PICARD:PICARD_MARKDUPLICATES",
            "MARK_DUPLICATES_PICARD:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_INDEX",
        ),
        (
            "dedup",
            "IGG_1_R1",
            "DEDUPLICATE_PICARD:PICARD_MARKDUPLICATES",
            "DEDUPLICATE_PICARD:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_INDEX",
        ),
        (
            "bigwig",
            "K562_R2",
            "PREPARE_PEAKCALLING:DEEPTOOLS_BAMCOVERAGE",
            "PREPARE_PEAKCALLING:UCSC_BEDGRAPHTOBIGWIG",
        ),
        (
            "correlation",
            "all_target_bams",
            "DEEPTOOLS_QC:DEEPTOOLS_MULTIBAMSUMMARY",
            "DEEPTOOLS_QC:DEEPTOOLS_PLOTPCA",
        ),
        (
            "consensus",
            "all_samples",
            "CONSENSUS_PEAKS_ALL:BEDTOOLS_MERGE",
            "CONSENSUS_PEAKS_ALL:AWK",
        ),
    ];
    for (id, tag, first, last) in cases {
        let begun = fold_run(&samples, vec![task(first, tag, TaskState::Completed)], true);
        assert_eq!(station(&begun, id).done, 0, "{id} done after {first} alone");
        let mut tasks = vec![
            task(first, tag, TaskState::Completed),
            task(last, tag, TaskState::Completed),
        ];
        if *id == "correlation" {
            tasks.push(task(
                "DEEPTOOLS_QC:DEEPTOOLS_PLOTCORRELATION",
                tag,
                TaskState::Completed,
            ));
        }
        let done = fold_run(&samples, tasks, true);
        assert_eq!(station(&done, id).done, 1, "{id}");
    }
}

/// nf-core/cutandrun checks its sample sheet before Nextflow starts a step:
/// no step lights the reads' mark, so it is done once any step has
/// started, in this attempt or one before.
#[test]
fn the_reads_mark_is_done_once_a_step_has_started() {
    let samples = tutorial();
    let waiting = fold_run(&samples, vec![], true);
    let mark = station(&waiting, "fastq_in");
    assert_eq!((mark.state, mark.done, mark.total), (State::Waiting, 0, 1));
    let row = &rows_of(&samples, vec![], true, "fastq_in").rows;
    assert_eq!((row.len(), row[0].state), (1, Row::Waiting));
    let first = vec![task("PREPARE_GENOME:GUNZIP_FASTA", "", TaskState::Running)];
    let begun = fold_run(&samples, first.clone(), true);
    let mark = station(&begun, "fastq_in");
    assert_eq!((mark.state, mark.done, mark.total), (State::Done, 1, 1));
    let row = &rows_of(&samples, first, true, "fastq_in").rows;
    assert_eq!(
        (
            row.len(),
            row[0].sample.as_str(),
            row[0].state,
            row[0].seconds
        ),
        (1, "", Row::Done, None)
    );
    // After Continue, before Nextflow reports a step: the kept ones count.
    let mut p = Progress::default();
    p.before.insert(
        "a".into(),
        task("FASTQC_TRIMGALORE:FASTQC", "K562_R1", TaskState::Completed),
    );
    assert_eq!(
        station(&map_of(&samples, &p, false, true), "fastq_in").state,
        State::Done
    );
}

/// Preseq fails on small libraries and nf-core carries on (it is marked to
/// be ignored): its station says so for that library, and nothing else on
/// the map or in the study rows fails with it.
#[test]
fn an_ignored_preseq_failure_stays_at_preseq() {
    let samples = tutorial();
    let tasks = vec![
        task("PRESEQ_LCEXTRAP", "IGG_1_R1", TaskState::Failed),
        task("PRESEQ_LCEXTRAP", "K562_R1", TaskState::Completed),
        task(
            "FILTER_READS:SAMTOOLS_VIEW",
            "IGG_1_R1",
            TaskState::Completed,
        ),
        task(
            "FILTER_READS:SAMTOOLS_INDEX",
            "IGG_1_R1",
            TaskState::Completed,
        ),
        task(
            "MARK_DUPLICATES_PICARD:PICARD_MARKDUPLICATES",
            "IGG_1_R1",
            TaskState::Running,
        ),
    ];
    let m = fold_run(&samples, tasks.clone(), true);
    let preseq = station(&m, "preseq");
    assert_eq!(
        (preseq.state, preseq.failed.clone(), preseq.done),
        (State::Failed, vec!["IgG_1".to_owned()], 1)
    );
    for s in m.stations.iter().filter(|s| s.id != "preseq") {
        assert!(s.failed.is_empty(), "{}", s.id);
    }
    assert_eq!(station(&m, "picard").running, 1);
    for step in [
        Study::ConsensusRegions,
        Study::ComparingSamples,
        Study::MakingReport,
    ] {
        assert_ne!(
            study_of(&samples, tasks.clone(), true, step),
            Some(Step::Failed)
        );
    }
}

// ---- A step that failed before it started ---------------------------------------------

fn image_failure(step: &str, sample: Option<&str>) -> sandhill_proto::PipelineFailure {
    sandhill_proto::PipelineFailure {
        kind: sandhill_proto::PipelineFailureKind::Network,
        sample: sample.map(str::to_owned),
        step: Some(step.into()),
        tool: Some("SEACR".into()),
        message: "This server couldn't fetch the image for SEACR.".into(),
        advice: String::new(),
        actions: Vec::new(),
        step_log: None,
        file: None,
        reason: None,
        image: Some("https://depot.galaxyproject.org/singularity/seacr".into()),
    }
}

/// The shared rule of the map, its popups and the study rows: a failure
/// naming a peak finder that never started fails that station, for the
/// failure's sample or every sample the station serves.
#[test]
fn a_peak_finder_that_never_started_turns_red() {
    let samples = tutorial();
    let mut p = progress(vec![]);
    p.failures = vec![image_failure("SEACR_CALLPEAK_IGG", None)];
    let m = map_of(&samples, &p, false, false);
    let seacr = station(&m, "seacr");
    assert_eq!(
        (seacr.state, seacr.failed.clone()),
        (
            State::Failed,
            vec!["K27me3_1".to_owned(), "K27me3_2".to_owned()]
        )
    );
    let rows = popup_of(&samples, &p, false, false, "seacr").rows;
    assert!(
        rows.iter()
            .all(|r| r.state == Row::Failed && r.log.is_none())
    );
    assert_eq!(station(&m, "macs2").state, State::NotInRun);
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
    let samples = tutorial();
    let merged = task(
        "CONSENSUS_PEAKS_ALL:BEDTOOLS_MERGE",
        "all_samples",
        TaskState::Completed,
    );
    // Merged, not yet filtered: the row waits, as Merged peaks does.
    assert_eq!(
        study_of(
            &samples,
            vec![merged.clone()],
            true,
            Study::ConsensusRegions
        ),
        Some(Step::Waiting)
    );
    let filtered = vec![
        merged,
        task(
            "CONSENSUS_PEAKS_ALL:AWK",
            "all_samples",
            TaskState::Completed,
        ),
        task(
            "PEAK_QC:CONSENSUS_PEAK_COUNTS",
            "all_samples",
            TaskState::Completed,
        ),
    ];
    assert_eq!(
        study_of(&samples, filtered, true, Study::ConsensusRegions),
        Some(Step::Done)
    );
    assert_eq!(
        study_of(
            &samples,
            vec![task(
                "DEEPTOOLS_QC:DEEPTOOLS_PLOTPCA",
                "all_target_bams",
                TaskState::Running
            )],
            true,
            Study::ComparingSamples
        ),
        Some(Step::Running)
    );
    // The study's plots at stations of samples are part of the report.
    for plot in ["FRAG_LEN_HIST", "PEAK_QC:PLOT_CONSENSUS_PEAKS"] {
        assert_eq!(
            study_of(
                &samples,
                vec![task(plot, "", TaskState::Running)],
                true,
                Study::MakingReport
            ),
            Some(Step::Running),
            "{plot}"
        );
    }
    let finished: Vec<Task> = [
        ("FRAG_LEN_HIST", "fragment_lengths"),
        ("PEAK_QC:PLOT_CONSENSUS_PEAKS", ""),
        ("IGV_SESSION", ""),
        ("MULTIQC", "cutandrun"),
    ]
    .iter()
    .map(|(step, tag)| task(step, tag, TaskState::Completed))
    .collect();
    assert_eq!(
        study_of(&samples, finished, false, Study::MakingReport),
        Some(Step::Done)
    );
    // Sandhill's own count after nf-core has no station: its own rule.
    assert_eq!(
        study_of(&samples, vec![], true, Study::CountingFragments),
        None
    );
}

#[test]
fn a_row_nf_core_wont_run_leaves_the_page() {
    let in_run = |samples: &[SheetSample], step| row_in_run(table(), &run(samples), step);
    let two = tutorial();
    for step in [
        Study::ConsensusRegions,
        Study::ComparingSamples,
        Study::MakingReport,
        Study::CountingFragments,
    ] {
        assert!(in_run(&two, step), "{step:?}");
    }
    let one = vec![sample("K27me3_1", "K562", 1, None)];
    assert!(!in_run(&one, Study::ConsensusRegions));
    assert!(!in_run(&one, Study::ComparingSamples));
    assert!(in_run(&one, Study::MakingReport));
    assert!(in_run(&one, Study::CountingFragments));
}

// ---- Property tests ------------------------------------------------------------------

fn any_task() -> impl Strategy<Value = Task> {
    const NAMES: &[&str] = &[
        "CAT_FASTQ",
        "FASTQC_TRIMGALORE:FASTQC",
        "FASTQC_TRIMGALORE:TRIMGALORE",
        "ALIGN_BOWTIE2:BOWTIE2_TARGET_ALIGN",
        "ALIGN_BOWTIE2:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_INDEX",
        "ALIGN_BOWTIE2:BOWTIE2_SPIKEIN_ALIGN",
        "ALIGN_BOWTIE2:BAM_SORT_STATS_SAMTOOLS_SPIKEIN:SAMTOOLS_INDEX",
        "EXTRACT_BT2_TARGET_META:AWK",
        "FILTER_READS:SAMTOOLS_VIEW",
        "FILTER_READS:SAMTOOLS_INDEX",
        "PRESEQ_LCEXTRAP",
        "MARK_DUPLICATES_PICARD:PICARD_MARKDUPLICATES",
        "MARK_DUPLICATES_PICARD:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_INDEX",
        "EXTRACT_PICARD_DUP_META:AWK",
        "DEDUPLICATE_PICARD:PICARD_MARKDUPLICATES",
        "DEDUPLICATE_PICARD:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_INDEX",
        "PREPARE_PEAKCALLING:DEEPTOOLS_BAMCOVERAGE",
        "PREPARE_PEAKCALLING:UCSC_BEDGRAPHTOBIGWIG",
        "DEEPTOOLS_QC:DEEPTOOLS_PLOTFINGERPRINT",
        "DEEPTOOLS_QC:DEEPTOOLS_MULTIBAMSUMMARY",
        "DEEPTOOLS_QC:DEEPTOOLS_PLOTPCA",
        "SEACR_CALLPEAK_IGG",
        "AWK_EXTRACT_SUMMITS",
        "MACS2_CALLPEAK_IGG",
        "PEAK_TO_BED",
        "AWK_NAME_PEAK_BED",
        "PEAK_QC:PRIMARY_PEAK_COUNTS",
        "PEAK_QC:PLOT_CONSENSUS_PEAKS",
        "EXTRACT_FRAGMENTS:SAMTOOLS_SORT",
        "SAMTOOLS_CUSTOMVIEW",
        "FRAG_LEN_HIST",
        "CONSENSUS_PEAKS_ALL:BEDTOOLS_MERGE",
        "CONSENSUS_PEAKS_ALL:AWK",
        "PEAK_QC:CONSENSUS_PEAK_COUNTS",
        "IGV_SESSION",
        "MULTIQC",
        "PREPARE_GENOME:BOWTIE2_BUILD_TARGET",
        "SOMETHING_NEW",
    ];
    (
        0..NAMES.len(),
        prop_oneof![
            Just(""),
            Just("K562_R1"),
            Just("K562_R2"),
            Just("IGG_1_R1"),
            Just("IGG_2_R1"),
            Just("INPUT_1_R1"),
            Just("all_samples"),
            Just("all_target_bams"),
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

/// The sheets the properties draw: the tutorial's (IgG), the same with
/// input DNA, and none.
fn any_kind_of_sheet() -> impl Strategy<Value = Vec<SheetSample>> {
    prop_oneof![
        Just(tutorial()),
        Just(with_inputs()),
        Just(vec![
            sample("K27me3_1", "K562", 1, None),
            sample("K27me3_2", "K562", 2, None),
        ]),
    ]
}

/// Any sheet of one antibody: one to three groups of one to three samples,
/// and no control, one or two of IgG, or one or two of input DNA.
fn any_sheet() -> impl Strategy<Value = Vec<SheetSample>> {
    (
        proptest::collection::vec(1usize..4, 1..4),
        0usize..3,
        any::<bool>(),
    )
        .prop_map(|(groups, controls, igg)| {
            let kind = if igg {
                ChipControlKind::Igg
            } else {
                ChipControlKind::InputDna
            };
            let mut out = Vec::new();
            for (g, size) in groups.iter().enumerate() {
                for r in 1..=*size {
                    let name = format!("G{g}_{r}");
                    let control = (controls > 0).then_some("C1");
                    out.push(sample(&name, &format!("G{g}"), r as u32, control));
                }
            }
            for c in 1..=controls {
                out.push(control(&format!("C{c}"), "CTRL", c as u32, kind));
            }
            out
        })
}

proptest! {
    /// For any mix of the two lines' steps, sheet and spike-in: a station's
    /// done count never passes its total, its state follows its counts, and
    /// its popup has a row for each unit it counts (one more at most, for a
    /// step of the whole study at a station of samples), its done rows the
    /// map's.
    #[test]
    fn both_lines_count_their_units(
        samples in any_kind_of_sheet(),
        tasks in proptest::collection::vec(any_task(), 0..40),
        spike_in in any::<bool>(),
        running in any::<bool>(),
    ) {
        let p = progress(tasks);
        let m = map_of(&samples, &p, spike_in, running);
        for s in &m.stations {
            prop_assert!(s.done <= s.total, "{}: {} of {}", s.id, s.done, s.total);
            prop_assert_eq!(s.state == State::Failed, !s.failed.is_empty(), "{}", s.id);
            if s.state != State::Failed {
                prop_assert_eq!(s.state == State::Running, s.running > 0, "{}", s.id);
            }
            if !running {
                prop_assert_eq!(s.running, 0);
            }
            let study = CUTANDRUN.study.contains(&s.id.as_str()) || s.id == "report_final";
            let detail = popup_of(&samples, &p, spike_in, running, &s.id);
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

    /// For any sheet and spike-in, the stations the run decides are stops
    /// exactly as nf-core's own rules say, in plain words: SEACR unless the
    /// controls are input DNA, MACS2 when they are; the spike-in when one
    /// is named; duplicates removed when there is a control; every library
    /// compared when there are two or more, controls counted; the peaks
    /// merged when there are two samples or more. A study row has a part in
    /// the run exactly when one of its stations does.
    #[test]
    fn the_sheet_and_settings_decide_the_stations(
        samples in any_sheet(),
        spike_in in any::<bool>(),
    ) {
        let controls: Vec<&SheetSample> = samples.iter().filter(|s| is_control(s)).collect();
        let inputs = controls.iter().any(|s| {
            s.atac.as_ref().unwrap().assignment.control_kind == Some(ChipControlKind::InputDna)
        });
        let ips = samples.len() - controls.len();
        let m = map_of(&samples, &progress(vec![]), spike_in, false);
        let stop = |id: &str| station(&m, id).route == Route::Stop;
        prop_assert_eq!(stop("seacr"), !inputs);
        prop_assert_eq!(stop("macs2"), inputs);
        prop_assert_eq!(stop("spikein"), spike_in);
        prop_assert_eq!(stop("dedup"), !controls.is_empty());
        prop_assert_eq!(stop("correlation"), samples.len() > 1);
        prop_assert_eq!(stop("consensus"), ips > 1);
        prop_assert_eq!(m.more_lines.is_empty(), controls.is_empty());
        let r = run_with(&samples, spike_in);
        prop_assert_eq!(row_in_run(table(), &r, Study::ConsensusRegions), ips > 1);
        prop_assert_eq!(row_in_run(table(), &r, Study::ComparingSamples), samples.len() > 1);
        prop_assert!(row_in_run(table(), &r, Study::MakingReport));
        prop_assert!(row_in_run(table(), &r, Study::CountingFragments));
    }

    /// Each study row the map reads says what the popup rows of the units
    /// it covers say: failed if one of them failed, running if one runs,
    /// done only when every one is done or reused.
    #[test]
    fn each_study_row_says_what_its_units_do(
        samples in any_kind_of_sheet(),
        tasks in proptest::collection::vec(any_task(), 0..40),
        running in any::<bool>(),
    ) {
        let m = fold_run(&samples, tasks.clone(), running);
        for (step, parts) in CUTANDRUN.rows {
            let mut covered = Vec::new();
            for (id, part) in *parts {
                let Some(s) = m.stations.iter().find(|s| s.id == *id) else { continue };
                if s.route != Route::Stop {
                    continue;
                }
                let rows = rows_of(&samples, tasks.clone(), running, id).rows;
                covered.extend(rows.into_iter().filter(|r| match part {
                    Part::All => {
                        CUTANDRUN.study.contains(id)
                            || !r.sample.is_empty()
                            || matches!(r.state, Row::Failed | Row::Running | Row::TryingAgain)
                    }
                    Part::Groups => false,
                    Part::Study => r.sample.is_empty() && !CUTANDRUN.study.contains(id),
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
