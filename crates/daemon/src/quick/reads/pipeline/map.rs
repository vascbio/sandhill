//! The metro map's stations for a run (`docs/design/metro-map-plan.md`,
//! sections 3 and 6; phase 1): nf-core's map file read once, Sandhill's
//! table of the default route (the stations it stops at or passes, the
//! helper steps that join a station, reference preparation, which has no
//! station), and each station's state folded from the run's tasks.
//!
//! The map file (`assets/quick/metro/`) is made by
//! `tools/metro-map/convert.py` from the pinned release's own map; its
//! `NOTICE` says how. A step belongs to a station when its full name ends
//! with `:` and one of the station's endings and the scope stands at its
//! start or after a colon before that (the file's `rule`).

use std::collections::BTreeMap;
use std::sync::LazyLock;

use sandhill_proto::{
    PipelineMap, PipelineStation, PipelineStationDetail, PipelineStationRoute as Route,
    PipelineStationRow, PipelineStationRowState as Row, PipelineStationState as State,
    PipelineStepState, PipelineUnplaced,
};
use serde::Deserialize;

use super::SheetSample;
use super::events::{Progress, Task, TaskState};

/// The part of a map file the daemon reads.
#[derive(Debug, Deserialize)]
pub(crate) struct MetroMap {
    pub pipeline: String,
    pub release: String,
    pub commit: String,
    pub scope: String,
    pub stations: Vec<MapStation>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct MapStation {
    pub id: String,
    /// The endings of the steps that belong here (none for a file mark).
    #[serde(default)]
    pub steps: Vec<String>,
}

/// nf-core/rnaseq 3.28.0's map, pinned with the release.
pub(crate) static RNASEQ_MAP: LazyLock<MetroMap> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../../assets/quick/metro/nf-core-rnaseq.json"
    ))
    .expect("the map file reads")
});

/// The line a default run takes: STAR then Salmon.
pub(crate) const LINE: &str = "star_salmon";

