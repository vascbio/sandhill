//! The page's state, rebuilt from the progress file and the folders, so it
//! is right after a reconnect or a restart of the background program.

use std::path::Path;

use anyhow::Result;
use sandhill_proto::{
    GuidedLeftOut, PIPELINE_COUNTS, PIPELINE_MULTIQC, PipelineRunState, PipelineSampleProgress,
    PipelineSampleStage as Stage, PipelineSetupLine, PipelineSetupStep as Setup, PipelineStage,
    PipelineStepState, PipelineStudyRow, PipelineStudyStep as Study, TerminalInfo,
};

use super::events::{Progress, Task, TaskState, now, read_progress};
use super::{PIN, StarUse, Work, failure, has_work, names, outputs, quality, sample_of, work};
use crate::quick::guided;

/// What a step of nf-core's default route does, for the rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Sample(Stage),
    Study(Study),
    Setup(Setup),
}

fn last(process: &str) -> &str {
    process.rsplit(':').next().unwrap_or(process)
}

/// Which row a step of nf-core's default route belongs to.
pub(crate) fn classify(process: &str) -> Option<Step> {
    let name = last(process);
    let under = |part: &str| process.split(':').any(|segment| segment == part);
    Some(match name {
        "FQ_LINT" | "CAT_FASTQ" | "FQ_SUBSAMPLE" => Step::Sample(Stage::Checking),
        "SALMON_QUANT" if under("FASTQ_SUBSAMPLE_FQ_SALMON") => Step::Sample(Stage::Checking),
        "FASTQC" if under("FASTQ_FASTQC_UMITOOLS_TRIMGALORE") => Step::Sample(Stage::Checking),
        "TRIMGALORE" => Step::Sample(Stage::Trimming),
        "STAR_ALIGN" => Step::Sample(Stage::Aligning),
        "SAMTOOLS_SORT" | "SAMTOOLS_INDEX" | "SAMTOOLS_STATS" | "SAMTOOLS_FLAGSTAT"
        | "SAMTOOLS_IDXSTATS"
            if under("ALIGN_STAR") =>
        {
            Step::Sample(Stage::Aligning)
        }
        "SALMON_QUANT" => Step::Sample(Stage::Counting),
        "PICARD_MARKDUPLICATES"
        | "SAMTOOLS_SORT"
        | "SAMTOOLS_INDEX"
        | "SAMTOOLS_STATS"
        | "SAMTOOLS_FLAGSTAT"
        | "SAMTOOLS_IDXSTATS"
        | "STRINGTIE_STRINGTIE"
        | "QUALIMAP_RNASEQ"
        | "DUPRADAR"
        | "SUBREAD_FEATURECOUNTS"
        | "CUSTOM_MULTIQCCUSTOMBIOTYPE"
        | "FASTQC"
        | "UCSC_BEDCLIP"
        | "UCSC_BEDGRAPHTOBIGWIG" => Step::Sample(Stage::MeasuringQuality),
        _ if name.starts_with("BEDTOOLS_GENOMECOV") || name.starts_with("RSEQC_") => {
            Step::Sample(Stage::MeasuringQuality)
        }
        "TXIMETA_TXIMPORT"
        | "SUMMARIZEDEXPERIMENT_SUMMARIZEDEXPERIMENT"
        | "SUMMARIZEDEXPERIMENT" => Step::Study(Study::AddingUpCounts),
        _ if name.starts_with("DESEQ2_QC") => Step::Study(Study::ComparingSamples),
        "MULTIQC" => Step::Study(Study::MakingReport),
        "STAR_GENOMEGENERATE" => Step::Setup(Setup::BuildingStarIndex),
        "CUSTOM_GTFFILTER"
        | "RSEM_PREPAREREFERENCE"
        | "MAKE_TRANSCRIPTS_FASTA"
        | "PREPROCESS_TRANSCRIPTS_FASTA_GENCODE"
        | "EAUTILS_GTF2BED"
        | "GFFREAD"
        | "SAMTOOLS_FAIDX"
        | "SALMON_INDEX"
        | "CUSTOM_TX2GENE"
        | "CUSTOM_CATADDITIONALFASTA" => Step::Setup(Setup::PreparingReference),
        _ if name.starts_with("GUNZIP") || name.starts_with("UNTAR") => {
            Step::Setup(Setup::PreparingReference)
        }
        _ => return None,
    })
}

