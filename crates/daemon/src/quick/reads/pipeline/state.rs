//! The page's state, rebuilt from the progress file and the folders, so it
//! is right after a reconnect or a restart of the background program.

use std::path::Path;

use anyhow::Result;
use sandhill_proto::{
    AtacGroupProgress, AtacProgress, AtacSampleProgress, GuidedLeftOut, PIPELINE_COUNTS,
    PipelineRunState, PipelineSampleProgress, PipelineSampleStage as Stage, PipelineSetupLine,
    PipelineSetupStep as Setup, PipelineStage, PipelineStepState, PipelineStudyRow,
    PipelineStudyStep as Study, TerminalInfo,
};

use super::events::{Progress, Task, TaskState, now, read_progress};
use super::nf_core::{self, HandOver, Pipeline};
use super::{StarUse, Work, atac, atac_quality, failure, has_work, names, outputs, quality, work};
use crate::quick::guided;
use crate::quick::reads::run::duration;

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
        // The reads checked again after trimming or filtering.
        "FQ_LINT_AFTER_TRIMMING" | "FQ_LINT_AFTER_BBSPLIT" | "FQ_LINT_AFTER_RIBO_REMOVAL" => {
            Step::Sample(Stage::Trimming)
        }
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
        | "SAMTOOLS_SORT_QUALIMAP"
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
        // nf-core/rnaseq 3.28.0 names the SummarizedExperiment step
        // `SE_GENE_UNIFIED` and `SE_TRANSCRIPT_UNIFIED`, and makes the
        // transcript-to-gene table after Salmon, with tximport.
        "TXIMETA_TXIMPORT"
        | "SUMMARIZEDEXPERIMENT_SUMMARIZEDEXPERIMENT"
        | "SUMMARIZEDEXPERIMENT"
        | "SE_GENE_UNIFIED"
        | "SE_TRANSCRIPT_UNIFIED" => Step::Study(Study::AddingUpCounts),
        "CUSTOM_TX2GENE" if under("QUANT_TXIMPORT_SUMMARIZEDEXPERIMENT") => {
            Step::Study(Study::AddingUpCounts)
        }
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
        // nf-core/rnaseq 3.28.0 prepares the reference in two workflows
        // of its own: whatever else they run is the reference's too.
        _ if under("PREPARE_GENOME_REFERENCES") || under("PREPARE_GENOME_INDICES") => {
            Step::Setup(Setup::PreparingReference)
        }
        _ => return None,
    })
}

fn classify_for(pipeline: &Pipeline, process: &str) -> Option<Step> {
    (pipeline.classify)(process)
}

pub(crate) fn is_sample_step(process: &str) -> bool {
    stage_for_process(process).is_some()
}

pub(super) fn stage_for_process(process: &str) -> Option<Stage> {
    sample_step(nf_core::for_process(process), process)
}

fn sample_step(pipeline: &Pipeline, process: &str) -> Option<Stage> {
    match classify_for(pipeline, process)? {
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
        Stage::Counting | Stage::Filtering => 4,
        Stage::FindingPeaks => 5,
        Stage::MeasuringQuality => 6,
        Stage::Done => 7,
        Stage::Failed => 8,
    }
}

/// Finished for good: completed, reused, or failed without a retry.
fn finished(task: &Task) -> bool {
    matches!(task.state, TaskState::Completed | TaskState::Cached)
}

fn failed_for_good(task: &Task) -> bool {
    task.state == TaskState::Failed && !task.retried
}

pub(crate) struct SampleView {
    pub stage: Stage,
    pub retrying: bool,
    pub reused: usize,
    pub failed: Option<String>,
}

#[cfg_attr(not(test), allow(dead_code))]
fn sample_view_for(
    pipeline: &Pipeline,
    progress: &Progress,
    running: bool,
    matches: impl Fn(&str) -> bool,
) -> SampleView {
    sample_view_ending(pipeline, pipeline.sample_ends, progress, running, matches)
}

