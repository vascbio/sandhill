//! The worker's progress file, and reading Nextflow. Nextflow writes a trace
//! row at once when a step finishes or is reused, and nothing when one
//! starts; its plain log lines name each step as it is handed out. The
//! worker writes both as events into the progress file, so the page is
//! right after a reconnect.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use sandhill_proto::{PipelineFailure, PipelineSetupStep, PipelineStage, PipelineStepState};
use serde::{Deserialize, Serialize};

use super::PROGRESS;

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Appends one event. Fields never hold tabs or line breaks.
pub(crate) fn event(project: &Path, kind: &str, first: &str, second: &str) -> Result<()> {
    let mut file = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(project.join(PROGRESS))?;
    let clean = |text: &str| text.replace(['\n', '\r', '\t'], " ");
    let line = format!("{}\t{kind}\t{}\t{}\n", now(), clean(first), clean(second));
    file.write_all(line.as_bytes())?;
    Ok(())
}

pub(crate) fn stage(project: &Path, stage: PipelineStage, message: &str) -> Result<()> {
    event(project, "stage", stage_name(stage), message)
}

fn stage_name(stage: PipelineStage) -> &'static str {
    match stage {
        PipelineStage::NotStarted => "not_started",
        PipelineStage::InstallingNextflow => "installing_nextflow",
        PipelineStage::DownloadingGenome => "downloading_genome",
        PipelineStage::WaitingForStarIndex => "waiting_for_star_index",
        PipelineStage::WaitingForBwaIndex => "waiting_for_bwa_index",
        PipelineStage::WaitingForBowtie2Index => "waiting_for_bowtie2_index",
        PipelineStage::Starting => "starting",
        PipelineStage::Running => "running",
        PipelineStage::HandingOver => "handing_over",
        PipelineStage::Done => "done",
        PipelineStage::Stopped => "stopped",
        PipelineStage::Failed => "failed",
    }
}

fn parse_stage(name: &str) -> Option<PipelineStage> {
    Some(match name {
        "not_started" => PipelineStage::NotStarted,
        "installing_nextflow" => PipelineStage::InstallingNextflow,
        "downloading_genome" => PipelineStage::DownloadingGenome,
        "waiting_for_star_index" => PipelineStage::WaitingForStarIndex,
        "waiting_for_bwa_index" => PipelineStage::WaitingForBwaIndex,
        "waiting_for_bowtie2_index" => PipelineStage::WaitingForBowtie2Index,
        "starting" => PipelineStage::Starting,
        "running" => PipelineStage::Running,
        "handing_over" => PipelineStage::HandingOver,
        "done" => PipelineStage::Done,
        "stopped" => PipelineStage::Stopped,
        "failed" => PipelineStage::Failed,
        _ => return None,
    })
}

pub(crate) fn setup_name(step: PipelineSetupStep) -> &'static str {
    match step {
        PipelineSetupStep::InstallingNextflow => "installing_nextflow",
        PipelineSetupStep::DownloadingGenome => "downloading_genome",
        PipelineSetupStep::WaitingForStarIndex => "waiting_for_star_index",
        PipelineSetupStep::WaitingForBwaIndex => "waiting_for_bwa_index",
        PipelineSetupStep::FetchingPipeline => "fetching_pipeline",
        PipelineSetupStep::GettingImages => "getting_images",
        PipelineSetupStep::PreparingReference => "preparing_reference",
        PipelineSetupStep::BuildingStarIndex => "building_star_index",
        PipelineSetupStep::KeepingStarIndex => "keeping_star_index",
        PipelineSetupStep::BuildingBwaIndex => "building_bwa_index",
        PipelineSetupStep::KeepingBwaIndex => "keeping_bwa_index",
        PipelineSetupStep::WaitingForBowtie2Index => "waiting_for_bowtie2_index",
        PipelineSetupStep::BuildingBowtie2Index => "building_bowtie2_index",
        PipelineSetupStep::KeepingBowtie2Index => "keeping_bowtie2_index",
    }
}