pub(crate) fn sample_step(process: &str) -> Option<Stage> {
    match classify(process)? {
        Step::Sample(stage) => Some(stage),
        _ => None,
    }
}

fn rank(stage: Stage) -> u8 {
    match stage {
        Stage::Waiting => 0,
        Stage::Checking => 1,
        Stage::Trimming => 2,
        Stage::Aligning => 3,
        Stage::Counting => 4,
        Stage::MeasuringQuality => 5,
        Stage::Done => 6,
        Stage::Failed => 7,
    }
}

/// Finished for good: completed, reused, or failed without a retry.
fn finished(task: &Task) -> bool {
    matches!(task.state, TaskState::Completed | TaskState::Cached)
}

fn failed_for_good(task: &Task) -> bool {
    task.state == TaskState::Failed && !task.retried
}

/// The steps every sample finishes in the default route; once all are
/// done (or reused), the sample is Done.
const SAMPLE_ENDS: &[&str] = &[
    "SALMON_QUANT",
    "PICARD_MARKDUPLICATES",
    "QUALIMAP_RNASEQ",
    "RSEQC_READDISTRIBUTION",
];

pub(crate) struct SampleView {
    pub stage: Stage,
    pub retrying: bool,
    pub reused: usize,
    pub failed: Option<String>,
}

pub(crate) fn sample_view(
    progress: &Progress,
    sample: &str,
    all: &[String],
    running: bool,
) -> SampleView {
    let tasks: Vec<&Task> = progress
        .tasks
        .values()
        .filter(|task| {
            task.tag
                .as_deref()
                .and_then(|tag| sample_of(tag, all))
                .is_some_and(|name| name == sample)
        })
        .collect();
    let mut view = SampleView {
        stage: Stage::Waiting,
        retrying: false,
        reused: tasks
            .iter()
            .filter(|t| t.state == TaskState::Cached)
            .count(),
        failed: None,
    };
    if let Some(task) = tasks.iter().find(|task| failed_for_good(task)) {
        view.stage = Stage::Failed;
        view.failed = Some(last(&task.process).to_owned());
        return view;
    }
    let ended = |name: &str| {
        tasks.iter().any(|task| {
            finished(task) && sample_step(&task.process).is_some() && {
                let step = last(&task.process);
                step == name
                    && (name != "SALMON_QUANT"
                        || sample_step(&task.process) == Some(Stage::Counting))
            }
        })
    };
    let busy = tasks
        .iter()
        .filter(|task| task.state == TaskState::Running && running);
    view.retrying = running
        && tasks
            .iter()
            .any(|task| task.retried && task.state == TaskState::Failed)
        && !tasks
            .iter()
            .any(|task| task.state == TaskState::Completed && task.attempt > 1);
    let any_busy = busy.clone().next().is_some();
    if SAMPLE_ENDS.iter().all(|name| ended(name)) && !any_busy {
        view.stage = Stage::Done;
        return view;
    }
    view.stage = busy
        .filter_map(|task| sample_step(&task.process))
        .max_by_key(|stage| rank(*stage))
        .or_else(|| {
            tasks
                .iter()
                .filter(|task| finished(task))
                .filter_map(|task| sample_step(&task.process))
                .max_by_key(|stage| rank(*stage))
        })
        .unwrap_or(Stage::Waiting);
    view
}

fn study_state(progress: &Progress, step: Study, running: bool) -> PipelineStepState {
    let tasks: Vec<&Task> = progress
        .tasks
        .values()
        .filter(|task| classify(&task.process) == Some(super::state::Step::Study(step)))
        .collect();
    if tasks.iter().any(|task| failed_for_good(task)) {
        PipelineStepState::Failed
    } else if running && tasks.iter().any(|task| task.state == TaskState::Running) {
        PipelineStepState::Running
    } else if !tasks.is_empty() && tasks.iter().all(|task| finished(task) || task.retried) {
        PipelineStepState::Done
    } else {
        PipelineStepState::Waiting
    }
}

