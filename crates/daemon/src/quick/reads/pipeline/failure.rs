//! Failures in plain words with one way forward. Nextflow's own words stay
//! in the job's log; a failed step's own log stays in the work folder.

use std::path::Path;

use sandhill_proto::{
    PipelineAction::{self, *},
    PipelineFailure, PipelineFailureKind as Kind, PipelineSampleStage,
};

use super::events::{Progress, Task, TaskState};
use super::state::sample_step;
use super::{Work, sample_of};
use crate::quick::reads::plan::size;

fn issue(
    kind: Kind,
    message: impl Into<String>,
    advice: impl Into<String>,
    actions: &[PipelineAction],
) -> PipelineFailure {
    PipelineFailure {
        kind,
        sample: None,
        step: None,
        tool: None,
        message: message.into(),
        advice: advice.into(),
        actions: actions.to_vec(),
        step_log: None,
    }
}

/// A tool's name for one of nf-core's steps.
pub(crate) fn tool(process: &str) -> String {
    let name = process.rsplit(':').next().unwrap_or(process);
    let known = [
        ("STAR_", "STAR"),
        ("SALMON_", "Salmon"),
        ("TRIMGALORE", "Trim Galore"),
        ("FQ_", "fq"),
        ("CAT_FASTQ", "cat"),
        ("FASTQC", "FastQC"),
        ("PICARD_", "Picard"),
        ("SAMTOOLS_", "SAMtools"),
        ("QUALIMAP_", "Qualimap"),
        ("RSEQC_", "RSeQC"),
        ("DUPRADAR", "dupRadar"),
        ("STRINGTIE_", "StringTie"),
        ("BEDTOOLS_", "BEDTools"),
        ("UCSC_", "UCSC's tools"),
        ("SUBREAD_", "featureCounts"),
        ("TXIMETA_", "tximport"),
        ("SUMMARIZEDEXPERIMENT", "SummarizedExperiment"),
        ("DESEQ2_", "DESeq2"),
        ("MULTIQC", "MultiQC"),
        ("GUNZIP", "gunzip"),
        ("RSEM_", "RSEM"),
        ("CUSTOM_GTFFILTER", "the GTF filter"),
    ];
    known
        .iter()
        .find(|(prefix, _)| name.starts_with(prefix))
        .map_or_else(|| name.to_owned(), |(_, tool)| (*tool).to_owned())
}

fn doing(process: &str) -> &'static str {
    match sample_step(process) {
        Some(PipelineSampleStage::Checking) => "checking",
        Some(PipelineSampleStage::Trimming) => "trimming",
        Some(PipelineSampleStage::Aligning) => "aligning",
        Some(PipelineSampleStage::Counting) => "counting",
        Some(PipelineSampleStage::MeasuringQuality) => "measuring",
        _ => "working on",
    }
}

pub(crate) fn restarted(done: usize, total: usize, restarted: bool) -> PipelineFailure {
    let when = if restarted {
        "when the server restarted"
    } else {
        "when its job ended"
    };
    issue(
        Kind::Restarted,
        format!("The full pipeline stopped {when}. {done} of {total} samples are done."),
        "Continue Counting reuses the finished steps.",
        &[Continue],
    )
}

pub(crate) fn disk(path: &Path, free: u64) -> PipelineFailure {
    issue(
        Kind::Disk,
        format!(
            "Stopped: the disk with the work folder has {} left.",
            size(free)
        ),
        format!(
            "Free some space on the disk with {}, then Continue Counting.",
            path.display()
        ),
        &[FreeSpace, Continue],
    )
}

pub(crate) fn memory(
    process: &str,
    sample: Option<&str>,
    server: Option<u64>,
    usable: u64,
) -> PipelineFailure {
    let what = tool(process);
    let message = match sample {
        Some(sample) => format!("{what} ran out of memory {} {sample}.", doing(process)),
        None => format!("{what} ran out of memory."),
    };
    let numbers = server.map_or_else(
        || format!("The pipeline could use {}.", size(usable)),
        |total| {
            format!(
                "The server has {}; the pipeline could use {}.",
                size(total),
                size(usable)
            )
        },
    );
    PipelineFailure {
        sample: sample.map(str::to_owned),
        step: Some(last(process).into()),
        tool: Some(what),
        ..issue(
            Kind::Memory,
            format!("{message} {numbers}"),
            "nf-core already tried again with more memory. Use the quick count, or a server with more memory.",
            &[UseQuickCount, OtherServer],
        )
    }
}

fn last(process: &str) -> &str {
    process.rsplit(':').next().unwrap_or(process)
}