/// A sample's or a control's row: done once its own last steps are.
fn sample_view_ending(
    pipeline: &Pipeline,
    ends: &[&str],
    progress: &Progress,
    running: bool,
    matches: impl Fn(&str) -> bool,
) -> SampleView {
    let ours = |task: &&Task| {
        task.tag.as_deref().is_some_and(&matches)
            // A step nf-core lets fail doesn't fail the sample (Preseq's in
            // nf-core/cutandrun, found in phase 0).
            && !pipeline.ignored_steps.contains(&last(&task.process))
    };
    let mut tasks: Vec<&Task> = progress.tasks.values().filter(ours).collect();
    // After Continue or Try Again: each of a sample's earlier finished steps
    // stays until Nextflow reports that step for it in this attempt, as the
    // map, its popups and the study rows keep theirs, so the row neither
    // starts again from Waiting nor dips back while its first reused steps
    // come in.
    let earlier: Vec<&Task> = progress
        .before
        .iter()
        .filter(|(hash, _)| !progress.tasks.contains_key(*hash))
        .map(|(_, task)| task)
        .filter(ours)
        .filter(|task| !tasks.iter().any(|now| now.process == task.process))
        .collect();
    tasks.extend(earlier);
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
            finished(task) && sample_step(pipeline, &task.process).is_some() && {
                let step = last(&task.process);
                step == name
                    && (name != "SALMON_QUANT"
                        || sample_step(pipeline, &task.process) == Some(Stage::Counting))
            }
        })
    };
    view.retrying = running
        && tasks
            .iter()
            .any(|task| task.retried && task.state == TaskState::Failed)
        && !tasks
            .iter()
            .any(|task| task.state == TaskState::Completed && task.attempt > 1);
    let any_busy = running
        && tasks.iter().any(|task| {
            task.state == TaskState::Running && !pipeline.after_ends.contains(&last(&task.process))
        });
    if ends.iter().all(|name| ended(name)) && !any_busy {
        view.stage = Stage::Done;
        return view;
    }
    // While running, show the furthest stage this sample has reached.
    // Earlier tasks can still be running, or a later one can be retrying.
    view.stage = tasks
        .iter()
        .filter(|task| running || finished(task))
        .filter_map(|task| sample_step(pipeline, &task.process))
        .max_by_key(|stage| rank(*stage))
        .unwrap_or(Stage::Waiting);
    view
}

#[cfg(test)]
pub(crate) fn sample_view(
    progress: &Progress,
    sample: &str,
    all: &[String],
    running: bool,
) -> SampleView {
    sample_view_for(&nf_core::RNASEQ, progress, running, |tag| {
        super::sample_of(tag, all) == Some(sample)
    })
}

fn study_state(
    pipeline: &Pipeline,
    progress: &Progress,
    step: Study,
    running: bool,
) -> PipelineStepState {
    // Sandhill's own count after nf-core (CUT&RUN and CUT&Tag) has no task.
    if step == Study::CountingFragments {
        return progress.counting.unwrap_or(PipelineStepState::Waiting);
    }
    let tasks: Vec<&Task> = progress
        .tasks
        .values()
        .filter(|task| classify_for(pipeline, &task.process) == Some(Step::Study(step)))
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

fn setup_task_state(
    pipeline: &Pipeline,
    progress: &Progress,
    step: Setup,
    running: bool,
) -> Option<PipelineStepState> {
    let tasks: Vec<&Task> = progress
        .tasks
        .values()
        .filter(|task| classify_for(pipeline, &task.process) == Some(Step::Setup(step)))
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
    let pipeline = work.pipeline();
    let index = &pipeline.index;
    let (waiting, building, keeping) = (index.waiting, index.building, index.keeping);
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
        progress.setup_state(Setup::InstallingNextflow).or_else(|| {
            (pipeline.shows_ready_tools
                && work.plan.tools.state == sandhill_proto::ReadsToolsState::Ready)
                .then_some(PipelineStepState::Done)
        }),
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
    push(waiting, progress.setup_state(waiting), None, None);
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
        setup_task_state(pipeline, progress, Setup::PreparingReference, running)
            .or_else(|| progress.setup_state(Setup::PreparingReference)),
        None,
        None,
    );
    if work.star == StarUse::Build {
        let state = setup_task_state(pipeline, progress, building, running)
            .or_else(|| progress.started_at.map(|_| PipelineStepState::Waiting));
        push(building, state, None, None);
    }
    push(keeping, progress.setup_state(keeping), None, None);
    lines
}

/// The progress file as the page needs it now: a new job that hasn't
/// written its first line yet starts afresh, a run whose job ended without
/// saying so is stopped, and a stopped run's killed steps are stopped
/// (`events::stop_kills_are_not_failures`). With whether the job runs.
fn progress_now(project: &Path, terminal: Option<&TerminalInfo>) -> Result<(Progress, bool)> {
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
    } else if !running
        && !matches!(
            progress.stage,
            PipelineStage::NotStarted
                | PipelineStage::Done
                | PipelineStage::Stopped
                | PipelineStage::Failed
        )
    {
        progress.stage = PipelineStage::Stopped;
    }
    super::events::stop_kills_are_not_failures(&mut progress);
    Ok((progress, running))
}