fn parse_setup(name: &str) -> Option<PipelineSetupStep> {
    Some(match name {
        "installing_nextflow" => PipelineSetupStep::InstallingNextflow,
        "downloading_genome" => PipelineSetupStep::DownloadingGenome,
        "waiting_for_star_index" => PipelineSetupStep::WaitingForStarIndex,
        "waiting_for_bwa_index" => PipelineSetupStep::WaitingForBwaIndex,
        "fetching_pipeline" => PipelineSetupStep::FetchingPipeline,
        "getting_images" => PipelineSetupStep::GettingImages,
        "preparing_reference" => PipelineSetupStep::PreparingReference,
        "building_star_index" => PipelineSetupStep::BuildingStarIndex,
        "keeping_star_index" => PipelineSetupStep::KeepingStarIndex,
        "building_bwa_index" => PipelineSetupStep::BuildingBwaIndex,
        "keeping_bwa_index" => PipelineSetupStep::KeepingBwaIndex,
        "waiting_for_bowtie2_index" => PipelineSetupStep::WaitingForBowtie2Index,
        "building_bowtie2_index" => PipelineSetupStep::BuildingBowtie2Index,
        "keeping_bowtie2_index" => PipelineSetupStep::KeepingBowtie2Index,
        _ => return None,
    })
}

pub(crate) fn setup(
    project: &Path,
    step: PipelineSetupStep,
    state: PipelineStepState,
) -> Result<()> {
    let state = match state {
        PipelineStepState::Waiting => "waiting",
        PipelineStepState::Running => "running",
        PipelineStepState::Done => "done",
        PipelineStepState::Failed => "failed",
    };
    event(project, "setup", setup_name(step), state)
}

/// One row of Nextflow's trace file, with Sandhill's columns as numbers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TraceRow {
    pub hash: String,
    pub process: String,
    #[serde(default)]
    pub tag: Option<String>,
    pub status: String,
    #[serde(default)]
    pub exit: Option<i32>,
    #[serde(default)]
    pub attempt: u32,
    #[serde(default)]
    pub realtime_ms: Option<u64>,
    #[serde(default)]
    pub peak_rss: Option<u64>,
    #[serde(default)]
    pub memory: Option<u64>,
    #[serde(default)]
    pub cpus: Option<u32>,
    #[serde(default)]
    pub workdir: Option<String>,
}

impl TraceRow {
    fn from_fields(header: &[String], fields: &[&str]) -> Option<Self> {
        let get = |name: &str| {
            header
                .iter()
                .position(|column| column == name)
                .and_then(|at| fields.get(at))
                .map(|value| value.trim())
                .filter(|value| !value.is_empty() && *value != "-")
        };
        let number = |name: &str| get(name).and_then(|value| value.parse::<u64>().ok());
        Some(Self {
            hash: get("hash")?.to_owned(),
            process: get("process")
                .or_else(|| get("name").map(|name| name.split(" (").next().unwrap_or(name)))?
                .to_owned(),
            tag: get("tag").map(str::to_owned),
            status: get("status")?.to_owned(),
            exit: get("exit").and_then(|value| value.parse().ok()),
            attempt: get("attempt")
                .and_then(|value| value.parse().ok())
                .unwrap_or(1),
            realtime_ms: number("realtime"),
            peak_rss: number("peak_rss"),
            memory: number("memory"),
            cpus: get("cpus").and_then(|value| value.parse().ok()),
            workdir: get("workdir").map(str::to_owned),
        })
    }
}

/// Reads the newest trace file of this attempt as it grows. nf-core starts
/// a new one each run, with the date as its suffix.
pub(crate) struct TraceReader {
    folder: PathBuf,
    since: SystemTime,
    file: Option<PathBuf>,
    offset: u64,
    header: Vec<String>,
    partial: String,
}

impl TraceReader {
    pub(crate) fn new(folder: PathBuf, since: SystemTime) -> Self {
        Self {
            folder,
            since,
            file: None,
            offset: 0,
            header: Vec::new(),
            partial: String::new(),
        }
    }

