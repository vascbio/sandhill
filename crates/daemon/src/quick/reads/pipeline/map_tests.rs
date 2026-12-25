//! The metro map's table and stations (`docs/design/metro-map-plan.md`,
//! section 6): the test that fails when the pin moves, the fold's
//! examples, and the property test of its rules.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use proptest::prelude::*;
use sandhill_proto::{PipelineStationRoute as Route, PipelineStationState as State};

use super::super::events::{Progress, Task, TaskState};
use super::super::{PIN, SheetSample};
use super::*;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/pipeline")
}

/// A recorded list: its commit (from its first line) and its names.
fn list(file: &str) -> Option<(String, Vec<String>)> {
    let text = std::fs::read_to_string(fixtures().join(file)).ok()?;
    let commit = text
        .lines()
        .next()
        .and_then(|l| {
            l.split_whitespace()
                .map(|w| w.trim_matches(|c: char| !c.is_ascii_hexdigit()))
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

const PIN_STEPS: &str = "nf-core-rnaseq-3.28.0-steps.txt";
const REAL_RUN: &str = "nf-core-rnaseq-3.28.0-default-run.txt";

fn map() -> &'static MetroMap {
    &RNASEQ_MAP
}

fn table() -> &'static Table {
    &RNASEQ
}

fn stops() -> Vec<&'static str> {
    RNASEQ_ROUTE
        .iter()
        .filter(|(_, stop)| *stop)
        .map(|(id, _)| *id)
        .filter(|id| {
            map()
                .stations
                .iter()
                .any(|s| s.id == *id && !s.steps.is_empty())
        })
        .collect()
}

// ---- The test that fails when the pin moves ---------------------------

#[test]
fn the_map_and_the_lists_are_of_the_pinned_commit() {
    assert_eq!(
        map().commit,
        PIN.commit,
        "the map file is of another commit"
    );
    assert_eq!(map().release, PIN.release);
    assert_eq!(map().pipeline, PIN.name);
    let (commit, names) = list(PIN_STEPS).expect("the pin's list of every step");
    assert_eq!(commit, PIN.commit, "{PIN_STEPS} is of another commit");
    assert_eq!(names.len(), 179);
    let (commit, _) = list(REAL_RUN).expect("the real run's list");
    assert_eq!(commit, PIN.commit, "{REAL_RUN} is of another commit");
}

#[test]
fn every_step_the_pin_can_run_has_one_place() {
    let (_, names) = list(PIN_STEPS).unwrap();
    let nowhere: Vec<&String> = names
        .iter()
        .filter(|n| place(table(), n).is_none())
        .collect();
    assert!(nowhere.is_empty(), "steps with no place: {nowhere:#?}");
    // A step nf-core's patterns put on several stations is placed on the
    // one this run stops at.
    for name in &names {
        let candidates: Vec<&str> = map()
            .stations
            .iter()
            .filter(|s| s.steps.iter().any(|e| matches(&map().scope, name, e)))
            .map(|s| s.id.as_str())
            .collect();
        if candidates.len() > 1 {
            let Some(Place::Station(id)) = place(table(), name) else {
                panic!("{name}: no station");
            };
            assert!(stops().contains(&id), "{name} goes to {id}, not a stop");
        }
    }
}

#[test]
fn every_rule_of_the_table_places_a_step_of_the_pin() {
    let (_, names) = list(PIN_STEPS).unwrap();
    let scope = &map().scope;
    for (ending, _) in RNASEQ.helpers {
        assert!(
            names.iter().any(|n| matches(scope, n, ending)),
            "no step of the pin ends with {ending}"
        );
    }
    for (tail, _) in RNASEQ.exact {
        assert!(
            names.iter().any(|n| *n == format!("{scope}:{tail}")),
            "no step of the pin is {tail}"
        );
    }
    for (segment, _) in RNASEQ.under {
        assert!(
            names.iter().any(|n| n.split(':').any(|s| s == *segment)),
            "no step of the pin runs in {segment}"
        );
    }
    // Every station a rule names is on the map.
    for (_, id) in RNASEQ
        .helpers
        .iter()
        .chain(RNASEQ.exact)
        .chain(RNASEQ.under)
    {
        assert!(map().stations.iter().any(|s| s.id == *id), "{id}");
    }
    for (id, _) in RNASEQ_ROUTE {
        assert!(map().stations.iter().any(|s| s.id == *id), "{id}");
    }
}