/// One metro map station's samples, for its popup
/// (`docs/design/metro-map-plan.md`, phase 2).
pub(crate) fn station_detail(
    project: &Path,
    terminal: Option<&TerminalInfo>,
    station: &str,
) -> Result<sandhill_proto::PipelineStationDetail> {
    let work = work(project)?;
    let Some(metro) = work.pipeline().metro else {
        anyhow::bail!("This pipeline has no map.");
    };
    let (progress, running) = progress_now(project, terminal)?;
    let all = names(&work);
    let active = work.active_samples();
    Ok(super::map::station_rows(
        metro,
        &progress,
        &work.map_run(&active),
        running,
        station,
        super::map::RowsWith {
            sample_for_tag: |tag: &str| work.sample_for_tag(tag, &active, &all).map(str::to_owned),
            log_of: |task: &Task| {
                (!progress.work_deleted)
                    .then(|| failure::step_log(task))
                    .flatten()
            },
            now: now(),
        },
    ))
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
    let pipeline = work.pipeline();
    let peaks = pipeline.hand_over == HandOver::Peaks;
    let (mut progress, running) = progress_now(project, terminal)?;
    let all = names(&work);
    let active = work.active_samples();
    let mut rows = Vec::new();
    let mut completed = 0;
    let measured = if peaks {
        Default::default()
    } else {
        quality::sample_numbers(project, &work)
    };
    let atac_quality = (peaks && !running)
        .then(|| atac_quality::saved(project))
        .flatten();
    let analysis = guided::read(project)?;
    let pipeline_record = analysis
        .reads
        .as_ref()
        .and_then(|reads| reads.pipeline.as_ref());
    let atac_record = pipeline_record.and_then(|record| record.atac.as_ref());
    let left_out_at_finish = analysis
        .steps
        .iter()
        .find(|step| step.id == sandhill_proto::GuidedStepId::FindPeaks)
        .filter(|_| progress.stage == PipelineStage::Done)
        .into_iter()
        .flat_map(|step| &step.left_out)
        .filter(|row| row.reason == super::atac_outputs::LEFT_OUT_AFTER_FINISH)
        .collect::<Vec<_>>();
    for sample in &active {
        let ours =
            |tag: &str| work.sample_for_tag(tag, &active, &all) == Some(sample.name.as_str());
        // Every step nf-core runs for a sample has its place in the row:
        // the pinned release's per-sample steps are all known.
        sandhill_proto::rule!(
            "every per-sample step of the pinned nf-core release is known",
            progress
                .tasks
                .values()
                .filter(|task| task.tag.as_deref().is_some_and(ours))
                .all(|task| sample_step(pipeline, &task.process).is_some()),
            "{} has {:?}",
            sample.name,
            progress
                .tasks
                .values()
                .filter(|task| task.tag.as_deref().is_some_and(ours))
                .filter(|task| sample_step(pipeline, &task.process).is_none())
                .map(|task| &task.process)
                .collect::<Vec<_>>()
        );
        let control = sample
            .atac
            .as_ref()
            .is_some_and(|row| row.assignment.is_control());
        let view = sample_view_ending(
            pipeline,
            pipeline.ends_for(control),
            &progress,
            running,
            ours,
        );
        let numbers = measured.get(&sample.name);
        let atac_numbers = peaks.then(|| {
            atac_quality
                .as_ref()
                .and_then(|quality| {
                    quality
                        .samples
                        .iter()
                        .find(|row| row.sample == sample.name)
                        .cloned()
                })
                .unwrap_or_else(|| atac_quality::sample_numbers(project, sample))
        });
        let mut stage = view.stage;
        if progress.stage == PipelineStage::Done && (progress.handed_over.is_some() || peaks) {
            // Handed over: a sample is done when nf-core's counts hold it.
            let done = match pipeline.hand_over {
                HandOver::Counts => numbers.is_some_and(|n| n.counted),
                // A control finds no peaks: done once the run is handed over.
                HandOver::Peaks if control => {
                    pipeline_record.is_some() || view.stage == Stage::Done
                }
                HandOver::Peaks => {
                    pipeline_record.is_some_and(|record| record.samples.contains(&sample.name))
                        || ((progress.handed_over.is_none()
                            || left_out_at_finish
                                .iter()
                                .any(|row| row.sample == sample.name))
                            && atac_numbers
                                .as_ref()
                                .and_then(|n| n.peaks)
                                .is_some_and(|n| n > 0))
                }
            };
            stage = if done { Stage::Done } else { Stage::Failed };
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
            reads: numbers
                .and_then(|n| n.reads)
                .or_else(|| atac_numbers.as_ref()?.reads),
            percent_aligned: numbers
                .and_then(|n| n.percent_aligned)
                .or_else(|| Some(atac_numbers.as_ref()?.alignment? * 100.)),
            reused_steps: view.reused,
            message,
            atac: sample.atac.clone().map(|sample| AtacSampleProgress {
                sample,
                usable_fragments: atac_numbers.as_ref().and_then(|n| n.usable_fragments),
                peaks: atac_numbers.as_ref().and_then(|n| n.peaks),
            }),
        });
    }
    // Where the pipeline has a map, its study rows read the map's units, so
    // they say what the map does (`map::study_row`).
    let map_run = work.map_run(&active);
    let study = (pipeline.study_steps)(work.skip_group_tracks)
        .iter()
        .copied()
        .filter(|step| {
            pipeline
                .metro
                .is_none_or(|table| super::map::row_in_run(table, &map_run, *step))
        })
        .map(|step| PipelineStudyRow {
            step,
            state: pipeline
                .metro
                .and_then(|table| {
                    super::map::study_row(table, &progress, &map_run, running, step, |tag| {
                        work.sample_for_tag(tag, &active, &all).map(str::to_owned)
                    })
                })
                .unwrap_or_else(|| study_state(pipeline, &progress, step, running)),
        })
        .collect();
    if progress.stage == PipelineStage::Stopped && progress.message.is_empty() {
        let restarted = progress
            .started_at
            .zip(crate::system::boot_time())
            .is_some_and(|(start, boot)| boot > start);
        let issue = failure::restarted(pipeline, completed, rows.len(), restarted);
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
    let count_file = pipeline.counts;
    let counts = project.join(count_file).is_file()
        && pipeline_record.is_some_and(|record| record.counts.as_deref() == Some(count_file));
    let counts_in_use = counts && analysis.reads_counts() == Some(count_file);
    let present = if peaks {
        pipeline_record
            .map(|record| record.samples.clone())
            .unwrap_or_default()
    } else if counts {
        handover_samples(project)
    } else {
        Vec::new()
    };
    let missing_samples = if counts {
        missing(
            work.samples
                .iter()
                .filter(|s| !work.leave_out.contains_key(&s.name))
                .filter(|s| !left_out_at_finish.iter().any(|row| row.sample == s.name))
                .map(|s| {
                    (
                        s.name.as_str(),
                        s.atac
                            .as_ref()
                            .is_some_and(|row| row.assignment.is_control()),
                    )
                }),
            &present,
        )
    } else {
        Vec::new()
    };
    let setup = setup_lines(&progress, &work, running);
    // The index this run built and kept, with its receipt's date and time.
    let built = progress
        .star_kept
        .as_deref()
        .filter(|_| work.star == StarUse::Build)
        .and_then(|folder| super::index::receipt(pipeline, Path::new(folder)));
    let index = progress.star_kept.clone().or_else(|| match &work.star {
        StarUse::Use { folder } => Some(folder.clone()),
        StarUse::Build => None,
    });
    let builder = (progress.stage == pipeline.index.waiting_stage)
        .then(|| {
            super::index::builder(pipeline, Path::new(&work.plan.reference.folder))
                .map(|builder| builder.name)
                .or_else(|| progress.star_builder.clone())
        })
        .flatten();
    let deleting = deleting || outputs::deleting(project);
    // The worker must have exited. A preparation failure can be continued
    // even if Nextflow never got as far as creating the work folder.
    let can_continue = !running
        && !deleting
        && (!peaks || !progress.work_deleted)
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
        .chain(left_out_at_finish.into_iter().cloned())
        .collect();
    Ok(PipelineRunState {
        stage: progress.stage,
        terminal: terminal.map(|job| job.id.clone()),
        terminal_running: running,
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
        counts: counts.then(|| count_file.into()),
        counts_in_use,
        missing_samples,
        multiqc_report: project
            .join(pipeline.multiqc)
            .is_file()
            .then(|| pipeline.multiqc.into()),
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
        star_index: (!peaks).then(|| index.clone()).flatten(),
        star_builder: (!peaks).then(|| builder.clone()).flatten(),
        star_built_on: built
            .as_ref()
            .filter(|_| !peaks)
            .map(|receipt| receipt.built_on.clone()),
        star_build_seconds: built
            .as_ref()
            .filter(|_| !peaks)
            .and_then(|receipt| receipt.build_seconds),
        assignment_samples: if counts {
            present
        } else {
            work.samples
                .iter()
                .filter(|s| !work.leave_out.contains_key(&s.name))
                .map(|s| s.name.clone())
                .collect()
        },
        assignments_wait_for_counts: !counts,
        atac: peaks.then(|| AtacProgress {
            image_counts: progress
                .images_count
                .map(|n| (n, work.plan.pipeline.images.len())),
            bwa_index: index,
            bwa_builder: builder,
            bwa_built_on: built.as_ref().map(|receipt| receipt.built_on.clone()),
            bwa_build_seconds: built.and_then(|receipt| receipt.build_seconds),
            groups: if work.skip_group_tracks {
                Vec::new()
            } else {
                group_progress(&progress, &active, running)
            },
            group_tracks_skipped: work.skip_group_tracks,
            outputs: atac_record.map(|record| record.outputs.clone()),
        }),
        map: pipeline
            .metro
            .filter(|_| progress.stage != PipelineStage::NotStarted)
            .map(|metro| {
                let mut map = super::map::stations(
                    metro,
                    &progress,
                    &work.map_run(&active),
                    running,
                    |tag| work.sample_for_tag(tag, &active, &all).map(str::to_owned),
                );
                map.method = work.cut_method();
                map
            }),
    })
}