    fn newest(&self) -> Option<PathBuf> {
        let earliest = self
            .since
            .checked_sub(std::time::Duration::from_secs(2))
            .unwrap_or(UNIX_EPOCH);
        fs::read_dir(&self.folder)
            .ok()?
            .flatten()
            .filter(|entry| {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                name.starts_with("execution_trace") && name.ends_with(".txt")
            })
            .filter_map(|entry| {
                let modified = entry.metadata().ok()?.modified().ok()?;
                (modified >= earliest).then_some((modified, entry.path()))
            })
            .max()
            .map(|(_, path)| path)
    }

    /// New complete rows since the last call.
    pub(crate) fn poll(&mut self) -> Vec<TraceRow> {
        let Some(newest) = self.newest() else {
            return Vec::new();
        };
        if self.file.as_ref() != Some(&newest) {
            self.file = Some(newest.clone());
            self.offset = 0;
            self.header.clear();
            self.partial.clear();
        }
        let Ok(mut file) = File::open(&newest) else {
            return Vec::new();
        };
        if file.seek(SeekFrom::Start(self.offset)).is_err() {
            return Vec::new();
        }
        let mut raw = Vec::new();
        if file.read_to_end(&mut raw).is_err() {
            return Vec::new();
        }
        self.offset += raw.len() as u64;
        self.partial.push_str(&String::from_utf8_lossy(&raw));
        let mut rows = Vec::new();
        while let Some(end) = self.partial.find('\n') {
            let line: String = self.partial.drain(..=end).collect();
            let line = line.trim_end_matches(['\n', '\r']);
            if line.is_empty() {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            if self.header.is_empty() {
                self.header = fields.iter().map(|f| f.trim().to_owned()).collect();
                continue;
            }
            if let Some(row) = TraceRow::from_fields(&self.header, &fields) {
                rows.push(row);
            }
        }
        rows
    }
}

/// What one of Nextflow's plain log lines says, when Sandhill reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LogLine {
    Submitted {
        hash: String,
        process: String,
        tag: Option<String>,
    },
    Cached {
        hash: String,
        process: String,
        tag: Option<String>,
    },
    Retried {
        hash: String,
        process: String,
        tag: Option<String>,
        exit: Option<i32>,
    },
    Failed {
        process: String,
        tag: Option<String>,
    },
    FetchingPipeline,
    PullingImage,
}

fn split_name(name: &str) -> (String, Option<String>) {
    let name = name.trim();
    match name.split_once(" (") {
        Some((process, tag)) if tag.ends_with(')') => (
            process.to_owned(),
            Some(tag[..tag.len() - 1].to_owned()).filter(|tag| !tag.is_empty()),
        ),
        _ => (name.to_owned(), None),
    }
}

fn hash_prefix(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix('[')?;
    let (hash, rest) = rest.split_once("] ")?;
    let (a, b) = hash.split_once('/')?;
    (a.len() == 2
        && b.len() == 6
        && a.bytes()
            .chain(b.bytes())
            .all(|byte| byte.is_ascii_hexdigit()))
    .then_some((hash, rest))
}