fn setup_task_state(progress: &Progress, step: Setup, running: bool) -> Option<PipelineStepState> {
    let tasks: Vec<&Task> = progress
        .tasks
        .values()
        .filter(|task| classify(&task.process) == Some(Step::Setup(step)))
        .collect();
    if tasks.is_empty() {
        return None;
    }
    Some(if tasks.iter().any(|task| failed_for_good(task)) {
        PipelineStepState::Failed
    } else if running && tasks.iter().any(|task| task.state == TaskState::Running) {
        PipelineStepState::Running
    } else if tasks.iter().all(|task| finished(task) || task.retried) {
        PipelineStepState::Done
    } else {
        PipelineStepState::Waiting
    })
}

fn setup_lines(progress: &Progress, work: &Work, running: bool) -> Vec<PipelineSetupLine> {
    let mut lines = Vec::new();
    let mut push = |step, state: Option<PipelineStepState>, bytes, total| {
        if let Some(mut state) = state {
            if !running && state == PipelineStepState::Running {
                state = PipelineStepState::Waiting;
            }
            lines.push(PipelineSetupLine {
                step,
                state,
                bytes,
                total_bytes: total,
            });
        }
    };
    push(
        Setup::InstallingNextflow,
        progress.setup_state(Setup::InstallingNextflow),
        None,
        None,
    );
    let download = progress.download.as_ref();
    push(
        Setup::DownloadingGenome,
        progress.setup_state(Setup::DownloadingGenome),
        download.map(|(_, bytes, _)| *bytes),
        download.map(|(_, _, total)| *total),
    );
    push(
        Setup::WaitingForStarIndex,
        progress.setup_state(Setup::WaitingForStarIndex),
        None,
        None,
    );
    let any_step = !progress.tasks.is_empty();
    let fetching = progress.setup_state(Setup::FetchingPipeline).map(|state| {
        if any_step && state == PipelineStepState::Running {
            PipelineStepState::Done
        } else {
            state
        }
    });
    push(Setup::FetchingPipeline, fetching, None, None);
    if work.images.is_some() && work.plan.pipeline.image_download_bytes > 0 {
        let total = work.plan.pipeline.image_bytes;
        let bytes = progress.images_bytes.unwrap_or(0).min(total);
        let state = if bytes >= total {
            Some(PipelineStepState::Done)
        } else if progress.images_bytes.is_some() {
            Some(PipelineStepState::Running)
        } else {
            progress.setup_state(Setup::GettingImages)
        };
        push(Setup::GettingImages, state, Some(bytes), Some(total));
    }
    push(
        Setup::PreparingReference,
        setup_task_state(progress, Setup::PreparingReference, running),
        None,
        None,
    );
    if work.star == StarUse::Build {
        let building = setup_task_state(progress, Setup::BuildingStarIndex, running)
            .or_else(|| progress.started_at.map(|_| PipelineStepState::Waiting));
        push(Setup::BuildingStarIndex, building, None, None);
    }
    push(
        Setup::KeepingStarIndex,
        progress.setup_state(Setup::KeepingStarIndex),
        None,
        None,
    );
    lines
}