fn group_progress(
    progress: &Progress,
    active: &[super::SheetSample],
    running: bool,
) -> Vec<AtacGroupProgress> {
    let mut groups = std::collections::BTreeMap::new();
    for row in active.iter().filter_map(|sample| sample.atac.as_ref()) {
        groups.insert(row.assignment.group.as_str(), row.pipeline_group.as_str());
    }
    groups
        .into_iter()
        .map(|(group, id)| {
            let mut state = PipelineStepState::Waiting;
            for task in progress
                .tasks
                .values()
                .filter(|task| atac::group_track(&task.process) && task.tag.as_deref() == Some(id))
            {
                if failed_for_good(task) {
                    state = PipelineStepState::Failed;
                    break;
                }
                if finished(task) && last(&task.process) == "UCSC_BEDGRAPHTOBIGWIG" {
                    state = PipelineStepState::Done;
                } else if state == PipelineStepState::Waiting
                    && running
                    && task.state == TaskState::Running
                {
                    state = PipelineStepState::Running;
                }
            }
            AtacGroupProgress {
                group: group.into(),
                state,
            }
        })
        .collect()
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
    let reason = state
        .failures
        .first()
        .map(|f| f.message.clone())
        .unwrap_or_else(|| "Finished steps are kept.".into());
    // The page's state names no pipeline: the reviewed run, else its
    // peaks part says which.
    let work = super::work(project).ok();
    let pipeline = work.as_ref().map_or_else(
        || {
            if state.atac.is_some() {
                &nf_core::ATACSEQ
            } else {
                &nf_core::RNASEQ
            }
        },
        |work| work.pipeline(),
    );
    // ChIP-seq, CUT&RUN and CUT&Tag count the samples alone and the
    // controls apart (Q1251).
    let chip = work
        .as_ref()
        .and_then(|work| work.plan.atac.as_ref()?.chip.clone());
    let ((done, total), controls) = state.samples_and_controls();
    let label = if done == 1 { "sample" } else { "samples" };
    let atac = state.atac.is_some();
    let done_words = match controls {
        Some((c_done, c_n)) => sandhill_proto::chip_done_words(done, total, c_done, c_n),
        None => format!("{done} of {total} samples"),
    };
    let (kind, title, body) = match state.stage {
        // ATAC-seq's words name the peaks (the Bulk ATAC-seq plan, section
        // 10; `docs/design/done/genome-browser-plan.md`, section 7);
        // ChIP-seq's, CUT&RUN's and CUT&Tag's the samples and controls and
        // the antibody (Q1251).
        PipelineStage::Done if state.missing_samples.is_empty() => (
            Kind::Ready,
            match (atac, controls) {
                (true, Some((_, c_n))) if c_n > 0 => format!(
                    "peaks ready, {done} {label} and {c_n} {}",
                    if c_n == 1 { "control" } else { "controls" }
                ),
                (true, _) => format!("peaks ready, {done} {label}"),
                (false, _) => format!("counts ready, {done} {label}"),
            },
            format!(
                "The full pipeline ({}) {} in {}.",
                pipeline.pin().label(),
                match &chip {
                    Some(chip) if !chip.antibody.is_empty() => {
                        format!("found {}’s peaks", chip.antibody)
                    }
                    _ if atac => "found the peaks".into(),
                    _ => "finished".into(),
                },
                duration(state.elapsed_seconds)
            ),
        ),
        PipelineStage::Done => (
            Kind::Partial,
            if atac {
                format!("peaks found in {done} of {total} samples")
            } else {
                format!("{done} of {total} samples counted")
            },
            format!(
                "Missing from {}: {}.",
                if atac {
                    "the region counts"
                } else {
                    "nf-core's counts"
                },
                state.missing_samples.join(", ")
            ),
        ),
        PipelineStage::Stopped => (
            Kind::Stopped,
            "full pipeline stopped".into(),
            format!("{reason} {done_words} are done."),
        ),
        PipelineStage::Failed => (
            Kind::Failed,
            "full pipeline stopped".into(),
            format!("{reason} {done_words} are done."),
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
        chip: chip.map(|chip| sandhill_proto::ReadsNoticeChip {
            antibody: chip.antibody,
            pipeline: pipeline.name.nf_core().to_owned(),
            completed_controls: controls.map_or(0, |(c, _)| c),
            total_controls: controls.map_or(0, |(_, n)| n),
        }),
    })
}