/// The default run's stations on that line, in order: stopped at (true),
/// or passed because nf-core's defaults skip them (read in the release's
/// `nextflow.config`: `with_umi = false`, `trimmer = 'trimgalore'`,
/// `skip_bbsplit = true`, `remove_ribo_rna = false`, `skip_preseq = true`,
/// `contaminant_screening = null`). Where the line splits around skipped
/// stations one branch is taken (RiboDetector's, Kraken2's). cat FASTQ is
/// decided by the sample sheet ([`route`]).
pub(crate) const ROUTE: &[(&str, bool)] = &[
    ("fastq_in", true),
    ("cat_fastq", true),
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

/// Stations with one task for the whole study, not one per sample.
const STUDY: &[&str] = &[
    "tximport_ga",
    "summarized_exp_ga",
    "deseq2_pca",
    "multiqc_final",
    "tximport_pa",
    "summarized_exp_pa",
    "multiqc_quant",
    "multiqc_bowtie2",
];

/// A step's place, exactly as written after the scope.
const EXACT: &[(&str, &str)] = &[
    // Indexes BAM files given as input: it stands in for alignment.
    ("SAMTOOLS_INDEX", "star"),
];

/// Helper steps beside a pictured tool, by ending: each joins the station
/// it serves (Q1094).
const HELPERS: &[(&str, &str)] = &[
    // The file check lights the FASTQ mark at the line's start.
    ("FQ_LINT", "fastq_in"),
    ("FQ_LINT_AFTER_TRIMMING", "trimgalore"),
    ("FQ_LINT_AFTER_BBSPLIT", "bbsplit"),
    ("FQ_LINT_AFTER_RIBO_REMOVAL", "fastqc_filtered"),
    // The small sample taken to tell the strandedness.
    (
        "FASTQ_SUBSAMPLE_FQ_SALMON:FQ_SUBSAMPLE",
        "infer_strandedness",
    ),
    (
        "FASTQ_SUBSAMPLE_FQ_SALMON:SALMON_INDEX",
        "infer_strandedness",
    ),
    ("FASTQ_REMOVE_RRNA:SORTMERNA_INDEX", "sortmerna"),
    ("FASTQ_REMOVE_RRNA:BOWTIE2_BUILD", "bowtie2_rrna"),
    ("FASTQ_REMOVE_RRNA:SAMTOOLS_FASTQ_BOWTIE2", "bowtie2_rrna"),
    ("FASTQ_REMOVE_RRNA:SAMTOOLS_VIEW_BOWTIE2", "bowtie2_rrna"),
    ("FASTQ_REMOVE_RRNA:SEQKIT_REPLACE", "bowtie2_rrna"),
    ("FASTQ_REMOVE_RRNA:SEQKIT_REPLACE_U2T", "bowtie2_rrna"),
    ("FASTQ_REMOVE_RRNA:SEQKIT_STATS", "ribodetector"),
    ("BAM_QC_RNASEQ:SAMTOOLS_SORT_QUALIMAP", "qualimap"),
    ("BAM_QC_RNASEQ:CUSTOM_MULTIQCCUSTOMBIOTYPE", "featurecounts"),
    ("UCSC_BEDCLIP", "bedgraph"),
    (
        "QUANTIFY_BAM_SALMON:QUANT_TXIMPORT_SUMMARIZEDEXPERIMENT:CUSTOM_TX2GENE",
        "tximport_ga",
    ),
    (
        "QUANTIFY_RSEM:QUANT_TXIMPORT_SUMMARIZEDEXPERIMENT:CUSTOM_TX2GENE",
        "tximport_ga",
    ),
    (
        "QUANTIFY_PSEUDO_ALIGNMENT:QUANT_TXIMPORT_SUMMARIZEDEXPERIMENT:CUSTOM_TX2GENE",
        "tximport_pa",
    ),
    ("QUANTIFY_RSEM:CUSTOM_RSEMMERGECOUNTS", "rsem"),
    ("BRACKEN", "kraken2"),
    // RustQC stands in for RSeQC and its neighbours when asked for.
    ("RUSTQC", "rseqc"),
    // Fails the run at its end for samples that failed a chosen check.
    ("SAMPLE_CHECK_FAILED", "multiqc_final"),
];

/// Sorting, indexing and counting after a tool join that tool's station,
/// by the subworkflow they run in.
const UNDER: &[(&str, &str)] = &[
    ("ALIGN_STAR", "star"),
    ("FASTQ_ALIGN_HISAT2", "hisat2_align"),
    ("ALIGN_BOWTIE2", "bowtie2_align"),
    ("BAM_DEDUP_UMI", "umi_tools_dedup"),
    ("BAM_MARKDUPLICATES_PICARD", "picard"),
    ("BAM_STRINGTIE_MERGE", "stringtie"),
];

/// Reference preparation: no station; the setting-up lines say it (Q1094).
const REFERENCE: &[&str] = &["PREPARE_GENOME_REFERENCES", "PREPARE_GENOME_INDICES"];

/// Where a step goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place<'a> {
    Station(&'a str),
    Reference,
}

/// The file's own rule: `name` ends with `:ending`, and the scope followed
/// by `:` stands at its start or after a colon before that.
pub(crate) fn matches(scope: &str, name: &str, ending: &str) -> bool {
    let up = name.to_ascii_uppercase();
    let end = format!(":{}", ending.to_ascii_uppercase());
    if !up.ends_with(&end) {
        return false;
    }
    let head = &up[..up.len() - end.len() + 1];
    let scope = format!("{}:", scope.to_ascii_uppercase());
    head.starts_with(&scope) || head.contains(&format!(":{scope}"))
}

/// Where a step of the run goes on `map`, or nowhere.
pub(crate) fn place<'a>(map: &'a MetroMap, name: &str) -> Option<Place<'a>> {
    let segments: Vec<&str> = name.split(':').collect();
    if segments.iter().any(|s| REFERENCE.contains(s)) {
        return Some(Place::Reference);
    }
    let station = |id: &str| {
        map.stations
            .iter()
            .find(|s| s.id == id)
            .map(|s| Place::Station(s.id.as_str()))
    };
    let tail = name
        .to_ascii_uppercase()
        .strip_prefix(&format!("{}:", map.scope.to_ascii_uppercase()))
        .map(str::to_owned);
    if let Some((_, id)) = EXACT.iter().find(|(t, _)| tail.as_deref() == Some(*t)) {
        return station(id);
    }
    if let Some((_, id)) = HELPERS
        .iter()
        .find(|(ending, _)| matches(&map.scope, name, ending))
    {
        return station(id);
    }
    let found: Vec<&MapStation> = map
        .stations
        .iter()
        .filter(|s| s.steps.iter().any(|e| matches(&map.scope, name, e)))
        .collect();
    // A step on several stations (MultiQC, drawn once for each family of
    // lines) goes to the one this run stops at.
    if let Some(s) = found
        .iter()
        .find(|s| ROUTE.iter().any(|(id, stop)| *stop && *id == s.id))
        .or(found.first())
    {
        return Some(Place::Station(s.id.as_str()));
    }
    UNDER
        .iter()
        .find(|(segment, _)| segments.contains(segment))
        .and_then(|(_, id)| station(id))
}