#[test]
fn every_stop_of_the_route_has_steps_in_the_pin() {
    let (_, names) = list(PIN_STEPS).unwrap();
    for id in stops() {
        assert!(
            names
                .iter()
                .any(|n| place(table(), n) == Some(Place::Station(id))),
            "{id} has no step of the pin"
        );
        // No pattern of a station the route stops at matches nothing.
        let station = map().stations.iter().find(|s| s.id == id).unwrap();
        assert!(
            station
                .steps
                .iter()
                .any(|e| names.iter().any(|n| matches(&map().scope, n, e))),
            "{id}'s patterns match no step"
        );
    }
}

/// The steps one real default run had (`docs/design/metro-map-plan.md`,
/// phase 1, on the lab server): each has its place, on a station the run
/// stops at or in the reference's preparation, every stop has one, and the
/// rows know each.
#[test]
fn the_real_runs_steps_fit_the_route() {
    let Some((_, names)) = list(REAL_RUN) else {
        panic!("{REAL_RUN} is missing: record it from a real default run");
    };
    let (_, pin) = list(PIN_STEPS).unwrap();
    for name in &names {
        assert!(pin.contains(name), "{name} is not a step of the pin");
        match place(table(), name) {
            Some(Place::Reference) => {}
            Some(Place::Station(id)) => {
                assert!(
                    stops().contains(&id) || id == "fastq_in",
                    "{name} ran at {id}, which the route passes"
                );
            }
            None => panic!("{name} has no place"),
        }
        assert!(
            super::super::state::classify(name).is_some(),
            "the rows don't know {name}"
        );
    }
    for id in stops() {
        assert!(
            names
                .iter()
                .any(|n| place(table(), n) == Some(Place::Station(id))),
            "the route stops at {id}, but the real run had no step there"
        );
    }
}

// ---- The fold's examples ---------------------------------------------

fn sample(name: &str, lanes: usize) -> SheetSample {
    SheetSample {
        name: name.into(),
        paired: true,
        lanes: (0..lanes)
            .map(|i| {
                [
                    format!("{name}_{i}_R1.fq.gz"),
                    format!("{name}_{i}_R2.fq.gz"),
                ]
            })
            .collect(),
        bytes: 1,
        atac: None,
    }
}