pub(crate) fn state(
    project: &Path,
    terminal: Option<&TerminalInfo>,
    deleting: bool,
) -> Result<PipelineRunState> {
    if !has_work(project) {
        return Ok(PipelineRunState::default());
    }
    let work = work(project)?;
    let mut progress = read_progress(project)?;
    let running = terminal.is_some_and(|job| job.running);
    if let Some(job) = terminal.filter(|job| job.running)
        && progress.terminal.as_ref().map_or_else(
            || {
                progress
                    .started_at
                    .is_none_or(|at| job.started_ms / 1000 > at as i64)
            },
            |id| *id != job.id,
        )
    {
        // A new job that hasn't written its first line yet.
        progress = Progress {
            started_at: u64::try_from(job.started_ms / 1000).ok(),
            stage: PipelineStage::Starting,
            ..Progress::default()
        };
    } else if progress.started_at.is_some()
        && !running
        && !matches!(
            progress.stage,
            PipelineStage::Done | PipelineStage::Stopped | PipelineStage::Failed
        )
    {
        progress.stage = PipelineStage::Stopped;
    }
    let all = names(&work);
    let mut rows = Vec::new();
    let mut completed = 0;
    let measured = quality::sample_numbers(project, &work);
    for sample in work
        .samples
        .iter()
        .filter(|s| !work.leave_out.contains_key(&s.name))
    {
        let view = sample_view(&progress, &sample.name, &all, running);
        let numbers = measured.get(&sample.name);
        let mut stage = view.stage;
        if progress.stage == PipelineStage::Done && progress.handed_over.is_some() {
            // Handed over: a sample is done when nf-core's counts hold it.
            stage = if numbers.is_some_and(|n| n.counted) {
                Stage::Done
            } else {
                Stage::Failed
            };
        }
        if stage == Stage::Done {
            completed += 1;
        }
        let message = progress
            .failures
            .iter()
            .find(|issue| issue.sample.as_deref() == Some(sample.name.as_str()))
            .map(|issue| issue.message.clone());
        rows.push(PipelineSampleProgress {
            name: sample.name.clone(),
            stage,
            retrying: view.retrying,
            paired: sample.paired,
            reads: numbers.and_then(|n| n.reads),
            percent_aligned: numbers.and_then(|n| n.percent_aligned),
            reused_steps: view.reused,
            message,
        });
    }
    let study = [
        Study::AddingUpCounts,
        Study::ComparingSamples,
        Study::MakingReport,
    ]
    .into_iter()
    .map(|step| PipelineStudyRow {
        step,
        state: study_state(&progress, step, running),
    })
    .collect();
    if progress.stage == PipelineStage::Stopped && progress.message.is_empty() {
        let restarted = progress
            .started_at
            .zip(crate::system::boot_time())
            .is_some_and(|(start, boot)| boot > start);
        let issue = failure::restarted(completed, rows.len(), restarted);
        progress.message = issue.message.clone();
        progress.failures.push(issue);
    }
    let elapsed_seconds = progress.started_at.map_or(0, |at| {
        let end = progress
            .ended_at
            .or_else(|| {
                terminal.and_then(|job| {
                    job.exit
                        .as_ref()
                        .and_then(|exit| u64::try_from(exit.ended_ms / 1000).ok())
                })
            })
            .unwrap_or_else(now);
        end.saturating_sub(at)
    });
    let remaining = rows.len().saturating_sub(completed);
    let estimated_remaining_seconds = (running && completed > 0 && remaining > 0)
        .then(|| {
            let since = progress.samples_started_at?;
            let spent = now().saturating_sub(since);
            Some(spent.saturating_mul(remaining as u64) / completed as u64)
        })
        .flatten();
    let analysis = guided::read(project)?;
    let counts = project.join(PIPELINE_COUNTS).is_file()
        && analysis
            .reads
            .as_ref()
            .and_then(|reads| reads.pipeline.as_ref())
            .is_some_and(|record| record.counts.is_some());
    let counts_in_use = counts && analysis.reads_counts() == Some(PIPELINE_COUNTS);
    let missing_samples = if counts {
        let present = handover_samples(project);
        work.samples
            .iter()
            .filter(|s| !work.leave_out.contains_key(&s.name))
            .map(|s| s.name.clone())
            .filter(|name| !present.contains(name))
            .collect()
    } else {
        Vec::new()
    };
    let setup = setup_lines(&progress, &work, running);
    // The index this run built and kept, with its receipt's date and time.
    let built = progress
        .star_kept
        .as_deref()
        .filter(|_| work.star == StarUse::Build)
        .and_then(|folder| super::index::receipt(Path::new(folder)));
    let deleting = deleting || outputs::deleting(project);
    // After a stop or failure; without the work folder (deleted, or never
    // made) the next start begins from the start.
    let can_continue = !running
        && !deleting
        && matches!(
            progress.stage,
            PipelineStage::Stopped | PipelineStage::Failed
        );
    let left_out = work
        .leave_out
        .iter()
        .map(|(sample, reason)| GuidedLeftOut {
            sample: sample.clone(),
            reason: reason.clone(),
        })
        .collect();
    Ok(PipelineRunState {
        stage: progress.stage,
        terminal: terminal.map(|job| job.id.clone()),
        started_at: progress.started_at,
        elapsed_seconds,
        estimated_remaining_seconds,
        completed_samples: completed,
        samples: rows,
        study,
        setup,
        message: (!progress.message.is_empty()).then(|| progress.message.clone()),
        failures: progress.failures.clone(),
        can_continue,
        reused_steps: progress
            .tasks
            .values()
            .filter(|task| task.state == TaskState::Cached)
            .count(),
        counts: counts.then(|| PIPELINE_COUNTS.into()),
        counts_in_use,
        missing_samples,
        multiqc_report: project
            .join(PIPELINE_MULTIQC)
            .is_file()
            .then(|| PIPELINE_MULTIQC.into()),
        alignments: (!running)
            .then(|| outputs::alignments(project, &work))
            .flatten(),
        work_folder: Some(outputs::work_folder_view(
            project,
            &work,
            running || deleting,
            progress.work_bytes,
        )),
        left_out,
        star_index: progress.star_kept.clone().or_else(|| match &work.star {
            StarUse::Use { folder } => Some(folder.clone()),
            StarUse::Build => None,
        }),
        star_builder: (progress.stage == PipelineStage::WaitingForStarIndex)
            .then(|| {
                super::index::builder(Path::new(&work.plan.reference.folder))
                    .map(|builder| builder.name)
                    .or_else(|| progress.star_builder.clone())
            })
            .flatten(),
        star_built_on: built.as_ref().map(|receipt| receipt.built_on.clone()),
        star_build_seconds: built.and_then(|receipt| receipt.build_seconds),
        assignment_samples: if counts {
            handover_samples(project)
        } else {
            work.samples
                .iter()
                .filter(|s| !work.leave_out.contains_key(&s.name))
                .map(|s| s.name.clone())
                .collect()
        },
        assignments_wait_for_counts: !counts,
    })
}