/// Each station's part in this run: stopped at or passed on the default
/// line, else another line's. cat FASTQ is a stop only when a sample has
/// more than one file for a read, as Sandhill's own sheet says (Q1121).
pub(crate) fn route<'a>(map: &'a MetroMap, samples: &[SheetSample]) -> Vec<(&'a str, Route)> {
    let joins = samples.iter().any(|s| s.lanes.len() > 1);
    map.stations
        .iter()
        .map(|s| {
            let id = s.id.as_str();
            let part = match ROUTE.iter().find(|(r, _)| *r == id) {
                Some(("cat_fastq", _)) if !joins => Route::Pass,
                Some((_, true)) => Route::Stop,
                Some((_, false)) => Route::Pass,
                None => Route::Off,
            };
            (id, part)
        })
        .collect()
}

/// A station's tasks by sample ("" for the study's), each with whether it
/// is the station's own pictured step.
type Units<'a> = BTreeMap<String, Vec<(&'a Task, bool)>>;

fn finished(task: &Task) -> bool {
    matches!(task.state, TaskState::Completed | TaskState::Cached)
}

fn failed_for_good(task: &Task) -> bool {
    task.state == TaskState::Failed && !task.retried
}

/// The stations of a run, from its tasks: `samples` are the run's active
/// samples, `sample_for_tag` names the sample a task's tag belongs to.
pub(crate) fn stations(
    map: &MetroMap,
    progress: &Progress,
    samples: &[SheetSample],
    running: bool,
    sample_for_tag: impl Fn(&str) -> Option<String>,
) -> PipelineMap {
    let (mut at, unplaced) = group(map, progress, running, &sample_for_tag);
    let mut out = Vec::new();
    let mut multiqc = None;
    for (id, part) in route(map, samples) {
        let units = at.remove(id).unwrap_or_default();
        if part == Route::Off && units.is_empty() {
            continue;
        }
        // The sheet's samples, and any other one a step here ran for.
        let total = total(id, samples, &units);
        let pictured = map
            .stations
            .iter()
            .any(|s| s.id == id && !s.steps.is_empty());
        let mut station = fold(id, part, total, &units, running, pictured);
        if id == "multiqc_final" {
            multiqc = Some(station.state);
        }
        if id == "report_final" {
            // The report is MultiQC's: the mark is done when MultiQC is.
            station.total = 1;
            if let Some(state) = multiqc {
                station.state = report_state(state);
                station.done = u32::from(station.state != State::Waiting);
                station.reused = u32::from(station.state == State::Reused);
            }
        }
        out.push(station);
    }
    PipelineMap {
        pipeline: map.pipeline.clone(),
        release: map.release.clone(),
        commit: map.commit.clone(),
        line: LINE.into(),
        stations: out,
        unplaced: unplaced
            .into_iter()
            .map(|(name, state)| PipelineUnplaced { name, state })
            .collect(),
    }
}