pub(crate) fn read_log_line(line: &str) -> Option<LogLine> {
    let line = line.trim_end_matches(['\n', '\r']).trim_start();
    if let Some((hash, rest)) = hash_prefix(line) {
        if let Some(name) = rest.strip_prefix("Submitted process > ") {
            let (process, tag) = split_name(name);
            return Some(LogLine::Submitted {
                hash: hash.into(),
                process,
                tag,
            });
        }
        if let Some(name) = rest.strip_prefix("Cached process > ") {
            let (process, tag) = split_name(name);
            return Some(LogLine::Cached {
                hash: hash.into(),
                process,
                tag,
            });
        }
        if let Some(note) = rest.strip_prefix("NOTE: Process `")
            && let Some((name, after)) = note.split_once('`')
            && after.contains("Execution is retried")
        {
            let (process, tag) = split_name(name);
            let exit = after
                .split_once("exit status (")
                .and_then(|(_, code)| code.split(')').next())
                .and_then(|code| code.parse().ok());
            return Some(LogLine::Retried {
                hash: hash.into(),
                process,
                tag,
                exit,
            });
        }
        return None;
    }
    if let Some(name) = line.strip_prefix("ERROR ~ Error executing process > '") {
        let (process, tag) = split_name(name.trim_end_matches('\''));
        return Some(LogLine::Failed { process, tag });
    }
    if line.starts_with("Pulling nf-core/") || line.starts_with("Downloading plugin ") {
        return Some(LogLine::FetchingPipeline);
    }
    if line.starts_with("Pulling Apptainer image")
        || line.starts_with("Pulling Singularity image")
        || line.starts_with("Pulling docker image")
    {
        return Some(LogLine::PullingImage);
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TaskState {
    Running,
    Completed,
    Cached,
    Failed,
    Aborted,
}

#[derive(Debug, Clone)]
pub(crate) struct Task {
    pub process: String,
    pub tag: Option<String>,
    pub state: TaskState,
    pub exit: Option<i32>,
    pub attempt: u32,
    pub workdir: Option<String>,
    pub retried: bool,
    pub submitted_at: u64,
    pub ended_at: Option<u64>,
    /// The trace's run time, in milliseconds.
    pub realtime_ms: Option<u64>,
}

/// The progress file, folded into what the page needs.
#[derive(Debug, Default)]
pub(crate) struct Progress {
    pub stage: PipelineStage,
    pub started_at: Option<u64>,
    pub ended_at: Option<u64>,
    pub terminal: Option<String>,
    pub message: String,
    pub tasks: BTreeMap<String, Task>,
    pub download: Option<(String, u64, u64)>,
    pub setup: BTreeMap<String, PipelineStepState>,
    pub images_bytes: Option<u64>,
    pub images_count: Option<usize>,
    pub failures: Vec<PipelineFailure>,
    pub star_kept: Option<String>,
    /// The analysis whose run builds the STAR index this run waits for.
    pub star_builder: Option<String>,
    pub handed_over: Option<String>,
    pub exit: Option<i32>,
    /// The work folder's size, measured when Nextflow ended.
    pub work_bytes: Option<u64>,
    pub work_deleted: bool,
    /// The first time a sample's step was handed out in this attempt.
    pub samples_started_at: Option<u64>,
    /// The earlier attempts' finished steps, by hash, kept when Continue
    /// (or Try Again) begins another: the map reads them for a unit until
    /// Nextflow reports anything for it in this attempt, so it keeps its
    /// last known states instead of turning all grey for half a minute.
    pub before: BTreeMap<String, Task>,
    /// Sandhill's count of the fragments in the peaks (CUT&RUN, CUT&Tag).
    pub counting: Option<PipelineStepState>,
}

impl Progress {
    pub(crate) fn setup_state(&self, step: PipelineSetupStep) -> Option<PipelineStepState> {
        self.setup.get(setup_name(step)).copied()
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Named {
    pub process: String,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub exit: Option<i32>,
}

/// A stopped run's steps that Nextflow killed on the way out (ended by a
/// signal: exit above 128, or none) were stopped, not failed: the rows and
/// the map say so. Found on the real run of `docs/design/metro-map-plan.md`,
/// phase 1: Stop left STAR's running task FAILED with exit 129.
pub(crate) fn stop_kills_are_not_failures(progress: &mut Progress) {
    if progress.stage != PipelineStage::Stopped {
        return;
    }
    for task in progress.tasks.values_mut() {
        if task.state == TaskState::Failed
            && !task.retried
            && task.exit.is_none_or(|e| !(1..=128).contains(&e))
        {
            task.state = TaskState::Aborted;
        }
    }
}

pub(crate) fn read_progress(project: &Path) -> Result<Progress> {
    let mut state = Progress::default();
    let text = match fs::read_to_string(project.join(PROGRESS)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(state),
        Err(error) => return Err(error.into()),
    };
    for line in text
        .split_inclusive('\n')
        .filter(|line| line.ends_with('\n'))
    {
        let mut fields = line.trim_end_matches('\n').splitn(4, '\t');
        let (Some(Ok(at)), Some(kind), Some(first), Some(second)) = (
            fields.next().map(str::parse::<u64>),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            continue;
        };
        match kind {
            "reset" => state = Progress::default(),
            "begin" => {
                // The finished steps so far, the latest attempt's last.
                let mut before = std::mem::take(&mut state.before);
                before.extend(
                    std::mem::take(&mut state.tasks)
                        .into_iter()
                        .filter(|(_, task)| {
                            matches!(task.state, TaskState::Completed | TaskState::Cached)
                        }),
                );
                state = Progress {
                    started_at: Some(at),
                    stage: PipelineStage::Starting,
                    terminal: (!second.is_empty()).then(|| second.to_owned()),
                    before,
                    ..Progress::default()
                };
            }
            "stage" => {
                if let Some(stage) = parse_stage(first) {
                    state.stage = stage;
                    state.message = second.to_owned();
                    if matches!(
                        stage,
                        PipelineStage::Done | PipelineStage::Stopped | PipelineStage::Failed
                    ) {
                        state.ended_at = Some(at);
                    }
                }
            }
            "download" => {
                if let Some((bytes, total)) = second.split_once(' ')
                    && let (Ok(bytes), Ok(total)) = (bytes.parse(), total.parse())
                {
                    state.download = Some((first.to_owned(), bytes, total));
                }
            }
            "setup" => {
                let value = match second {
                    "waiting" => PipelineStepState::Waiting,
                    "running" => PipelineStepState::Running,
                    "done" => PipelineStepState::Done,
                    "failed" => PipelineStepState::Failed,
                    _ => continue,
                };
                if parse_setup(first).is_some() {
                    state.setup.insert(first.to_owned(), value);
                }
            }
            "submitted" | "cached" => {
                if let Ok(named) = serde_json::from_str::<Named>(second) {
                    let task = state.tasks.entry(first.to_owned()).or_insert(Task {
                        process: named.process.clone(),
                        tag: named.tag.clone(),
                        state: TaskState::Running,
                        exit: None,
                        attempt: 1,
                        workdir: None,
                        retried: false,
                        submitted_at: at,
                        ended_at: None,
                        realtime_ms: None,
                    });
                    if kind == "cached" {
                        task.state = TaskState::Cached;
                        task.ended_at = Some(at);
                    }
                    if state.samples_started_at.is_none()
                        && super::state::is_sample_step(&named.process)
                    {
                        state.samples_started_at = Some(at);
                    }
                }
            }
            "retry" => {
                if let Ok(named) = serde_json::from_str::<Named>(second) {
                    for task in state
                        .tasks
                        .values_mut()
                        .filter(|task| task.process == named.process && task.tag == named.tag)
                    {
                        task.retried = true;
                    }
                    state.tasks.insert(
                        first.to_owned(),
                        Task {
                            process: named.process,
                            tag: named.tag,
                            state: TaskState::Failed,
                            exit: named.exit,
                            attempt: 1,
                            workdir: None,
                            retried: true,
                            submitted_at: at,
                            ended_at: Some(at),
                            realtime_ms: None,
                        },
                    );
                }
            }
            "task" => {
                if let Ok(row) = serde_json::from_str::<TraceRow>(second) {
                    let task_state = match row.status.as_str() {
                        "COMPLETED" => TaskState::Completed,
                        "CACHED" => TaskState::Cached,
                        "FAILED" => TaskState::Failed,
                        "ABORTED" => TaskState::Aborted,
                        _ => continue,
                    };
                    let retried = state.tasks.get(&row.hash).is_some_and(|task| task.retried)
                        && task_state == TaskState::Failed;
                    let submitted_at = state
                        .tasks
                        .get(&row.hash)
                        .map_or(at, |task| task.submitted_at);
                    if task_state != TaskState::Failed {
                        // A later attempt worked: the earlier failures were retried.
                        for task in state.tasks.values_mut().filter(|task| {
                            task.process == row.process
                                && task.tag == row.tag
                                && task.state == TaskState::Failed
                        }) {
                            task.retried = true;
                        }
                    }
                    if state.samples_started_at.is_none()
                        && super::state::is_sample_step(&row.process)
                    {
                        state.samples_started_at = Some(submitted_at);
                    }
                    state.tasks.insert(
                        row.hash.clone(),
                        Task {
                            process: row.process,
                            tag: row.tag,
                            state: task_state,
                            exit: row.exit,
                            attempt: row.attempt,
                            workdir: row.workdir,
                            retried,
                            submitted_at,
                            ended_at: Some(at),
                            realtime_ms: row.realtime_ms,
                        },
                    );
                }
            }
            "images" => {
                state.images_count = first.parse().ok();
                state.images_bytes = second.parse().ok();
            }
            "failure" => {
                if let Ok(issue) = serde_json::from_str(second)
                    && !state.failures.contains(&issue)
                {
                    state.failures.push(issue);
                }
            }
            "star_kept" => state.star_kept = Some(first.to_owned()),
            "star_builder" => state.star_builder = Some(first.to_owned()),
            "handed_over" => state.handed_over = Some(first.to_owned()),
            "counting" => {
                state.counting = match first {
                    "running" => Some(PipelineStepState::Running),
                    "done" => Some(PipelineStepState::Done),
                    "failed" => Some(PipelineStepState::Failed),
                    _ => None,
                };
            }
            "nextflow_exit" => state.exit = second.parse().ok(),
            "work_bytes" => state.work_bytes = second.parse().ok(),
            "work_deleted" => {
                state.work_bytes = None;
                state.work_deleted = true;
            }
            _ => {}
        }
    }
    Ok(state)
}

/// Writes a task event for each trace row.
pub(crate) fn record_rows(project: &Path, rows: &[TraceRow]) -> Result<()> {
    for row in rows {
        event(project, "task", &row.hash, &serde_json::to_string(row)?)?;
    }
    Ok(())
}

/// Writes the event a log line stands for, if any.
pub(crate) fn record_line(project: &Path, line: &LogLine) -> Result<()> {
    let named = |process: &str, tag: &Option<String>, exit: Option<i32>| {
        serde_json::to_string(&Named {
            process: process.to_owned(),
            tag: tag.clone(),
            exit,
        })
    };
    match line {
        LogLine::Submitted { hash, process, tag } => {
            event(project, "submitted", hash, &named(process, tag, None)?)
        }
        LogLine::Cached { hash, process, tag } => {
            event(project, "cached", hash, &named(process, tag, None)?)
        }
        LogLine::Retried {
            hash,
            process,
            tag,
            exit,
        } => event(project, "retry", hash, &named(process, tag, *exit)?),
        LogLine::Failed { .. } => Ok(()),
        LogLine::FetchingPipeline => setup(
            project,
            PipelineSetupStep::FetchingPipeline,
            PipelineStepState::Running,
        ),
        LogLine::PullingImage => setup(
            project,
            PipelineSetupStep::GettingImages,
            PipelineStepState::Running,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nextflow_plain_lines_name_the_steps() {
        assert_eq!(
            read_log_line(
                "[2b/9e8a1f] Submitted process > NFCORE_RNASEQ:RNASEQ:ALIGN_STAR:STAR_ALIGN (KO_2)"
            ),
            Some(LogLine::Submitted {
                hash: "2b/9e8a1f".into(),
                process: "NFCORE_RNASEQ:RNASEQ:ALIGN_STAR:STAR_ALIGN".into(),
                tag: Some("KO_2".into()),
            })
        );
        assert_eq!(
            read_log_line("[d1/7c3a2b] Cached process > NFCORE_RNASEQ:RNASEQ:MULTIQC"),
            Some(LogLine::Cached {
                hash: "d1/7c3a2b".into(),
                process: "NFCORE_RNASEQ:RNASEQ:MULTIQC".into(),
                tag: None,
            })
        );
        assert_eq!(
            read_log_line(
                "[ab/123456] NOTE: Process `NFCORE_RNASEQ:RNASEQ:ALIGN_STAR:STAR_ALIGN (KO_2)` terminated with an error exit status (137) -- Execution is retried (1)"
            ),
            Some(LogLine::Retried {
                hash: "ab/123456".into(),
                process: "NFCORE_RNASEQ:RNASEQ:ALIGN_STAR:STAR_ALIGN".into(),
                tag: Some("KO_2".into()),
                exit: Some(137),
            })
        );
        assert_eq!(
            read_log_line(
                "ERROR ~ Error executing process > 'NFCORE_RNASEQ:RNASEQ:TRIMGALORE (WT_1)'"
            ),
            Some(LogLine::Failed {
                process: "NFCORE_RNASEQ:RNASEQ:TRIMGALORE".into(),
                tag: Some("WT_1".into()),
            })
        );
        assert_eq!(
            read_log_line("Pulling nf-core/rnaseq ..."),
            Some(LogLine::FetchingPipeline)
        );
        assert_eq!(read_log_line("[xyz] Submitted process > A"), None);
        assert_eq!(read_log_line("executor >  local (3)"), None);
    }

    #[test]
    fn the_trace_is_read_as_it_grows_from_the_newest_file() {
        let dir = crate::quick::test_common::tempdir().unwrap();
        let folder = dir.path().join("pipeline_info");
        fs::create_dir(&folder).unwrap();
        let old = folder.join("execution_trace_2026-01-01_00-00-00.txt");
        fs::write(&old, "hash\tprocess\tstatus\nzz/000000\tOLD\tCOMPLETED\n").unwrap();
        let since = SystemTime::now() + std::time::Duration::from_secs(5);
        let mut reader = TraceReader::new(folder.clone(), since);
        assert!(reader.poll().is_empty());
        let mut reader = TraceReader::new(folder.clone(), SystemTime::now());
        let new = folder.join("execution_trace_2026-11-28_10-00-00.txt");
        let header = format!("{}\n", super::super::files::TRACE_FIELDS.replace(',', "\t"));
        fs::write(&new, &header).unwrap();
        // Make sure the new file is the newest even on coarse clocks.
        let later = SystemTime::now() + std::time::Duration::from_secs(1);
        File::options()
            .write(true)
            .open(&new)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert!(reader.poll().is_empty());
        let mut file = fs::OpenOptions::new().append(true).open(&new).unwrap();
        write!(file, "1\tab/123456\t42\tNFCORE_RNASEQ:RNASEQ:ALIGN_STAR:STAR_ALIGN\tKO_2\tNFCORE_RNASEQ:RNASEQ:ALIGN_STAR:STAR_ALIGN (KO_2)\tCOMPLETED\t0\t1\t1\t2\t3\t2\t1500\t12\t56000000000\t40000000000\t/work/ab/123456abc\n2\tcd/").unwrap();
        file.set_modified(later).unwrap();
        let rows = reader.poll();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].process,
            "NFCORE_RNASEQ:RNASEQ:ALIGN_STAR:STAR_ALIGN"
        );
        assert_eq!(rows[0].tag.as_deref(), Some("KO_2"));
        assert_eq!(rows[0].exit, Some(0));
        assert_eq!(rows[0].peak_rss, Some(40_000_000_000));
        assert_eq!(rows[0].workdir.as_deref(), Some("/work/ab/123456abc"));
        writeln!(file, "654321\t43\tNFCORE_RNASEQ:RNASEQ:MULTIQC\t-\tNFCORE_RNASEQ:RNASEQ:MULTIQC\tCACHED\t0\t1\t-\t-\t-\t-\t-\t1\t-\t-\t-").unwrap();
        file.set_modified(later).unwrap();
        let rows = reader.poll();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].hash, "cd/654321");
        assert_eq!(rows[0].status, "CACHED");
        assert_eq!(rows[0].tag, None);
    }
}