pub(crate) fn damaged(process: &str, sample: &str, log: Option<String>) -> PipelineFailure {
    PipelineFailure {
        sample: Some(sample.into()),
        step: Some(last(process).into()),
        tool: Some(tool(process)),
        step_log: log,
        ..issue(
            Kind::DamagedFastq,
            format!("{sample}'s reads didn't pass nf-core's file check."),
            "Replace the file, then Continue Counting; or leave the sample out.",
            &[ReplaceFastq, LeaveOut, ShowStepLog],
        )
    }
}

pub(crate) fn step_failed(
    process: &str,
    sample: Option<&str>,
    log: Option<String>,
) -> PipelineFailure {
    let what = tool(process);
    let message = match sample {
        Some(sample) => format!("{what} failed for {sample}."),
        None => format!("{what} failed."),
    };
    let (advice, actions): (&str, &[PipelineAction]) = if sample.is_some() {
        (
            "nf-core let the running steps finish, then stopped. Leave the sample out, then Continue Counting; finished steps are reused.",
            &[LeaveOut, Continue, ShowStepLog],
        )
    } else {
        (
            "nf-core let the running steps finish, then stopped. The step's log says why.",
            &[ShowStepLog, Continue],
        )
    };
    PipelineFailure {
        sample: sample.map(str::to_owned),
        step: Some(last(process).into()),
        tool: Some(what),
        step_log: log,
        ..issue(Kind::StepFailed, message, advice, actions)
    }
}

pub(crate) fn low_mapping(sample: &str, percent: f64, organism: &str) -> PipelineFailure {
    PipelineFailure {
        sample: Some(sample.into()),
        step: Some("STAR_ALIGN".into()),
        tool: Some("STAR".into()),
        ..issue(
            Kind::LowMapping,
            format!(
                "Only {percent:.1}% of {sample}'s reads aligned to the {organism} genome, so nf-core left it out of the counts."
            ),
            "Check the organism in Your reads, or go on without this sample.",
            &[ChangeOrganism, GoOn],
        )
    }
}

pub(crate) fn containers(kind: &str) -> PipelineFailure {
    issue(
        Kind::Containers,
        format!("{kind} wouldn't start the pipeline's tools for this account."),
        "Show Log has its words; the server's administrator can tell what to change. The quick count needs no container system.",
        &[ShowLog, AskAdministrator, UseQuickCount],
    )
}

pub(crate) fn network() -> PipelineFailure {
    issue(
        Kind::Network,
        "The pipeline, a plugin or a tool's image couldn't be fetched.",
        "Check this server's connection to GitHub and the image registries, then Try Again.",
        &[TryAgain, ShowLog],
    )
}

pub(crate) fn tools(detail: &str) -> PipelineFailure {
    issue(
        Kind::Tools,
        detail.to_owned(),
        "Check and repair sandhill-nextflow, then Continue Counting.",
        &[RepairTools, Continue],
    )
}

pub(crate) fn reference(folder: &str, detail: &str) -> PipelineFailure {
    issue(
        Kind::Reference,
        format!("The reference couldn't be prepared in {folder}. {detail}"),
        "Check the folder is there and has room, then Continue Counting.",
        &[ChangeReferenceFolder, Continue],
    )
}

pub(crate) fn other(detail: &str) -> PipelineFailure {
    issue(
        Kind::Other,
        if detail.is_empty() {
            "The full pipeline stopped. Show Log has Nextflow's words.".to_owned()
        } else {
            detail.to_owned()
        },
        "Show Log has Nextflow's words. Try Again once the cause is fixed.",
        &[ShowLog, TryAgain],
    )
}

fn step_log(task: &Task) -> Option<String> {
    let dir = Path::new(task.workdir.as_deref()?);
    [".command.log", ".command.err"]
        .iter()
        .map(|name| dir.join(name))
        .find(|path| path.is_file())
        .map(|path| path.to_string_lossy().into_owned())
}

fn text_of(path: Option<&str>) -> String {
    path.map(|p| super::super::failure::log_tail(Path::new(p)))
        .unwrap_or_default()
}

const MEMORY_WORDS: &[&str] = &[
    "not enough memory",
    "std::bad_alloc",
    "Cannot allocate memory",
    "OutOfMemoryError",
    "out of memory",
    "Killed",
];

const CONTAINER_WORDS: &[&str] = &[
    "FATAL:   container creation failed",
    "FATAL:   While making image",
    "FATAL:   could not open image",
    "user namespace",
    "permission denied while trying to connect to the Docker daemon",
    "Cannot connect to the Docker daemon",
    "squashfuse",
    "no such file or directory: unknown",
];