/// The run's tasks by station and sample ("" for the study's), each with
/// whether it is the station's own pictured step (one of its patterns),
/// not a helper beside it; and the steps with no place.
fn group<'a>(
    map: &'a MetroMap,
    progress: &'a Progress,
    running: bool,
    sample_for_tag: &impl Fn(&str) -> Option<String>,
) -> (
    BTreeMap<&'a str, Units<'a>>,
    BTreeMap<String, PipelineStepState>,
) {
    let mut at: BTreeMap<&str, Units> = BTreeMap::new();
    let mut unplaced: BTreeMap<String, PipelineStepState> = BTreeMap::new();
    for task in progress.tasks.values() {
        match place(map, &task.process) {
            Some(Place::Station(id)) => {
                let unit = task
                    .tag
                    .as_deref()
                    .and_then(sample_for_tag)
                    .unwrap_or_default();
                let own = map.stations.iter().find(|s| s.id == id).is_some_and(|s| {
                    s.steps
                        .iter()
                        .any(|e| matches(&map.scope, &task.process, e))
                });
                at.entry(id)
                    .or_default()
                    .entry(unit)
                    .or_default()
                    .push((task, own));
            }
            Some(Place::Reference) => {}
            None => {
                let name = task
                    .process
                    .rsplit(':')
                    .next()
                    .unwrap_or(&task.process)
                    .to_owned();
                let state = step_state(&[task], running);
                let entry = unplaced.entry(name).or_insert(state);
                *entry = worse(*entry, state);
            }
        }
    }
    (at, unplaced)
}

/// What a station's rows are read with: the sample a task's tag belongs
/// to, a task's log while it is there, and the time now (Unix seconds).
pub(crate) struct RowsWith<T, L> {
    pub sample_for_tag: T,
    pub log_of: L,
    pub now: u64,
}

/// One station's samples for its popup (`docs/design/metro-map-plan.md`,
/// phase 2): each sample's state there, how long its steps there took or
/// have run (`now`, Unix seconds), and the log of its step there
/// (`log_of`, the file Show the Step's Log opens) while the work folder
/// holds it.
pub(crate) fn station_rows(
    map: &MetroMap,
    progress: &Progress,
    samples: &[SheetSample],
    running: bool,
    id: &str,
    with: RowsWith<impl Fn(&str) -> Option<String>, impl Fn(&Task) -> Option<String>>,
) -> PipelineStationDetail {
    let RowsWith {
        sample_for_tag,
        log_of,
        now,
    } = with;
    let (mut at, _) = group(map, progress, running, &sample_for_tag);
    if id == "report_final" {
        // The report is MultiQC's: done when MultiQC is, with its log.
        let units = at.remove("multiqc_final").unwrap_or_default();
        let pictured = map
            .stations
            .iter()
            .any(|s| s.id == "multiqc_final" && !s.steps.is_empty());
        let total = total("multiqc_final", samples, &units);
        let multiqc = fold(
            "multiqc_final",
            Route::Stop,
            total,
            &units,
            running,
            pictured,
        );
        let seen = units.get("").map(Vec::as_slice).unwrap_or_default();
        let mut row = row(String::new(), seen, pictured, running, now, &log_of);
        row.state = match report_state(multiqc.state) {
            State::Done => Row::Done,
            State::Reused => Row::Reused,
            _ => Row::Waiting,
        };
        if row.state == Row::Waiting {
            (row.seconds, row.log) = (None, None);
        }
        return PipelineStationDetail {
            id: id.to_owned(),
            rows: vec![row],
            logs_gone: progress.work_deleted,
        };
    }
    let mut units = at.remove(id).unwrap_or_default();
    let pictured = map
        .stations
        .iter()
        .any(|s| s.id == id && !s.steps.is_empty());
    let names = expected(id, samples);
    let mut rows: Vec<PipelineStationRow> = names
        .into_iter()
        .map(|name| {
            let seen = units.remove(&name).unwrap_or_default();
            row(name, &seen, pictured, running, now, &log_of)
        })
        .collect();
    // A step that ran for a sample the sheet didn't foresee.
    for (name, seen) in units {
        rows.push(row(name, &seen, pictured, running, now, &log_of));
    }
    PipelineStationDetail {
        id: id.to_owned(),
        rows,
        logs_gone: progress.work_deleted,
    }
}