fn task(process: &str, tag: &str, state: TaskState) -> Task {
    Task {
        process: format!("NFCORE_RNASEQ:RNASEQ:{process}"),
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

fn fold_run(
    samples: &[SheetSample],
    tasks: Vec<Task>,
    running: bool,
) -> sandhill_proto::PipelineMap {
    let names: Vec<String> = samples.iter().map(|s| s.name.clone()).collect();
    let run = RunOf {
        samples,
        groups_pass: &[],
        spike_in: false,
    };
    stations(table(), &progress(tasks), &run, running, move |tag| {
        names.iter().find(|n| *n == tag).cloned()
    })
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

const STAR: &str = "ALIGN_STAR:STAR_ALIGN";
const SORT: &str = "ALIGN_STAR:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_SORT";

#[test]
fn a_station_fills_as_its_samples_finish() {
    let samples = [sample("A", 1), sample("B", 1), sample("C", 1)];
    let m = fold_run(
        &samples,
        vec![
            task(STAR, "A", TaskState::Completed),
            task(SORT, "A", TaskState::Completed),
            task(STAR, "B", TaskState::Running),
        ],
        true,
    );
    let star = station(&m, "star");
    assert_eq!(
        (star.state, star.done, star.total, star.running),
        (State::Running, 1, 3, 1)
    );
    // Stopped: nothing runs; the station is part done.
    let m = fold_run(
        &samples,
        vec![
            task(STAR, "A", TaskState::Completed),
            task(STAR, "B", TaskState::Running),
        ],
        false,
    );
    assert_eq!(station(&m, "star").state, State::PartDone);
    assert_eq!(station(&m, "star").running, 0);
    // Waiting, and the steps this run skips.
    assert_eq!(station(&m, "salmon_quant").state, State::Waiting);
    assert_eq!(station(&m, "bbsplit").state, State::NotInRun);
    assert_eq!(station(&m, "bbsplit").route, Route::Pass);
    assert!(
        m.stations.iter().all(|s| s.id != "hisat2_align"),
        "another line's station is listed"
    );
}

#[test]
fn a_station_is_done_when_its_helpers_are() {
    let samples = [sample("A", 1)];
    let m = fold_run(
        &samples,
        vec![
            task(STAR, "A", TaskState::Completed),
            task(SORT, "A", TaskState::Running),
        ],
        true,
    );
    assert_eq!(station(&m, "star").state, State::Running);
    let m = fold_run(
        &samples,
        vec![
            task(STAR, "A", TaskState::Completed),
            task(SORT, "A", TaskState::Completed),
        ],
        true,
    );
    assert_eq!(station(&m, "star").state, State::Done);
}

/// Seen in the real run: the small sample for the strandedness was taken
/// for every sample long before Salmon guessed it (Salmon waited for its
/// index), and the station must not look done meanwhile.
#[test]
fn a_helper_before_the_pictured_step_doesnt_make_a_station_done() {
    let samples = [sample("A", 1), sample("B", 1)];
    let subsample = "FASTQ_QC_TRIM_FILTER_SETSTRANDEDNESS:FASTQ_SUBSAMPLE_FQ_SALMON:FQ_SUBSAMPLE";
    let guess = "FASTQ_QC_TRIM_FILTER_SETSTRANDEDNESS:FASTQ_SUBSAMPLE_FQ_SALMON:SALMON_QUANT";
    let m = fold_run(
        &samples,
        vec![
            task(subsample, "A", TaskState::Completed),
            task(subsample, "B", TaskState::Completed),
        ],
        true,
    );
    let strand = station(&m, "infer_strandedness");
    assert_eq!((strand.state, strand.done), (State::Waiting, 0));
    let m = fold_run(
        &samples,
        vec![
            task(subsample, "A", TaskState::Completed),
            task(subsample, "B", TaskState::Completed),
            task(guess, "A", TaskState::Completed),
        ],
        true,
    );
    let strand = station(&m, "infer_strandedness");
    assert_eq!((strand.state, strand.done), (State::PartDone, 1));
    // The file mark has no step of its own: its file check makes it done.
    let lint = "FASTQ_QC_TRIM_FILTER_SETSTRANDEDNESS:FQ_LINT";
    let m = fold_run(
        &samples,
        vec![
            task(lint, "A", TaskState::Completed),
            task(lint, "B", TaskState::Completed),
        ],
        true,
    );
    assert_eq!(station(&m, "fastq_in").state, State::Done);
}

/// Seen in the real run: Stop left STAR's running task FAILED with exit
/// 129; a stopped run's killed steps are stopped, not failed.
#[test]
fn a_step_killed_by_stop_is_not_a_failure() {
    use sandhill_proto::PipelineStage;
    let samples = [sample("A", 1), sample("B", 1)];
    let mut killed = task(STAR, "A", TaskState::Failed);
    killed.exit = Some(129);
    let mut real = task(STAR, "B", TaskState::Failed);
    real.exit = Some(1);
    let mut p = progress(vec![killed, real]);
    p.stage = PipelineStage::Stopped;
    crate::quick::reads::pipeline::events::stop_kills_are_not_failures(&mut p);
    let names: Vec<String> = samples.iter().map(|s| s.name.clone()).collect();
    let run = RunOf {
        samples: &samples,
        groups_pass: &[],
        spike_in: false,
    };
    let m = stations(table(), &p, &run, false, move |tag| {
        names.iter().find(|n| *n == tag).cloned()
    });
    // B's step failed by itself (exit 1): still a failure; A's was killed.
    assert_eq!(station(&m, "star").failed, vec!["B".to_owned()]);
    // The rows say the same: A stopped, B failed.
    let all = vec!["A".to_owned(), "B".to_owned()];
    use sandhill_proto::PipelineSampleStage;
    assert_ne!(
        super::super::state::sample_view(&p, "A", &all, false).stage,
        PipelineSampleStage::Failed
    );
    assert_eq!(
        super::super::state::sample_view(&p, "B", &all, false).stage,
        PipelineSampleStage::Failed
    );
    // A run that failed by itself keeps its killed steps' record.
    let mut killed = task(STAR, "A", TaskState::Failed);
    killed.exit = Some(143);
    let mut p = progress(vec![killed]);
    p.stage = PipelineStage::Failed;
    crate::quick::reads::pipeline::events::stop_kills_are_not_failures(&mut p);
    assert!(p.tasks.values().all(|t| t.state == TaskState::Failed));
}

#[test]
fn failed_wins_and_is_named() {
    let samples = [sample("A", 1), sample("B", 1)];
    let m = fold_run(
        &samples,
        vec![
            task(STAR, "A", TaskState::Failed),
            task(STAR, "B", TaskState::Running),
        ],
        true,
    );
    let star = station(&m, "star");
    assert_eq!(star.state, State::Failed);
    assert_eq!(star.failed, vec!["A".to_owned()]);
}

#[test]
fn a_sample_tried_again_counts_as_running() {
    let samples = [sample("A", 1)];
    let mut first = task(STAR, "A", TaskState::Failed);
    first.retried = true;
    let m = fold_run(&samples, vec![first.clone()], true);
    let star = station(&m, "star");
    assert_eq!((star.state, star.retrying), (State::Running, true));
    let mut second = task(STAR, "A", TaskState::Completed);
    second.attempt = 2;
    let m = fold_run(&samples, vec![first, second], true);
    assert_eq!(station(&m, "star").state, State::Done);
}

#[test]
fn steps_kept_from_an_earlier_attempt_are_reused() {
    let samples = [sample("A", 1), sample("B", 1)];
    let m = fold_run(
        &samples,
        vec![
            task(STAR, "A", TaskState::Cached),
            task(STAR, "B", TaskState::Cached),
            task("QUANTIFY_BAM_SALMON:SALMON_QUANT", "A", TaskState::Cached),
            task(
                "QUANTIFY_BAM_SALMON:SALMON_QUANT",
                "B",
                TaskState::Completed,
            ),
        ],
        true,
    );
    assert_eq!(station(&m, "star").state, State::Reused);
    let salmon = station(&m, "salmon_quant");
    assert_eq!((salmon.state, salmon.reused), (State::Done, 1));
}

#[test]
fn cat_fastq_is_a_stop_only_when_a_sample_has_lanes() {
    let one = [sample("A", 1), sample("B", 1)];
    let m = fold_run(&one, vec![], true);
    assert_eq!(station(&m, "cat_fastq").route, Route::Pass);
    assert_eq!(station(&m, "cat_fastq").state, State::NotInRun);
    let lanes = [sample("A", 2), sample("B", 1)];
    let m = fold_run(&lanes, vec![], true);
    let cat = station(&m, "cat_fastq");
    assert_eq!(
        (cat.route, cat.state, cat.total),
        (Route::Stop, State::Waiting, 1)
    );
}

#[test]
fn study_stations_count_one_and_the_report_follows_multiqc() {
    let samples = [sample("A", 1), sample("B", 1)];
    let m = fold_run(
        &samples,
        vec![task("MULTIQC_RNASEQ:MULTIQC", "", TaskState::Completed)],
        true,
    );
    let multiqc = station(&m, "multiqc_final");
    assert_eq!(
        (multiqc.state, multiqc.done, multiqc.total),
        (State::Done, 1, 1)
    );
    assert_eq!(station(&m, "report_final").state, State::Done);
    // Another line's MultiQC isn't listed: it is not in this run.
    assert!(m.stations.iter().all(|s| s.id != "multiqc_bowtie2"));
}

#[test]
fn reference_steps_have_no_station_and_unknown_steps_are_named() {
    let samples = [sample("A", 1)];
    let mut gunzip = task("X", "", TaskState::Running);
    gunzip.process = "NFCORE_RNASEQ:PREPARE_GENOME_REFERENCES:GUNZIP_FASTA".into();
    let m = fold_run(
        &samples,
        vec![gunzip, task("SAMTOOLS_NEWSTEP", "A", TaskState::Running)],
        true,
    );
    assert!(m.stations.iter().all(|s| s.state != State::Running));
    assert_eq!(m.unplaced.len(), 1);
    assert_eq!(m.unplaced[0].name, "SAMTOOLS_NEWSTEP");
}

#[test]
fn the_route_matches_the_drawings_line() {
    let samples = [sample("A", 1)];
    let m = fold_run(&samples, vec![], true);
    assert_eq!(m.line, "star_salmon");
    assert_eq!(m.commit, PIN.commit);
    let listed: Vec<&str> = m.stations.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(listed.len(), RNASEQ_ROUTE.len());
}

// ---- The property test --------------------------------------------------

/// Names of steps a run can have: the route's, a helper, a reference step,
/// another line's, and ones the table doesn't know.
const NAMES: &[&str] = &[
    STAR,
    SORT,
    "QUANTIFY_BAM_SALMON:SALMON_QUANT",
    "BAM_MARKDUPLICATES_PICARD:PICARD_MARKDUPLICATES",
    "BAM_QC_RNASEQ:SAMTOOLS_SORT_QUALIMAP",
    "BAM_QC_RNASEQ:QUALIMAP_RNASEQ",
    "FASTQ_QC_TRIM_FILTER_SETSTRANDEDNESS:FQ_LINT",
    "FASTQ_QC_TRIM_FILTER_SETSTRANDEDNESS:CAT_FASTQ",
    "MULTIQC_RNASEQ:MULTIQC",
    "FASTQ_ALIGN_HISAT2:HISAT2_ALIGN",
    // A helper that runs before its station's own step, and that step.
    "FASTQ_QC_TRIM_FILTER_SETSTRANDEDNESS:FASTQ_SUBSAMPLE_FQ_SALMON:FQ_SUBSAMPLE",
    "FASTQ_QC_TRIM_FILTER_SETSTRANDEDNESS:FASTQ_SUBSAMPLE_FQ_SALMON:SALMON_QUANT",
    "SOMETHING_NEW",
    "ANOTHER:UNKNOWN_STEP",
];

fn any_task() -> impl Strategy<Value = Task> {
    (
        0..NAMES.len(),
        prop_oneof![Just(""), Just("A"), Just("B"), Just("C"), Just("Z")],
        prop_oneof![
            Just(TaskState::Running),
            Just(TaskState::Completed),
            Just(TaskState::Cached),
            Just(TaskState::Failed),
            Just(TaskState::Aborted),
        ],
        1u32..4,
        any::<bool>(),
    )
        .prop_map(|(n, tag, state, attempt, retried)| {
            let mut t = task(NAMES[n], tag, state);
            t.attempt = attempt;
            t.retried = retried;
            t
        })
}

fn rank(state: State) -> u8 {
    match state {
        State::Failed => 5,
        State::Running => 4,
        State::Done | State::Reused => 3,
        State::PartDone => 2,
        State::Waiting => 1,
        State::NotInRun => 0,
    }
}

proptest! {
    /// For any mix of tasks and states: a station's state follows the
    /// order (failed, then running, done, part done, waiting), its done
    /// count never passes its total, and a step outside the table changes
    /// no station.
    #[test]
    fn stations_follow_their_order(
        tasks in proptest::collection::vec(any_task(), 0..40),
        lanes in 1usize..3,
        running in any::<bool>(),
    ) {
        let samples = [sample("A", lanes), sample("B", 1), sample("C", 1)];
        let m = fold_run(&samples, tasks.clone(), running);
        for s in &m.stations {
            prop_assert!(s.done <= s.total, "{}: {} of {}", s.id, s.done, s.total);
            prop_assert!(s.reused <= s.done, "{}", s.id);
            prop_assert_eq!(s.state == State::Failed, !s.failed.is_empty(), "{}", s.id);
            if s.state != State::Failed {
                prop_assert_eq!(s.state == State::Running, s.running > 0, "{}", s.id);
            }
            if !running {
                prop_assert_eq!(s.running, 0);
            }
            if s.state == State::PartDone {
                prop_assert!(s.done > 0 && s.done < s.total);
            }
            let _ = rank(s.state);
        }
        let known: Vec<Task> = tasks
            .iter()
            .filter(|t| place(table(), &t.process).is_some())
            .cloned()
            .collect();
        let without = fold_run(&samples, known, running);
        prop_assert_eq!(&m.stations, &without.stations);
        // A station with steps of its own counts a sample done only when
        // that sample has a finished task of the station's own step.
        for s in &m.stations {
            let Some(drawn) = map().stations.iter().find(|d| d.id == s.id) else { continue };
            if drawn.steps.is_empty() {
                continue;
            }
            let mut own_done: Vec<String> = tasks
                .iter()
                .filter(|t| matches!(t.state, TaskState::Completed | TaskState::Cached))
                .filter(|t| place(table(), &t.process) == Some(Place::Station(s.id.as_str())))
                .filter(|t| drawn.steps.iter().any(|e| matches(&map().scope, &t.process, e)))
                .map(|t| {
                    let tag = t.tag.clone().unwrap_or_default();
                    if ["A", "B", "C"].contains(&tag.as_str()) { tag } else { String::new() }
                })
                .collect();
            own_done.sort();
            own_done.dedup();
            prop_assert!(
                s.done as usize <= own_done.len(),
                "{} counts {} done with {} samples' own step finished",
                s.id,
                s.done,
                own_done.len()
            );
        }
    }
}

// ---- A station's popup ---------------------------------------------------

fn rows_of(
    samples: &[SheetSample],
    tasks: Vec<Task>,
    running: bool,
    id: &str,
    now: u64,
) -> sandhill_proto::PipelineStationDetail {
    let names: Vec<String> = samples.iter().map(|s| s.name.clone()).collect();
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
            sample_for_tag: move |tag: &str| names.iter().find(|n| *n == tag).cloned(),
            log_of: |t: &Task| t.workdir.as_ref().map(|d| format!("{d}/.command.log")),
            now,
        },
    )
}

fn at(task: Task, dir: &str, submitted_at: u64, realtime_ms: Option<u64>) -> Task {
    Task {
        workdir: Some(dir.to_owned()),
        submitted_at,
        realtime_ms,
        ..task
    }
}

#[test]
fn a_stations_popup_has_a_row_for_each_sample() {
    use sandhill_proto::PipelineStationRowState as Row;
    let samples = [
        sample("Control_1", 1),
        sample("Control_2", 1),
        sample("TGFb_1", 1),
        sample("TGFb_2", 1),
        sample("TGFb_3", 1),
    ];
    let mut tried = at(task(STAR, "TGFb_2", TaskState::Failed), "/w/c1", 300, None);
    tried.retried = true;
    let detail = rows_of(
        &samples,
        vec![
            at(
                task(STAR, "Control_1", TaskState::Completed),
                "/w/a1",
                0,
                Some(848_400),
            ),
            at(
                task(SORT, "Control_1", TaskState::Completed),
                "/w/a2",
                900,
                Some(30_000),
            ),
            at(
                task(STAR, "Control_2", TaskState::Cached),
                "/w/b1",
                0,
                Some(801_000),
            ),
            at(task(STAR, "TGFb_1", TaskState::Running), "/w/d1", 448, None),
            tried,
            at(
                task(STAR, "TGFb_3", TaskState::Failed),
                "/w/e1",
                100,
                Some(60_000),
            ),
        ],
        true,
        "star",
        1000,
    );
    let rows: Vec<(&str, Row, Option<u64>, Option<&str>)> = detail
        .rows
        .iter()
        .map(|r| (r.sample.as_str(), r.state, r.seconds, r.log.as_deref()))
        .collect();
    assert_eq!(
        rows,
        vec![
            // The station's own step's log, not its helper's.
            (
                "Control_1",
                Row::Done,
                Some(878),
                Some("/w/a1/.command.log")
            ),
            (
                "Control_2",
                Row::Reused,
                Some(801),
                Some("/w/b1/.command.log")
            ),
            (
                "TGFb_1",
                Row::Running,
                Some(552),
                Some("/w/d1/.command.log")
            ),
            (
                "TGFb_2",
                Row::TryingAgain,
                Some(700),
                Some("/w/c1/.command.log")
            ),
            ("TGFb_3", Row::Failed, Some(60), Some("/w/e1/.command.log")),
        ]
    );
    assert!(!detail.logs_gone);
    // A sample the run hasn't reached waits, with no time and no Log.
    let detail = rows_of(&[sample("A", 1), sample("B", 1)], vec![], true, "star", 5);
    assert!(
        detail
            .rows
            .iter()
            .all(|r| r.state == Row::Waiting && r.seconds.is_none() && r.log.is_none())
    );
    assert_eq!(detail.rows.len(), 2);
}

#[test]
fn a_study_station_has_one_row_and_stopped_steps_say_so() {
    use sandhill_proto::PipelineStationRowState as Row;
    let samples = [sample("A", 1), sample("B", 1)];
    let detail = rows_of(
        &samples,
        vec![at(
            task("MULTIQC_RNASEQ:MULTIQC", "", TaskState::Completed),
            "/w/m",
            0,
            Some(5_000),
        )],
        false,
        "multiqc_final",
        10,
    );
    assert_eq!(detail.rows.len(), 1);
    assert_eq!(
        (detail.rows[0].sample.as_str(), detail.rows[0].state),
        ("", Row::Done)
    );
    // Stopped: the step Stop ended and one left running say Stopped.
    let detail = rows_of(
        &samples,
        vec![
            at(task(STAR, "A", TaskState::Aborted), "/w/a", 0, None),
            at(task(STAR, "B", TaskState::Running), "/w/b", 0, None),
        ],
        false,
        "star",
        10,
    );
    assert!(detail.rows.iter().all(|r| r.state == Row::Stopped));
    // A helper finished before the pictured step began: still waiting,
    // with no Log.
    let detail = rows_of(
        &samples,
        vec![at(
            task("FQ_SUBSAMPLE", "A", TaskState::Completed),
            "/w/s",
            0,
            Some(1),
        )],
        true,
        "infer_strandedness",
        10,
    );
    assert_eq!(
        (detail.rows[0].state, detail.rows[0].log.as_deref()),
        (Row::Waiting, None)
    );
}

/// The shrunk counterexample `a_popup_agrees_with_its_station` found: a
/// MultiQC step tagged with a sample made MultiQC part done, and the
/// report's mark counted itself done while it said waiting.
#[test]
fn the_reports_mark_counts_done_only_when_it_is() {
    use sandhill_proto::PipelineStationRowState as Row;
    let samples = [sample("A", 1), sample("B", 1), sample("C", 1)];
    let tasks = vec![task("MULTIQC_RNASEQ:MULTIQC", "A", TaskState::Completed)];
    let m = fold_run(&samples, tasks.clone(), false);
    let report = station(&m, "report_final");
    assert_eq!(
        (report.state, report.done, report.total),
        (State::Waiting, 0, 1)
    );
    let detail = rows_of(&samples, tasks, false, "report_final", 0);
    assert_eq!(detail.rows.len(), 1);
    assert_eq!(detail.rows[0].state, Row::Waiting);
}

#[test]
fn cat_fastqs_popup_lists_only_samples_with_lanes() {
    let samples = [sample("A", 2), sample("B", 1)];
    let detail = rows_of(&samples, vec![], true, "cat_fastq", 0);
    let names: Vec<&str> = detail.rows.iter().map(|r| r.sample.as_str()).collect();
    assert_eq!(names, ["A"]);
}

proptest! {
    /// For any mix of tasks: a station's popup agrees with its place on the
    /// map. One row for each sample it counts, and at a station of samples
    /// one more for a step of the whole study there, which counts only
    /// when it runs or fails; its done, reused, running and failed rows are
    /// the map's counts; a waiting row has no time and no Log.
    #[test]
    fn a_popup_agrees_with_its_station(
        tasks in proptest::collection::vec(any_task(), 0..40),
        running in any::<bool>(),
    ) {
        use sandhill_proto::PipelineStationRowState as Row;
        let samples = [sample("A", 1), sample("B", 1), sample("C", 1)];
        let tasks: Vec<Task> = tasks
            .into_iter()
            .enumerate()
            .map(|(i, t)| Task { workdir: Some(format!("/w/{i}")), ..t })
            .collect();
        let m = fold_run(&samples, tasks.clone(), running);
        for s in &m.stations {
            let detail = rows_of(&samples, tasks.clone(), running, &s.id, 10);
            // The report's mark is the study's too.
            let study = RNASEQ.study.contains(&s.id.as_str()) || s.id == "report_final";
            let unit = |r: &&sandhill_proto::PipelineStationRow| study || !r.sample.is_empty();
            let count = |f: &dyn Fn(Row) -> bool| {
                detail.rows.iter().filter(|r| f(r.state)).count() as u32
            };
            let count_units = |f: &dyn Fn(Row) -> bool| {
                detail.rows.iter().filter(unit).filter(|r| f(r.state)).count() as u32
            };
            prop_assert_eq!(detail.rows.iter().filter(unit).count() as u32, s.total, "{}", s.id);
            prop_assert!(
                detail.rows.iter().filter(|r| !unit(r)).count() <= 1,
                "{}: one row for the study's steps at most", s.id
            );
            prop_assert_eq!(count_units(&|r| matches!(r, Row::Done | Row::Reused)), s.done, "{}", s.id);
            prop_assert_eq!(count_units(&|r| r == Row::Reused), s.reused, "{}", s.id);
            prop_assert_eq!(
                count(&|r| matches!(r, Row::Running | Row::TryingAgain)),
                s.running,
                "{}",
                s.id
            );
            prop_assert_eq!(count(&|r| r == Row::Failed) as usize, s.failed.len(), "{}", s.id);
            prop_assert_eq!(count(&|r| r == Row::TryingAgain) > 0, s.retrying, "{}", s.id);
            for r in &detail.rows {
                if r.state == Row::Waiting {
                    prop_assert!(r.seconds.is_none() && r.log.is_none(), "{}: {:?}", s.id, r);
                }
            }
        }
    }
}

// ---- The rows' step table ----------------------------------------------

#[test]
fn the_rows_know_the_pins_new_names() {
    use sandhill_proto::{PipelineSampleStage as Stage, PipelineStudyStep as Study};

    use super::super::state::{Step, classify};
    let full = |tail: &str| format!("NFCORE_RNASEQ:RNASEQ:{tail}");
    assert_eq!(
        classify(&full("BAM_QC_RNASEQ:SAMTOOLS_SORT_QUALIMAP")),
        Some(Step::Sample(Stage::MeasuringQuality))
    );
    for name in ["SE_GENE_UNIFIED", "SE_TRANSCRIPT_UNIFIED"] {
        assert_eq!(
            classify(&full(&format!(
                "QUANTIFY_BAM_SALMON:QUANT_TXIMPORT_SUMMARIZEDEXPERIMENT:{name}"
            ))),
            Some(Step::Study(Study::AddingUpCounts))
        );
    }
    assert_eq!(
        classify(&full(
            "QUANTIFY_BAM_SALMON:QUANT_TXIMPORT_SUMMARIZEDEXPERIMENT:CUSTOM_TX2GENE"
        )),
        Some(Step::Study(Study::AddingUpCounts))
    );
    // Reference preparation stays the reference's.
    assert_eq!(
        classify("NFCORE_RNASEQ:PREPARE_GENOME_REFERENCES:GUNZIP_GTF"),
        Some(Step::Setup(
            sandhill_proto::PipelineSetupStep::PreparingReference
        ))
    );
}

/// Steps on the route's stations that a default run never runs, each with
/// what it needs.
const NOT_DEFAULT: &[&str] = &[
    // `use_sentieon_star`, `use_parabricks_star`.
    "SENTIEON_STAR_ALIGN",
    "PARABRICKS_RNA_FQ2BAM",
    // `trimmer = 'fastp'`.
    "FASTQ_FASTQC_UMITOOLS_FASTP:FASTQC_RAW",
    // `stringtie_ignore_gtf`.
    "STRINGTIE_MERGE",
    // `use_rustqc`.
    "RUSTQC",
    // Only for samples that failed a chosen check.
    "SAMPLE_CHECK_FAILED",
];

#[test]
fn the_rows_know_every_step_of_the_route_in_the_pin() {
    let (_, names) = list(PIN_STEPS).unwrap();
    let stops = stops();
    let unknown: Vec<&String> = names
        .iter()
        .filter(|n| !NOT_DEFAULT.iter().any(|x| n.ends_with(&format!(":{x}"))))
        .filter(|n| match place(table(), n) {
            Some(Place::Station(id)) => stops.contains(&id),
            Some(Place::Reference) => true,
            None => true,
        })
        .filter(|n| super::super::state::classify(n).is_none())
        .collect();
    assert!(unknown.is_empty(), "the rows don't know: {unknown:#?}");
}

// ---- The playback fixtures ---------------------------------------------

#[test]
fn the_playback_fixtures_use_the_pins_names() {
    let (_, pin) = list(PIN_STEPS).unwrap();
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for entry in std::fs::read_dir(fixtures().join("playback")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "tsv") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            if let Some(process) = line.split('\t').nth(1) {
                seen.insert(process.to_owned(), path.display().to_string());
            }
        }
    }
    let stale: Vec<(&String, &String)> = seen.iter().filter(|(p, _)| !pin.contains(p)).collect();
    assert!(stale.is_empty(), "names the pin doesn't have: {stale:#?}");
}