/// Samples in the handed-over table, from its header.
pub(crate) fn handover_samples(project: &Path) -> Vec<String> {
    std::fs::read_to_string(project.join(PIPELINE_COUNTS))
        .ok()
        .and_then(|text| {
            text.lines().next().map(|header| {
                header
                    .split('\t')
                    .skip(2)
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
        })
        .unwrap_or_default()
}

/// The notice for Recent and the macOS notification, from the ended run.
pub(crate) fn notice(
    project: &Path,
    terminal: &str,
    project_name: &str,
    state: &PipelineRunState,
) -> Option<sandhill_proto::ReadsNotice> {
    use sandhill_proto::ReadsNoticeKind as Kind;
    let done = state.completed_samples;
    let total = state.samples.len();
    let reason = state
        .failures
        .first()
        .map(|f| f.message.clone())
        .unwrap_or_else(|| "Finished steps are kept.".into());
    let label = if done == 1 { "sample" } else { "samples" };
    let (kind, title, body) = match state.stage {
        PipelineStage::Done if state.missing_samples.is_empty() => (
            Kind::Ready,
            format!("counts ready, {done} {label}"),
            format!(
                "The full pipeline ({}) finished in {}.",
                PIN.label(),
                duration(state.elapsed_seconds)
            ),
        ),
        PipelineStage::Done => (
            Kind::Partial,
            format!("{done} of {total} samples counted"),
            format!(
                "Missing from nf-core's counts: {}.",
                state.missing_samples.join(", ")
            ),
        ),
        PipelineStage::Stopped => (
            Kind::Stopped,
            "full pipeline stopped".into(),
            format!("{reason} {done} of {total} samples are done."),
        ),
        PipelineStage::Failed => (
            Kind::Failed,
            "full pipeline stopped".into(),
            format!("{reason} {done} of {total} samples are done."),
        ),
        _ => return None,
    };
    Some(sandhill_proto::ReadsNotice {
        terminal: terminal.to_owned(),
        project: project.to_string_lossy().into_owned(),
        ended_ms: 0,
        kind,
        title: format!("{project_name}: {title}"),
        body,
        completed_samples: done,
        total_samples: total,
        elapsed_seconds: state.elapsed_seconds,
    })
}

fn duration(seconds: u64) -> String {
    match (seconds / 3600, seconds % 3600 / 60, seconds % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, s) => format!("{m}m {s:02}s"),
        (h, m, _) => format!("{h}h {m:02}m"),
    }
}