/// The samples a station serves, in the sheet's order: the study's one
/// ("") at a study station, the samples with more than one lane at
/// cat_fastq, every sample elsewhere.
fn expected(id: &str, samples: &[SheetSample]) -> Vec<String> {
    if STUDY.contains(&id) {
        vec![String::new()]
    } else {
        samples
            .iter()
            .filter(|s| id != "cat_fastq" || s.lanes.len() > 1)
            .map(|s| s.name.clone())
            .collect()
    }
}

/// How many samples a station counts: the ones it serves, and any other
/// one a step there ran for.
fn total(id: &str, samples: &[SheetSample], units: &Units) -> u32 {
    let names = expected(id, samples);
    (names.len() + units.keys().filter(|k| !names.contains(k)).count()) as u32
}

/// The report's mark, from MultiQC's: done (or reused) when MultiQC is,
/// waiting until then.
fn report_state(multiqc: State) -> State {
    match multiqc {
        State::Done | State::Reused => multiqc,
        _ => State::Waiting,
    }
}

/// A failed attempt nf-core tries again, with no later attempt yet.
fn trying_again(task: &Task, tasks: &[&Task]) -> bool {
    task.state == TaskState::Failed
        && task.retried
        && !tasks
            .iter()
            .any(|o| o.process == task.process && o.attempt > task.attempt)
}

/// One sample's (or the study's) state at a station, from its tasks there,
/// each with whether it is the station's own pictured step. The map's
/// counts and the popup's rows both come from it. A sample is done here
/// when every task has finished (or failed and was tried again) and, if
/// the station has steps of its own, one of those finished.
fn unit_state(seen: &[(&Task, bool)], pictured: bool, running: bool) -> Row {
    let tasks: Vec<&Task> = seen.iter().map(|(t, _)| *t).collect();
    if tasks.is_empty() {
        return Row::Waiting;
    }
    if tasks.iter().any(|t| failed_for_good(t)) {
        return Row::Failed;
    }
    let busy = tasks
        .iter()
        .any(|t| t.state == TaskState::Running || trying_again(t, &tasks));
    if running && busy {
        return if tasks.iter().any(|t| t.retried) {
            Row::TryingAgain
        } else {
            Row::Running
        };
    }
    let own_done = !pictured || seen.iter().any(|(t, own)| *own && finished(t));
    if own_done
        && tasks
            .iter()
            .all(|t| finished(t) || (t.retried && t.state == TaskState::Failed))
        && tasks.iter().any(|t| finished(t))
    {
        return if tasks
            .iter()
            .filter(|t| finished(t))
            .all(|t| t.state == TaskState::Cached)
        {
            Row::Reused
        } else {
            Row::Done
        };
    }
    if tasks
        .iter()
        .any(|t| t.state == TaskState::Aborted || (!running && t.state == TaskState::Running))
    {
        Row::Stopped
    } else {
        Row::Waiting
    }
}