proptest! {
    /// For any tasks: in a stopped run no step that ended by a signal (or
    /// with no exit) and wasn't tried again stays failed, and every step
    /// that failed with an exit from 1 to 128 still fails; in a run that
    /// isn't stopped nothing changes.
    #[test]
    fn a_stop_turns_only_killed_steps_into_stopped_ones(
        tasks in proptest::collection::vec(
            (any_task(), proptest::option::of(-2i32..260)),
            0..30,
        ),
        stopped in any::<bool>(),
    ) {
        use sandhill_proto::PipelineStage;
        let tasks: Vec<Task> = tasks
            .into_iter()
            .map(|(mut t, exit)| {
                t.exit = exit;
                t
            })
            .collect();
        let mut p = progress(tasks.clone());
        p.stage = if stopped { PipelineStage::Stopped } else { PipelineStage::Failed };
        crate::quick::reads::pipeline::events::stop_kills_are_not_failures(&mut p);
        for (before, after) in tasks.iter().zip(p.tasks.values()) {
            let failure = before.exit.is_some_and(|e| (1..=128).contains(&e));
            if !stopped || before.state != TaskState::Failed || before.retried || failure {
                prop_assert_eq!(before.state, after.state);
            } else {
                prop_assert_eq!(after.state, TaskState::Aborted);
            }
        }
    }
}