const NETWORK_WORDS: &[&str] = &[
    "Failed to pull singularity image",
    "Failed to pull apptainer image",
    "Unable to pull",
    "UnknownHostException",
    "Connection refused",
    "Connection timed out",
    "Cannot find `nf-core/rnaseq`",
    "Unknown project `nf-core/rnaseq`",
    "Plugin with id",
    "Cannot download plugin",
    "Remote resource not found",
    "Unable to access the GitHub",
    // GitHub allows 60 requests an hour without signing in.
    "API rate limit exceeded",
    "Cannot read project manifest",
];

/// Steps that failed for good in this attempt, each in plain words. When
/// none did, Nextflow's own words decide.
pub(crate) fn classify(work: &Work, progress: &Progress, log: &str) -> Vec<PipelineFailure> {
    let all = super::names(work);
    let mut found = Vec::new();
    let failed: Vec<&Task> = progress
        .tasks
        .values()
        .filter(|task| task.state == TaskState::Failed && !task.retried)
        .collect();
    for task in failed {
        let sample = task.tag.as_deref().and_then(|tag| sample_of(tag, &all));
        let log_path = step_log(task);
        let text = text_of(log_path.as_deref());
        let exit = task.exit.unwrap_or_default();
        let issue = if matches!(exit, 137 | 140) || MEMORY_WORDS.iter().any(|w| text.contains(w)) {
            memory(
                &task.process,
                sample,
                work.plan.memory_bytes,
                work.plan.memory_to_use_bytes,
            )
        } else if text.contains("No space left on device") {
            let mut issue = disk(&work.work_folder, 0);
            issue.message = "The disk with the work folder filled up.".into();
            issue
        } else if CONTAINER_WORDS.iter().any(|w| text.contains(w)) {
            containers(work.container.kind.name())
        } else if let Some(sample) = sample.filter(|_| last(&task.process) == "FQ_LINT") {
            damaged(&task.process, sample, log_path)
        } else {
            step_failed(&task.process, sample, log_path)
        };
        if !found.contains(&issue) {
            found.push(issue);
        }
    }
    if !found.is_empty() {
        return found;
    }
    let issue = if CONTAINER_WORDS.iter().any(|w| log.contains(w)) {
        containers(work.container.kind.name())
    } else if NETWORK_WORDS.iter().any(|w| log.contains(w)) {
        network()
    } else if log.contains("JAVA_HOME") || log.contains("Cannot find Java") {
        tools("Nextflow couldn't start its Java.")
    } else if log.contains("Process requirement exceeds available memory") {
        memory(
            "NEXTFLOW",
            None,
            work.plan.memory_bytes,
            work.plan.memory_to_use_bytes,
        )
    } else {
        let line = log
            .lines()
            .rev()
            .map(str::trim)
            .find(|line| line.starts_with("ERROR ~ "))
            .map(|line| line.trim_start_matches("ERROR ~ ").to_owned())
            .unwrap_or_default();
        other(&line)
    };
    vec![issue]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_and_memory_in_plain_words() {
        assert_eq!(tool("NFCORE_RNASEQ:RNASEQ:ALIGN_STAR:STAR_ALIGN"), "STAR");
        assert_eq!(
            tool(
                "NFCORE_RNASEQ:RNASEQ:FASTQ_QC_TRIM_FILTER_SETSTRANDEDNESS:FASTQ_FASTQC_UMITOOLS_TRIMGALORE:TRIMGALORE"
            ),
            "Trim Galore"
        );
        let issue = memory(
            "NFCORE_RNASEQ:RNASEQ:ALIGN_STAR:STAR_ALIGN",
            Some("KO_2"),
            Some(64_000_000_000),
            56_000_000_000,
        );
        assert_eq!(
            issue.message,
            "STAR ran out of memory aligning KO_2. The server has 64 GB; the pipeline could use 56 GB."
        );
        assert_eq!(issue.actions, vec![UseQuickCount, OtherServer]);
        assert_eq!(issue.step.as_deref(), Some("STAR_ALIGN"));
        assert_eq!(
            disk(Path::new("/scratch/work"), 20_000_000_000).message,
            "Stopped: the disk with the work folder has 20 GB left."
        );
    }

    #[test]
    fn githubs_hourly_limit_is_a_fetch_to_try_again() {
        let log = "Pulling nf-core/rnaseq:f24c6c0e ...\nWARN: Cannot read project manifest -- Cause: API rate limit exceeded -- Provide your GitHub user name and password to get a higher rate limit\n";
        assert_eq!(network().kind, Kind::Network);
        assert!(NETWORK_WORDS.iter().any(|w| log.contains(w)));
    }
}