/// One sample's row at a station.
fn row(
    sample: String,
    seen: &[(&Task, bool)],
    pictured: bool,
    running: bool,
    now: u64,
    log_of: &impl Fn(&Task) -> Option<String>,
) -> PipelineStationRow {
    let tasks: Vec<&Task> = seen.iter().map(|(t, _)| *t).collect();
    let state = unit_state(seen, pictured, running);
    let busy: Vec<&&Task> = tasks
        .iter()
        .filter(|t| t.state == TaskState::Running || trying_again(t, &tasks))
        .collect();
    let seconds = match state {
        Row::Waiting => None,
        Row::Running | Row::TryingAgain => busy
            .iter()
            .map(|t| t.submitted_at)
            .min()
            .map(|at| now.saturating_sub(at)),
        _ => {
            let ms: u64 = tasks.iter().filter_map(|t| t.realtime_ms).sum();
            (ms > 0).then_some(ms / 1000)
        }
    };
    // The log of the station's own step, its latest attempt; else a
    // helper's. A waiting sample has none.
    let log = seen
        .iter()
        .filter(|_| state != Row::Waiting)
        .filter(|(t, _)| t.workdir.is_some())
        .max_by_key(|(t, own)| (*own, t.attempt, t.submitted_at))
        .and_then(|(t, _)| log_of(t));
    PipelineStationRow {
        sample,
        state,
        seconds,
        log,
    }
}

/// One station's state from its tasks by sample. A sample is done here
/// once every task seen is finished and, where the station has steps of
/// its own (`pictured`), one of them is: a helper that runs before the
/// pictured step (the small sample taken to tell the strandedness) does
/// not make the station done.
fn fold(
    id: &str,
    part: Route,
    total: u32,
    units: &Units,
    running: bool,
    pictured: bool,
) -> PipelineStation {
    let mut station = PipelineStation {
        id: id.to_owned(),
        route: part,
        state: State::Waiting,
        done: 0,
        total,
        running: 0,
        reused: 0,
        failed: Vec::new(),
        retrying: false,
    };
    for (name, seen) in units {
        match unit_state(seen, pictured, running) {
            Row::Failed => station.failed.push(if name.is_empty() {
                "the study".to_owned()
            } else {
                name.clone()
            }),
            Row::Running => station.running += 1,
            Row::TryingAgain => {
                station.running += 1;
                station.retrying = true;
            }
            Row::Done => station.done += 1,
            Row::Reused => {
                station.done += 1;
                station.reused += 1;
            }
            Row::Waiting | Row::Stopped => {}
        }
    }
    station.state = if !station.failed.is_empty() {
        State::Failed
    } else if station.running > 0 {
        State::Running
    } else if station.total > 0 && station.done >= station.total {
        if station.reused >= station.done {
            State::Reused
        } else {
            State::Done
        }
    } else if station.done > 0 {
        State::PartDone
    } else if part == Route::Stop {
        State::Waiting
    } else {
        State::NotInRun
    };
    station
}

/// A step with no place: its state, as the rows say it.
fn step_state(tasks: &[&Task], running: bool) -> PipelineStepState {
    if tasks.iter().any(|t| failed_for_good(t)) {
        PipelineStepState::Failed
    } else if running && tasks.iter().any(|t| t.state == TaskState::Running) {
        PipelineStepState::Running
    } else if tasks.iter().all(|t| finished(t)) {
        PipelineStepState::Done
    } else {
        PipelineStepState::Waiting
    }
}

fn worse(a: PipelineStepState, b: PipelineStepState) -> PipelineStepState {
    let rank = |s: PipelineStepState| match s {
        PipelineStepState::Failed => 3,
        PipelineStepState::Running => 2,
        PipelineStepState::Waiting => 1,
        PipelineStepState::Done => 0,
    };
    if rank(b) > rank(a) { b } else { a }
}

#[cfg(test)]
#[path = "map_tests.rs"]
mod tests;