/// The samples kept that the hand-over has no counts for. A ChIP-seq
/// control is never one: it has no column of counts by design (seen on
/// ENCODE's CTCF run, 2026-12-08, where the four inputs were named
/// missing).
fn missing<'a>(kept: impl Iterator<Item = (&'a str, bool)>, present: &[String]) -> Vec<String> {
    kept.filter(|(name, control)| !control && !present.iter().any(|p| p == name))
        .map(|(name, _)| name.to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_chipseq_control_is_never_missing_from_the_counts() {
        let present = vec!["K562_CTCF_rep1".to_owned()];
        let kept = [
            ("K562_CTCF_rep1", false),
            ("K562_CTCF_rep2", false),
            ("K562_input_rep1", true),
        ];
        assert_eq!(
            super::missing(kept.into_iter(), &present),
            ["K562_CTCF_rep2"]
        );
    }

    use proptest::prelude::*;

    use super::*;

    fn sample_task(process: &str) -> Task {
        Task {
            process: process.into(),
            tag: Some("TP53".into()),
            state: TaskState::Running,
            exit: None,
            attempt: 1,
            workdir: None,
            retried: false,
            submitted_at: 0,
            ended_at: None,
            realtime_ms: None,
        }
    }

    fn active_stage(progress: &Progress) -> Stage {
        sample_view_for(&nf_core::RNASEQ, progress, true, |tag| tag == "TP53").stage
    }

    proptest! {
        #[test]
        fn sample_stage_never_goes_back_as_tasks_finish(
            order in Just(vec![
                "SALMON_QUANT", "PICARD_MARKDUPLICATES", "QUALIMAP_RNASEQ",
                "RSEQC_READDISTRIBUTION",
            ]).prop_shuffle(),
            cached in any::<bool>(),
        ) {
            let mut progress = Progress::default();
            for name in &order {
                progress.tasks.insert((*name).into(), sample_task(name));
            }
            for name in order {
                let before = active_stage(&progress);
                progress.tasks.get_mut(name).unwrap().state = if cached {
                    TaskState::Cached
                } else {
                    TaskState::Completed
                };
                let after = active_stage(&progress);
                prop_assert!(rank(after) >= rank(before), "{name}: {before:?} to {after:?}");
            }
        }
    }

    #[test]
    fn after_continue_a_sample_keeps_its_last_state_until_nextflow_reports_it() {
        let mut progress = Progress::default();
        for (hash, name) in [("a1", "STAR_ALIGN"), ("a2", "PICARD_MARKDUPLICATES")] {
            let mut task = sample_task(&format!("NFCORE_RNASEQ:RNASEQ:{name}"));
            task.state = TaskState::Completed;
            progress.before.insert(hash.into(), task);
        }
        let before = active_stage(&progress);
        assert_ne!(before, Stage::Waiting);
        // Nextflow reports an early step again: the row doesn't dip back.
        progress
            .tasks
            .insert("b1".into(), sample_task("NFCORE_RNASEQ:RNASEQ:TRIMGALORE"));
        assert_eq!(active_stage(&progress), before);
        // Each step Nextflow reports again is this attempt's: the earlier
        // alignment no longer counts once STAR runs again.
        progress.before.remove("a2");
        progress
            .tasks
            .insert("b2".into(), sample_task("NFCORE_RNASEQ:RNASEQ:STAR_ALIGN"));
        assert_eq!(active_stage(&progress), Stage::Aligning);
    }

    proptest! {
        /// Kept earlier steps never change a step Nextflow has reported
        /// in this attempt (the map's rule, `map_chip_tests`): earlier
        /// tasks of steps all reported again change nothing.
        #[test]
        fn earlier_steps_never_change_a_reported_step(
            now in prop::sample::select(vec![
                "NFCORE_RNASEQ:RNASEQ:TRIMGALORE",
                "NFCORE_RNASEQ:RNASEQ:ALIGN_STAR:STAR_ALIGN",
                "NFCORE_RNASEQ:RNASEQ:SALMON_QUANT",
                "NFCORE_RNASEQ:RNASEQ:PICARD_MARKDUPLICATES",
            ]),
            done in any::<bool>(),
            earlier in prop::collection::vec(
                prop::sample::select(vec![
                    "NFCORE_RNASEQ:RNASEQ:TRIMGALORE",
                    "NFCORE_RNASEQ:RNASEQ:ALIGN_STAR:STAR_ALIGN",
                    "NFCORE_RNASEQ:RNASEQ:SALMON_QUANT",
                    "NFCORE_RNASEQ:RNASEQ:PICARD_MARKDUPLICATES",
                    "NFCORE_RNASEQ:RNASEQ:QUALIMAP_RNASEQ",
                    "NFCORE_RNASEQ:RNASEQ:RSEQC_READDISTRIBUTION",
                ]),
                0..8,
            ),
        ) {
            let reported = || {
                let mut progress = Progress::default();
                let mut task = sample_task(now);
                if done {
                    task.state = TaskState::Completed;
                }
                progress.tasks.insert("now".into(), task);
                progress
            };
            let alone = reported();
            let mut kept = reported();
            for (i, name) in earlier.iter().enumerate() {
                // Only earlier tasks of the step reported now.
                let mut task = sample_task(if *name == now { name } else { now });
                task.state = TaskState::Completed;
                kept.before.insert(format!("e{i}"), task);
            }
            prop_assert_eq!(active_stage(&kept), active_stage(&alone));
        }
    }

    proptest! {
        /// A CUT&RUN or CUT&Tag sample done with its peaks, track and
        /// fingerprint stays done while nf-core draws its heat maps, in any
        /// order (seen on the lab server, 2026-12-09: 4 of 4 done became
        /// 3 of 4 when a sample's heat map started).
        #[test]
        fn a_done_cut_and_run_sample_stays_done_through_its_heat_maps(
            order in Just(super::super::cutrun::AFTER_ENDS.to_vec()).prop_shuffle(),
            cached in any::<bool>(),
        ) {
            let pipeline = &nf_core::CUTANDRUN;
            let stage = |progress: &Progress| {
                sample_view_for(pipeline, progress, true, |tag| tag == "K562_R1").stage
            };
            let mut progress = Progress::default();
            // nf-core's own paths (its trace, 2026-12-09).
            let path = |name: &str| match name {
                "UCSC_BEDGRAPHTOBIGWIG" => format!("NFCORE_CUTANDRUN:CUTANDRUN:PREPARE_PEAKCALLING:{name}"),
                "DEEPTOOLS_PLOTFINGERPRINT" => format!("NFCORE_CUTANDRUN:CUTANDRUN:DEEPTOOLS_QC:{name}"),
                _ => format!("NFCORE_CUTANDRUN:CUTANDRUN:{name}"),
            };
            for name in pipeline.sample_ends {
                let mut task = sample_task(&path(name));
                task.tag = Some("K562_R1".into());
                task.state = TaskState::Completed;
                progress.tasks.insert((*name).into(), task);
            }
            prop_assert_eq!(stage(&progress), Stage::Done);
            for name in order {
                let mut task = sample_task(&path(name));
                task.tag = Some("K562_R1".into());
                progress.tasks.insert(name.into(), task);
                prop_assert_eq!(stage(&progress), Stage::Done, "{} running", name);
                progress.tasks.get_mut(name).unwrap().state = if cached {
                    TaskState::Cached
                } else {
                    TaskState::Completed
                };
                prop_assert_eq!(stage(&progress), Stage::Done, "{} ended", name);
            }
        }
    }

    proptest! {
        /// A sample's row shows Failed if any of its tasks failed for good,
        /// Done only when every last step finished and none of its tasks
        /// runs, and otherwise the furthest stage it reached
        /// (`docs/design/property-tests-plan.md`, section 3.4; phase 1's
        /// test above covers "never goes back"). Another sample's tasks
        /// change nothing.
        #[test]
        fn a_sample_row_is_failed_done_or_its_furthest_stage(
            tasks in prop::collection::vec(
                (
                    prop::sample::select(vec![
                        "NFCORE_RNASEQ:RNASEQ:FQ_LINT",
                        "NFCORE_RNASEQ:RNASEQ:FASTQ_SUBSAMPLE_FQ_SALMON:SALMON_QUANT",
                        "NFCORE_RNASEQ:RNASEQ:TRIMGALORE",
                        "NFCORE_RNASEQ:RNASEQ:ALIGN_STAR:STAR_ALIGN",
                        "NFCORE_RNASEQ:RNASEQ:SALMON_QUANT",
                        "NFCORE_RNASEQ:RNASEQ:PICARD_MARKDUPLICATES",
                        "NFCORE_RNASEQ:RNASEQ:QUALIMAP_RNASEQ",
                        "NFCORE_RNASEQ:RNASEQ:RSEQC_READDISTRIBUTION",
                        "NFCORE_RNASEQ:RNASEQ:MULTIQC",
                    ]),
                    prop::sample::select(vec![
                        TaskState::Running,
                        TaskState::Completed,
                        TaskState::Cached,
                        TaskState::Failed,
                        TaskState::Aborted,
                    ]),
                    any::<bool>(),
                    prop::sample::select(vec!["TP53", "GAPDH"]),
                ),
                0..14,
            ),
            running in any::<bool>(),
        ) {
            let mut progress = Progress::default();
            for (i, (process, state, retried, sample)) in tasks.iter().enumerate() {
                let mut task = sample_task(process);
                task.state = *state;
                task.retried = *retried;
                task.tag = Some((*sample).into());
                progress.tasks.insert(format!("{i:02}"), task);
            }
            let view = sample_view_for(&nf_core::RNASEQ, &progress, running, |tag| tag == "TP53");
            let mine: Vec<&Task> = progress.tasks.values().filter(|t| t.tag.as_deref() == Some("TP53")).collect();
            let lost: Vec<&str> = mine.iter().filter(|t| failed_for_good(t)).map(|t| last(&t.process)).collect();
            if !lost.is_empty() {
                prop_assert_eq!(view.stage, Stage::Failed);
                prop_assert!(view.failed.as_deref().is_some_and(|f| lost.contains(&f)));
                return Ok(());
            }
            let ended = |name: &str| mine.iter().any(|t| {
                finished(t) && last(&t.process) == name && sample_step(&nf_core::RNASEQ, &t.process).is_some()
                    && (name != "SALMON_QUANT" || !t.process.contains("FASTQ_SUBSAMPLE_FQ_SALMON"))
            });
            let busy = running && mine.iter().any(|t| t.state == TaskState::Running);
            let done = nf_core::RNASEQ.sample_ends.iter().all(|name| ended(name)) && !busy;
            prop_assert_eq!(view.stage == Stage::Done, done);
            if !done {
                let furthest = mine
                    .iter()
                    .filter(|t| running || finished(t))
                    .filter_map(|t| sample_step(&nf_core::RNASEQ, &t.process))
                    .map(rank)
                    .max()
                    .unwrap_or(0);
                prop_assert_eq!(rank(view.stage), furthest);
                prop_assert!(view.stage != Stage::Failed);
            }
        }
    }

    #[test]
    fn quality_stays_visible_until_counting_also_finishes() {
        let mut progress = Progress::default();
        for name in ["RSEQC_READDISTRIBUTION", "PICARD_MARKDUPLICATES"] {
            let mut task = sample_task(name);
            task.state = TaskState::Completed;
            progress.tasks.insert(name.into(), task);
        }
        for name in ["QUALIMAP_RNASEQ", "SALMON_QUANT"] {
            progress.tasks.insert(name.into(), sample_task(name));
        }
        assert_eq!(active_stage(&progress), Stage::MeasuringQuality);
        progress.tasks.get_mut("QUALIMAP_RNASEQ").unwrap().state = TaskState::Completed;
        assert_eq!(active_stage(&progress), Stage::MeasuringQuality);
        progress.tasks.get_mut("SALMON_QUANT").unwrap().state = TaskState::Completed;
        assert_eq!(active_stage(&progress), Stage::Done);
    }

    #[test]
    fn finished_notices_name_the_release_that_ran() {
        let mut state = PipelineRunState {
            stage: PipelineStage::Done,
            elapsed_seconds: 60,
            completed_samples: 1,
            ..Default::default()
        };
        let project = Path::new("/analysis");
        let rna = notice(project, "run", "Study", &state).unwrap();
        assert_eq!(
            rna.body,
            "The full pipeline (nf-core/rnaseq 3.28.0) finished in 1m 00s."
        );

        assert_eq!(rna.title, "Study: counts ready, 1 sample");

        state.atac = Some(AtacProgress::default());
        let atac = notice(project, "run", "Study", &state).unwrap();
        assert_eq!(
            atac.body,
            "The full pipeline (nf-core/atacseq 2.2.0dev) found the peaks in 1m 00s."
        );
        assert_eq!(atac.title, "Study: peaks ready, 1 sample");
        let sample = |name: &str| sandhill_proto::PipelineSampleProgress {
            name: name.into(),
            stage: Default::default(),
            retrying: false,
            paired: true,
            reads: None,
            percent_aligned: None,
            reused_steps: 0,
            message: None,
            atac: None,
        };
        state.samples = vec![sample("K562_REP1"), sample("K562_REP2")];
        state.missing_samples = vec!["K562_REP2".into()];
        let partial = notice(project, "run", "Study", &state).unwrap();
        assert_eq!(partial.title, "Study: peaks found in 1 of 2 samples");
        assert_eq!(partial.body, "Missing from the region counts: K562_REP2.");
    }
}
