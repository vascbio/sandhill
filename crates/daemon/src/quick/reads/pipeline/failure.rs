//! Failures in plain words with one way forward. Nextflow's own words stay
//! in the job's log; a failed step's own log stays in the work folder.

use std::path::Path;

use std::io::{self, Read as _};

use sandhill_proto::{
    PipelineAction::{self, *},
    PipelineFailure, PipelineFailureKind as Kind, PipelineFailureReason as Reason,
    PipelineSampleStage,
};

use super::events::{Progress, Task, TaskState};
use super::nf_core::{self, HandOver, Pipeline};
use super::state::stage_for_process;
use super::{SheetSample, Work, atac};
use crate::quick::reads::failure as reads_failure;
use crate::quick::reads::plan::size;
use crate::quick::reads::reference::{DownloadConnection, DownloadFailed, pipeline::Sources};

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
        file: None,
        reason: None,
        image: None,
    }
}

/// A tool's name for one of nf-core's steps.
pub(crate) fn tool(process: &str) -> String {
    let name = process.rsplit(':').next().unwrap_or(process);
    let known = [
        ("STAR_", "STAR"),
        ("BWA_", "BWA"),
        ("MACS3_", "MACS3"),
        ("MERGED_LIBRARY_ATAQV", "ataqv"),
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
    match stage_for_process(process) {
        Some(PipelineSampleStage::Checking) => "checking",
        Some(PipelineSampleStage::Trimming) => "trimming",
        Some(PipelineSampleStage::Aligning) => "aligning",
        Some(PipelineSampleStage::Counting) => "counting",
        Some(PipelineSampleStage::Filtering) => "filtering",
        Some(PipelineSampleStage::FindingPeaks) => "finding peaks in",
        Some(PipelineSampleStage::MeasuringQuality) => "measuring",
        _ => "working on",
    }
}

pub(super) fn restarted(
    pipeline: &Pipeline,
    done: usize,
    total: usize,
    restarted: bool,
) -> PipelineFailure {
    let when = if restarted {
        "when the server restarted"
    } else {
        "when its job ended"
    };
    issue(
        Kind::Restarted,
        format!("The full pipeline stopped {when}. {done} of {total} samples are done."),
        format!("{} reuses the finished steps.", pipeline.continue_label),
        &[Continue],
    )
}

pub(super) fn disk(pipeline: &Pipeline, path: &Path, free: u64) -> PipelineFailure {
    issue(
        Kind::Disk,
        format!(
            "Stopped: the disk with the work folder has {} left.",
            size(free)
        ),
        format!(
            "Free some space on the disk with {}, then {}.",
            path.display(),
            pipeline.continue_label,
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

fn file_name(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
}

/// nf-core's file check refused a sample's reads: in the drawn words when
/// Sandhill can name the file and say why, else in plain ones.
pub(crate) fn damaged(
    process: &str,
    sample: &str,
    log: Option<String>,
    file: Option<&str>,
    reason: Option<Reason>,
) -> PipelineFailure {
    let named = file.map(file_name);
    let message = match (reason, named) {
        (Some(Reason::Truncated), Some(name)) => {
            format!("{name} ends in the middle of a read. It was probably not copied completely.")
        }
        (Some(Reason::Truncated), None) => format!(
            "One of {sample}'s files ends in the middle of a read. It was probably not copied completely."
        ),
        (Some(Reason::Damaged), Some(name)) => format!(
            "{name} ends in the middle of a read or is damaged. It may not have been copied completely."
        ),
        (Some(Reason::NotFastq), Some(name)) => format!("{name} doesn't contain FASTQ reads."),
        (Some(Reason::PairNames), _) => format!(
            "{sample}'s read 1 and read 2 have different read names, so they aren't a pair."
        ),
        (Some(Reason::PairLengths), _) => {
            format!("{sample}'s two files have different numbers of reads, so they aren't a pair.")
        }
        _ => format!("{sample}'s reads didn't pass nf-core's file check."),
    };
    let advice = if named.is_some() && matches!(reason, Some(Reason::Truncated | Reason::Damaged)) {
        format!(
            "Copy it again and check it against the facility's checksum, then Continue Counting: finished steps are reused. Or leave {sample} out."
        )
    } else {
        format!(
            "Copy {sample}'s files again and check them against the facility's checksums, then Continue Counting: finished steps are reused. Or leave {sample} out."
        )
    };
    PipelineFailure {
        sample: Some(sample.into()),
        step: Some(last(process).into()),
        tool: Some(tool(process)),
        step_log: log,
        file: file.map(str::to_owned),
        reason,
        ..issue(
            Kind::DamagedFastq,
            message,
            advice,
            &[ReplaceFastq, LeaveOut, ShowStepLog],
        )
    }
}

/// fq's own words, read back: the file it names and what it found. fq
/// writes `<file>:<line>:<column>: [<code>] <check>: <what>` for a read
/// that fails a check; a compressed file that ends early is an I/O error
/// that names no file; a pair with fewer reads in one file says which
/// side ended first (fq 0.12.0, seen on 2026-11-28).
pub(crate) fn read_fq(text: &str) -> Option<(Option<String>, Reason)> {
    for line in text.lines().map(str::trim) {
        if let Some(at) = line.find(": [")
            && let Some(code) = line.get(at + 3..at + 7)
        {
            let place = &line[..at];
            let mut parts = place.rsplitn(3, ':');
            let (column, row, file) = (parts.next(), parts.next(), parts.next());
            let numbers = column.is_some_and(|c| c.bytes().all(|b| b.is_ascii_digit()))
                && row.is_some_and(|r| r.bytes().all(|b| b.is_ascii_digit()));
            let Some(file) = file.filter(|_| numbers) else {
                continue;
            };
            let reason = match code {
                "P001" => Reason::PairNames,
                "S003" if row == Some("1") => Reason::NotFastq,
                _ => Reason::Damaged,
            };
            return Some((Some(file.to_owned()), reason));
        }
        if line.ends_with("-src unexpectedly ended") {
            return Some((None, Reason::PairLengths));
        }
        if line.contains("corrupt deflate stream") || line.contains("unexpected end of file") {
            return Some((None, Reason::Truncated));
        }
        if line.contains("invalid gzip header") {
            return Some((None, Reason::NotFastq));
        }
    }
    None
}

/// Whether a FASTQ file ends early or is broken: a compressed one is read
/// to its end, a plain one's last read is checked.
fn ends_early(path: &Path) -> std::io::Result<bool> {
    let mut file = std::fs::File::open(path)?;
    let mut head = [0_u8; 2];
    let gzip = file.read(&mut head)? == 2 && head == [0x1f, 0x8b];
    let file = std::fs::File::open(path)?;
    if gzip {
        let mut reader = flate2::read::MultiGzDecoder::new(std::io::BufReader::new(file));
        let mut buffer = vec![0_u8; 1 << 20];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => return Ok(false),
                Ok(_) => {}
                Err(_) => return Ok(true),
            }
        }
    }
    let text = super::super::failure::log_tail(path);
    let lines: Vec<&str> = text.lines().collect();
    if !text.ends_with('\n') || lines.len() < 4 {
        return Ok(true);
    }
    let read = &lines[lines.len() - 4..];
    Ok(!(read[0].starts_with('@') && read[2].starts_with('+') && read[1].len() == read[3].len()))
}

/// The file a failed file check is about, as the sheet names it: the one fq
/// names, else the one among the sample's that ends early. A merged lane
/// (`<sample>_2.merged.fastq.gz`) narrows the search to that read.
pub(crate) fn damaged_file(
    sample: &SheetSample,
    workdir: Option<&Path>,
    named: Option<&str>,
) -> Option<String> {
    let files: Vec<&String> = sample
        .lanes
        .iter()
        .flatten()
        .filter(|path| !path.is_empty())
        .collect();
    if let Some(named) = named {
        let base = file_name(named);
        // The step's own link leads to the file it read.
        let linked = workdir
            .and_then(|dir| std::fs::canonicalize(dir.join(base)).ok())
            .map(|path| path.to_string_lossy().into_owned());
        if let Some(found) = files
            .iter()
            .find(|file| Some(file.as_str()) == linked.as_deref() || file_name(file) == base)
        {
            return Some((*found).clone());
        }
    }
    let mate = named.map(file_name).and_then(|base| {
        let stem = base.strip_suffix(".merged.fastq.gz")?;
        stem.rsplit_once('_')
            .and_then(|(_, n)| n.parse::<usize>().ok())
    });
    sample
        .lanes
        .iter()
        .flat_map(|lane| lane.iter().enumerate())
        .filter(|(at, path)| !path.is_empty() && mate.is_none_or(|n| n == at + 1))
        .map(|(_, path)| path)
        .find(|path| ends_early(Path::new(path)).unwrap_or(false))
        .cloned()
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

/// A tool's image couldn't be fetched: the step that needed it, the image
/// and, when the registry's words say, why.
pub(crate) fn image(
    process: Option<&str>,
    url: Option<&str>,
    reason: Option<Reason>,
) -> PipelineFailure {
    // The step that needed it, else the pinned image's first step.
    let step = process.map(|p| last(p).to_owned()).or_else(|| {
        let url = url?;
        nf_core::ALL
            .iter()
            .flat_map(|pipeline| pipeline.pin().images.iter())
            .find(|image| {
                url.contains(image.singularity.as_str())
                    || image.singularity.contains(url)
                    || image
                        .apptainer
                        .as_ref()
                        .is_some_and(|candidate| candidate.contains(url) || url.contains(candidate))
            })
            .and_then(|image| image.steps.first().cloned())
    });
    let what = step.as_deref().map(tool);
    let because = match reason {
        Some(Reason::RegistryTimeout) => ": the registry stopped answering",
        Some(Reason::RegistryUnreachable) => ": the registry couldn't be reached",
        Some(Reason::RegistryRefused) => ": the registry refused it",
        _ => "",
    };
    let message = match &what {
        Some(tool) => format!("This server couldn't fetch the image for {tool}{because}."),
        None => format!("This server couldn't fetch a tool's image{because}."),
    };
    PipelineFailure {
        step,
        tool: what,
        image: url.map(str::to_owned),
        reason,
        ..issue(
            Kind::Network,
            message,
            "Check this server's connection to the image registries, then Try Again.",
            &[TryAgain, ShowLog],
        )
    }
}

/// Why a registry gave up, from its or the container system's words.
fn registry_reason(text: &str, status: Option<i32>) -> Option<Reason> {
    let lower = text.to_ascii_lowercase();
    if matches!(status, Some(137 | 143))
        || [
            "timeout",
            "timed out",
            "deadline exceeded",
            "request canceled while waiting",
        ]
        .iter()
        .any(|w| lower.contains(w))
    {
        Some(Reason::RegistryTimeout)
    } else if [
        "no such host",
        "unknownhost",
        "could not resolve",
        "connection refused",
        "network is unreachable",
    ]
    .iter()
    .any(|w| lower.contains(w))
    {
        Some(Reason::RegistryUnreachable)
    } else if [
        "unauthorized",
        "denied",
        "manifest unknown",
        "not found",
        "forbidden",
        " 403",
        " 404",
    ]
    .iter()
    .any(|w| lower.contains(w))
    {
        Some(Reason::RegistryRefused)
    } else {
        None
    }
}

/// Nextflow's own words when a Singularity or Apptainer image couldn't be
/// pulled before a step (Nextflow 26.10.7): the step, the image and why.
/// `Failed to pull singularity image` is followed by `command:` (the pull,
/// ending with the image), `status :` and `message:` lines.
pub(crate) fn pull_failure(log: &str) -> Option<PipelineFailure> {
    let at = log
        .rfind("Failed to pull singularity image")
        .or_else(|| log.rfind("Failed to pull apptainer image"))?;
    let before = &log[..at];
    let process = before
        .lines()
        .rev()
        .find_map(|line| {
            line.trim()
                .strip_prefix("ERROR ~ Error executing process > '")
        })
        .map(|name| {
            let name = name.trim_end_matches('\'');
            name.split(" (").next().unwrap_or(name).to_owned()
        });
    let after = &log[at..];
    let url = after
        .lines()
        .find_map(|line| line.trim().strip_prefix("command:"))
        .and_then(|command| {
            command
                .split_whitespace()
                .find(|word| word.contains("://") || word.starts_with("docker://"))
        });
    let status = after
        .lines()
        .find_map(|line| line.trim().strip_prefix("status :"))
        .and_then(|code| code.trim().parse().ok());
    let message = after.split_once("message:").map_or("", |(_, rest)| rest);
    Some(image(
        process.as_deref(),
        url,
        registry_reason(message, status),
    ))
}

/// Docker pulls an image when a step first runs; a failed pull fails that
/// step with Docker's own words in its log.
fn docker_pull(process: &str, text: &str) -> Option<PipelineFailure> {
    let line = text
        .lines()
        .find(|line| line.contains("Unable to find image '"))?;
    let url = line
        .split_once("Unable to find image '")
        .and_then(|(_, rest)| rest.split('\'').next());
    Some(image(Some(process), url, registry_reason(text, None)))
}

pub(super) fn tools(pipeline: &Pipeline, detail: &str) -> PipelineFailure {
    issue(
        Kind::Tools,
        detail.to_owned(),
        format!(
            "Check and repair sandhill-nextflow, then {}.",
            pipeline.continue_label
        ),
        &[RepairTools, Continue],
    )
}

pub(super) fn reference(
    pipeline: &Pipeline,
    sources: &Sources,
    error: &anyhow::Error,
) -> PipelineFailure {
    let resume = pipeline.continue_label;
    let folder = sources.release.join("sources");
    // Writing the download into the folder can fail inside the download
    // too: a folder problem wins, since sending would fail the same way.
    let folder_error = error
        .downcast_ref::<reads_failure::Reported>()
        .is_some_and(|reported| {
            reported.0.kind == sandhill_proto::ReadsFailureKind::ReferenceFolder
        })
        || error
            .chain()
            .filter_map(|cause| cause.downcast_ref::<io::Error>())
            .any(|error| {
                matches!(
                    error.kind(),
                    io::ErrorKind::NotFound
                        | io::ErrorKind::NotADirectory
                        | io::ErrorKind::IsADirectory
                        | io::ErrorKind::PermissionDenied
                        | io::ErrorKind::ReadOnlyFilesystem
                        | io::ErrorKind::StorageFull
                        | io::ErrorKind::QuotaExceeded
                )
            });
    let connection = error.downcast_ref::<DownloadConnection>();
    let failed = error.downcast_ref::<DownloadFailed>();
    if !folder_error && (connection.is_some() || failed.is_some()) {
        let (names, bytes) = missing_sources(sources);
        let send = format!(
            "Download on This Mac and Send brings the missing files from this Mac ({}).",
            size(bytes)
        );
        let actions = &[DownloadAndSend, ChangeReferenceFolder, Continue];
        let mut failure = match connection {
            Some(connection) => issue(
                Kind::Reference,
                format!(
                    "{connection}. The problem could be with the site or the server's network."
                ),
                format!(
                    "{send} Or ask whoever runs the server to allow connections to {}, or put the files ({names}) in {} yourself: Sandhill reuses files whose sizes and checksums match. Then select {resume}.",
                    connection.host,
                    folder.display(),
                ),
                actions,
            ),
            None => issue(
                Kind::Reference,
                format!(
                    "The reference couldn't be prepared in {}. {error:#}",
                    sources.release.display()
                ),
                format!(
                    "{send} Or put the files ({names}) in {} yourself: Sandhill reuses files whose sizes and checksums match. Then select {resume}.",
                    folder.display(),
                ),
                actions,
            ),
        };
        failure.file = connection
            .map(|connection| connection.file.clone())
            .or_else(|| failed.map(|failed| failed.file.clone()));
        return failure;
    }

    let advice = if folder_error {
        format!(
            "Check that the folder is there, that you can write to it and that it has room, then select {resume}."
        )
    } else {
        format!("Show Log has details. Once you have fixed the problem, select {resume}.")
    };
    issue(
        Kind::Reference,
        format!(
            "The reference couldn't be prepared in {}. {error:#}",
            sources.release.display()
        ),
        advice,
        &[ChangeReferenceFolder, Continue],
    )
}

/// The GTF and genome still missing from the release, by name, and their
/// size: a checked download is only moved into place whole, so a file of
/// the pinned size has arrived. Both, when neither is missing.
fn missing_sources(sources: &Sources) -> (String, u64) {
    let all = [&sources.annotation, &sources.genome];
    let mut missing: Vec<_> = all
        .into_iter()
        .filter(|file| {
            !std::fs::symlink_metadata(sources.release.join("sources").join(&file.name))
                .is_ok_and(|meta| meta.is_file() && meta.len() == file.bytes)
        })
        .collect();
    if missing.is_empty() {
        missing = all.to_vec();
    }
    let names = missing
        .iter()
        .map(|file| file.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    (names, missing.iter().map(|file| file.bytes).sum())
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

/// A step's own log, the file Show the Step's Log opens: its
/// `.command.log`, else its `.command.err`, while they are there.
pub(crate) fn step_log(task: &Task) -> Option<String> {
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
    "container creation failed",
    "failed to create container process",
    "failed to set mount propagation",
    "while making image",
    "could not open image",
    "could not write info to setgroups",
    "user namespace",
    "permission denied while trying to connect to the docker daemon",
    "cannot connect to the docker daemon",
    "squashfuse",
    "no such file or directory: unknown",
];

fn error_words(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    [
        "error",
        "fatal",
        "failed",
        "denied",
        "not found",
        "cannot",
        "no such file",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

fn container_detail(text: &str) -> Option<String> {
    diagnostic(text, |line| {
        let lower = line.to_ascii_lowercase();
        CONTAINER_WORDS.iter().any(|word| lower.contains(word))
    })
}

fn diagnostic(text: &str, matches: impl Fn(&str) -> bool) -> Option<String> {
    crate::mcp::text::strip_ansi(text)
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty() && matches(line))
        .map(|line| {
            let line = ["ERROR", "FATAL"]
                .iter()
                .find_map(|prefix| line.strip_prefix(prefix)?.trim_start().strip_prefix(':'))
                .unwrap_or(line)
                .trim();
            line.chars().take(300).collect()
        })
}

const NETWORK_WORDS: &[&str] = &[
    "Failed to pull singularity image",
    "Failed to pull apptainer image",
    "Unable to pull",
    "UnknownHostException",
    "Connection refused",
    "Connection timed out",
    "Plugin with id",
    "Cannot download plugin",
    "Remote resource not found",
    "Unable to access the GitHub",
    // GitHub allows 60 requests an hour without signing in.
    "API rate limit exceeded",
    "Cannot read project manifest",
];

/// Nextflow couldn't fetch a pinned pipeline's code: it names the pipeline.
fn unreachable_pipeline(log: &str) -> bool {
    nf_core::ALL.iter().any(|pipeline| {
        let name = &pipeline.pin().name;
        log.contains(&format!("Cannot find `{name}`"))
            || log.contains(&format!("Unknown project `{name}`"))
    })
}

/// Steps that failed for good in this attempt, each in plain words. When
/// none did, Nextflow's own words decide.
pub(crate) fn classify(work: &Work, progress: &Progress, log: &str) -> Vec<PipelineFailure> {
    let all = super::names(work);
    let active = work.active_samples();
    let pipeline = work.pipeline();
    let peaks = pipeline.hand_over == HandOver::Peaks;
    let pulled = pull_failure(log);
    let mut found = Vec::new();
    let failed: Vec<&Task> = progress
        .tasks
        .values()
        .filter(|task| task.state == TaskState::Failed && !task.retried)
        // Steps nf-core lets fail (Preseq's in nf-core/cutandrun) stop nothing.
        .filter(|task| !pipeline.ignored_steps.contains(&last(&task.process)))
        .collect();
    for task in failed {
        let sample = task
            .tag
            .as_deref()
            .and_then(|tag| work.sample_for_tag(tag, &active, &all));
        let log_path = step_log(task);
        // The step's whole output, and its errors on their own.
        let error_file = task
            .workdir
            .as_deref()
            .map(|dir| Path::new(dir).join(".command.err"));
        let error_file = error_file.as_deref().and_then(Path::to_str);
        let stderr = text_of(error_file);
        let output = text_of(log_path.as_deref());
        let text = format!("{stderr}\n{output}");
        let exit = task.exit.unwrap_or_default();
        let container_error = container_detail(&stderr)
            .zip(error_file)
            .or_else(|| container_detail(&output).zip(log_path.as_deref()));
        let mut issue = if let Some((detail, path)) = container_error {
            let mut issue = containers(work.container.kind.name());
            issue.message.push_str(&format!(" {detail}"));
            issue.step = Some(last(&task.process).into());
            issue.step_log = Some(path.to_owned());
            issue.actions.push(ShowStepLog);
            issue
        } else if matches!(exit, 137 | 140) || MEMORY_WORDS.iter().any(|w| text.contains(w)) {
            if pipeline.group_tracks && atac::group_track(&task.process) {
                let group = active
                    .iter()
                    .filter_map(|sample| sample.atac.as_ref())
                    .find(|row| Some(row.pipeline_group.as_str()) == task.tag.as_deref())
                    .map(|row| row.assignment.group.as_str())
                    .unwrap_or("the group");
                let mut issue = atac::failure(
                    Kind::GroupTrackMemory,
                    None,
                    format!(
                        "Making one track for {group} ran out of memory ({} available to the pipeline).",
                        size(work.plan.memory_to_use_bytes)
                    ),
                    "Continue Without Group Tracks to reuse finished steps and keep the group peaks.",
                    &[ContinueWithoutGroupTracks, ShowStepLog],
                );
                issue.step = Some(last(&task.process).into());
                issue.tool = Some(tool(&task.process));
                issue.step_log = log_path.clone();
                issue
            } else {
                memory(
                    &task.process,
                    sample,
                    work.plan.memory_bytes,
                    work.plan.memory_to_use_bytes,
                )
            }
        } else if text.contains("No space left on device") {
            let mut issue = disk(pipeline, &work.work_folder, 0);
            issue.message = "The disk with the work folder filled up.".into();
            issue
        } else if let Some(pull) = docker_pull(&task.process, &text).or_else(|| {
            pulled
                .clone()
                .filter(|pull| pull.step.as_deref() == Some(last(&task.process)))
        }) {
            pull
        } else if let Some(sample) = sample.filter(|_| {
            pipeline.name == sandhill_proto::PipelineName::Chipseq
                && last(&task.process) == "MACS3_CALLPEAK"
                && super::chip::model_failed(&text)
        }) {
            let mut issue = super::chip::fragment_length(sample);
            issue.step = Some(last(&task.process).into());
            issue.tool = Some(tool(&task.process));
            issue.step_log = log_path;
            issue
        } else if peaks
            && sample.is_some()
            && ((text.to_ascii_lowercase().contains("no peaks")
                && last(&task.process) == "MACS3_CALLPEAK")
                || ([
                    "FRIP_SCORE",
                    "HOMER_ANNOTATEPEAKS",
                    "MERGED_LIBRARY_ATAQV_ATAQV",
                ]
                .contains(&last(&task.process))
                    && task
                        .workdir
                        .as_deref()
                        .and_then(|workdir| std::fs::read_dir(workdir).ok())
                        .is_some_and(|entries| {
                            entries.flatten().any(|entry| {
                                let name = entry.file_name().to_string_lossy().into_owned();
                                (name.ends_with(".narrowPeak") || name.ends_with(".broadPeak"))
                                    && std::fs::metadata(entry.path())
                                        .is_ok_and(|meta| meta.len() == 0)
                            })
                        })))
        {
            let sample = sample.unwrap_or_default();
            let mut issue = if pipeline.name == sandhill_proto::PipelineName::Chipseq {
                let control = active
                    .iter()
                    .find(|row| row.name == sample)
                    .and_then(|row| row.atac.as_ref()?.assignment.control.as_deref());
                super::chip::no_peaks(sample, control)
            } else {
                atac::no_peaks(sample)
            };
            issue.step = Some(last(&task.process).into());
            issue.tool = Some(tool(&task.process));
            issue.step_log = log_path;
            issue
        } else if let Some(sample) = sample.filter(|_| {
            last(&task.process) == "FQ_LINT"
                || (peaks
                    && last(&task.process) == "TRIMGALORE"
                    && (text.contains("FASTQ format")
                        || text.contains("unexpected end of file")
                        || text.contains("different number of reads")
                        || text.contains("incorrectly paired")))
        }) {
            let read = read_fq(&text);
            let workdir = task.workdir.as_deref().map(Path::new);
            let file = work
                .samples
                .iter()
                .find(|s| s.name == sample)
                .and_then(|sheet| {
                    damaged_file(
                        sheet,
                        workdir,
                        read.as_ref().and_then(|(f, _)| f.as_deref()),
                    )
                });
            let reason = read.map(|(_, reason)| reason);
            damaged(&task.process, sample, log_path, file.as_deref(), reason)
        } else {
            let mut issue = step_failed(&task.process, sample, log_path);
            if let Some(detail) = diagnostic(&stderr, error_words)
                .or_else(|| diagnostic(&stderr, |_| true))
                .or_else(|| diagnostic(&text, error_words))
            {
                issue.message.push_str(&format!(" {detail}"));
            }
            issue
        };
        if peaks {
            peaks_words(pipeline, &mut issue);
            control_words(work, &mut issue);
        }
        if !found.contains(&issue) {
            found.push(issue);
        }
    }
    if !found.is_empty() {
        return found;
    }
    let mut issue = if let Some(pull) = pulled {
        pull
    } else if let Some(detail) = container_detail(log) {
        let mut issue = containers(work.container.kind.name());
        issue.message.push_str(&format!(" {detail}"));
        issue
    } else if let Some(words) = pipeline.load_failure.filter(|_| {
        log.contains("Script compilation error")
            || log.contains("Unexpected input")
            || log.contains("Unable to load plugin")
            || log.contains("No such function") && log.contains("plugin")
    }) {
        tools(pipeline, words)
    } else if NETWORK_WORDS.iter().any(|w| log.contains(w)) || unreachable_pipeline(log) {
        network()
    } else if log.contains("JAVA_HOME") || log.contains("Cannot find Java") {
        tools(pipeline, "Nextflow couldn't start its Java.")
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
    if peaks {
        peaks_words(pipeline, &mut issue);
    }
    vec![issue]
}

/// A peaks run has no quick count to fall back on, and its own Continue.
/// A control's damaged reads: the samples that need it, and choosing
/// another control in Your reads instead of leaving it out.
fn control_words(work: &Work, issue: &mut PipelineFailure) {
    let Some(control) = issue.sample.clone() else {
        return;
    };
    let is_control = work
        .samples
        .iter()
        .find(|row| row.name == control)
        .and_then(|row| row.atac.as_ref())
        .is_some_and(|row| row.assignment.is_control());
    if !is_control {
        return;
    }
    let served: Vec<&str> = work
        .samples
        .iter()
        .filter(|row| {
            row.atac
                .as_ref()
                .is_some_and(|atac| atac.assignment.control.as_deref() == Some(control.as_str()))
        })
        .map(|row| row.name.as_str())
        .collect();
    if served.is_empty() {
        return;
    }
    let names = match served.as_slice() {
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        [] => String::new(),
    };
    let verb = if served.len() == 1 { "needs" } else { "need" };
    // "ENCFF222INB.fastq.gz, the reads of K562_input_2, ends in the middle
    // of a read." (drawn as `fail-control`, approved on 2026-12-08).
    if !issue.message.contains(control.as_str()) {
        issue.message = issue.message.replacen(
            " ends in the middle of a read",
            &format!(", the reads of {control}, ends in the middle of a read"),
            1,
        );
    }
    issue.advice = format!(
        "{names} {verb} it as {} control. Replace the file and Continue Finding Peaks, or choose another control for {names} in Your reads.",
        if served.len() == 1 { "its" } else { "their" }
    );
    issue.actions.retain(|action| *action != LeaveOut);
    if !issue.actions.contains(&ChooseControl) {
        issue.actions.insert(0, ChooseControl);
    }
}

pub(super) fn peaks_words(pipeline: &Pipeline, issue: &mut PipelineFailure) {
    if issue.actions.contains(&UseQuickCount) {
        issue.actions.retain(|action| *action != UseQuickCount);
        issue.advice = match issue.kind {
            Kind::Memory => "Use a server with more memory. Show the Step's Log has details.",
            Kind::Containers => {
                "Show Log has its words. The server's administrator can tell what to change."
            }
            _ => "Show Log has more detail.",
        }
        .into();
    }
    issue.advice = issue
        .advice
        .replace(nf_core::RNASEQ.continue_label, pipeline.continue_label);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick::reads::reference::{ConnectionProblem, DownloadFailed, pipeline};
    use std::fs;

    #[test]
    fn task_stderr_names_apptainer_instead_of_gunzip() {
        use crate::quick::reads::pipeline::tests::{approve, project};

        let dir = crate::quick::test_common::tempdir().unwrap();
        let root = dir.path();
        let project = project(root);
        let work = approve(root, &project, &root.join("tools"), |script| script);
        let error = root.join(".command.err");
        fs::write(root.join(".command.log"), "").unwrap();
        fs::write(
            &error,
            "\x1b[91mERROR  : Failed to create container process: Operation not permitted\n\x1b[0m",
        )
        .unwrap();
        let task = Task {
            process: "NFCORE_ATACSEQ:PREPARE_GENOME:GUNZIP_FASTA".into(),
            tag: None,
            state: TaskState::Failed,
            exit: Some(1),
            attempt: 1,
            workdir: Some(root.to_string_lossy().into_owned()),
            retried: false,
            submitted_at: 0,
            ended_at: None,
            realtime_ms: None,
        };
        let progress = Progress {
            tasks: [("task".into(), task)].into(),
            ..Progress::default()
        };
        let failures = classify(&work, &progress, "");
        assert_eq!(failures[0].kind, Kind::Containers);
        assert_eq!(failures[0].step.as_deref(), Some("GUNZIP_FASTA"));
        assert_eq!(
            failures[0].message,
            "Apptainer wouldn't start the pipeline's tools for this account. Failed to create container process: Operation not permitted"
        );
        assert!(failures[0].actions.contains(&ShowStepLog));
        assert_eq!(failures[0].step_log.as_deref(), error.to_str());
    }

    #[test]
    fn reference_failure_explains_the_connection_or_folder_and_uses_the_assays_verb() {
        let temp = crate::quick::test_common::tempdir().unwrap();
        let sources = pipeline::sources(
            temp.path(),
            &sandhill_proto::ReadsSelection {
                organism: sandhill_proto::ReadsOrganism::Human,
                samples: Vec::new(),
                sample_sheet: None,
                reference: None,
            },
        )
        .unwrap();
        let network = anyhow::Error::new(ureq::Error::Io(io::ErrorKind::ConnectionRefused.into()))
            .context(DownloadConnection {
                host: "ftp.ebi.ac.uk".into(),
                file: sources.annotation.name.clone(),
                problem: ConnectionProblem::Refused,
                attempts: 3,
            });
        let issue = reference(&nf_core::ATACSEQ, &sources, &network);
        assert_eq!(issue.kind, Kind::Reference);
        assert_eq!(
            issue.message,
            "Sandhill couldn't connect to ftp.ebi.ac.uk after 3 tries while downloading gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz. The connection was refused. The problem could be with the site or the server's network."
        );
        assert_eq!(
            issue.file.as_deref(),
            Some(sources.annotation.name.as_str())
        );
        assert_eq!(
            issue.actions,
            vec![DownloadAndSend, ChangeReferenceFolder, Continue]
        );
        assert_eq!(
            issue.advice,
            format!(
                "Download on This Mac and Send brings the missing files from this Mac (974 MB). Or ask whoever runs the server to allow connections to ftp.ebi.ac.uk, or put the files (gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz, GRCh38.primary_assembly.genome.fa.gz) in {} yourself: Sandhill reuses files whose sizes and checksums match. Then select Continue Finding Peaks.",
                sources.release.join("sources").display(),
            )
        );
        let issue = reference(&nf_core::RNASEQ, &sources, &network);
        assert!(issue.advice.ends_with("Then select Continue Counting."));

        let disk = io::Error::from(io::ErrorKind::StorageFull).into();
        let issue = reference(&nf_core::RNASEQ, &sources, &disk);
        assert_eq!(
            issue.advice,
            "Check that the folder is there, that you can write to it and that it has room, then select Continue Counting."
        );
        assert_eq!(issue.actions, vec![ChangeReferenceFolder, Continue]);
        // Not a download: preparing ATAC-seq's own files, for one.
        let other = anyhow::anyhow!("The reference genome has no bases MACS3 can use.");
        let issue = reference(&nf_core::ATACSEQ, &sources, &other);
        assert_eq!(
            issue.advice,
            "Show Log has details. Once you have fixed the problem, select Continue Finding Peaks."
        );
        assert_eq!(issue.actions, vec![ChangeReferenceFolder, Continue]);
    }

    #[test]
    fn a_broken_or_damaged_download_offers_this_mac_but_a_folder_problem_never_does() {
        let temp = crate::quick::test_common::tempdir().unwrap();
        let sources = pipeline::sources(
            temp.path(),
            &sandhill_proto::ReadsSelection {
                organism: sandhill_proto::ReadsOrganism::Human,
                samples: Vec::new(),
                sample_sheet: None,
                reference: None,
            },
        )
        .unwrap();
        let failed = |cause: anyhow::Error| {
            cause.context(DownloadFailed {
                file: sources.genome.name.clone(),
                provider: "GENCODE",
            })
        };
        let folder = sources.release.join("sources");

        // What arrived failed its checksum, or the connection ended early.
        for cause in [
            anyhow::anyhow!(
                "The download for GRCh38.primary_assembly.genome.fa.gz doesn't match Sandhill's pinned checksum. Sandhill discarded it."
            ),
            io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "The connection ended before the reference file arrived.",
            )
            .into(),
        ] {
            let issue = reference(&nf_core::ATACSEQ, &sources, &failed(cause));
            assert_eq!(
                issue.actions,
                vec![DownloadAndSend, ChangeReferenceFolder, Continue]
            );
            assert_eq!(issue.file.as_deref(), Some(sources.genome.name.as_str()));
            assert!(issue.message.starts_with(&format!(
                "The reference couldn't be prepared in {}. Couldn't download GRCh38.primary_assembly.genome.fa.gz from GENCODE: ",
                sources.release.display()
            )));
            assert_eq!(
                issue.advice,
                format!(
                    "Download on This Mac and Send brings the missing files from this Mac (974 MB). Or put the files (gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz, GRCh38.primary_assembly.genome.fa.gz) in {} yourself: Sandhill reuses files whose sizes and checksums match. Then select Continue Finding Peaks.",
                    folder.display(),
                )
            );
        }

        // The GTF arrived before the genome failed: only the genome is
        // left, as the review on This Mac will say.
        fs::create_dir_all(&folder).unwrap();
        fs::File::create(folder.join(&sources.annotation.name))
            .unwrap()
            .set_len(sources.annotation.bytes)
            .unwrap();
        let broke = failed(io::Error::from(io::ErrorKind::ConnectionReset).into());
        let issue = reference(&nf_core::RNASEQ, &sources, &broke);
        assert!(
            issue.advice.starts_with(
                "Download on This Mac and Send brings the missing files from this Mac (846 MB). Or put the files (GRCh38.primary_assembly.genome.fa.gz) in "
            ),
            "{}",
            issue.advice
        );

        // Writing the download into a full or locked folder: sending would
        // fail the same way.
        for kind in [io::ErrorKind::StorageFull, io::ErrorKind::PermissionDenied] {
            let issue = reference(
                &nf_core::ATACSEQ,
                &sources,
                &failed(io::Error::from(kind).into()),
            );
            assert_eq!(issue.actions, vec![ChangeReferenceFolder, Continue]);
            assert!(issue.advice.starts_with("Check that the folder is there"));
        }
    }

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
            disk(&nf_core::RNASEQ, Path::new("/scratch/work"), 20_000_000_000).message,
            "Stopped: the disk with the work folder has 20 GB left."
        );
    }

    #[test]
    fn fq_lints_own_words_name_the_file_and_the_reason() {
        // fq 0.12.0's words, as it wrote them on 2026-11-28.
        let io = "Error: I/O error\n\nCaused by:\n    corrupt deflate stream\n";
        assert_eq!(read_fq(io), Some((None, Reason::Truncated)));
        let early = "Error: I/O error\n\nCaused by:\n    unexpected end of file\n";
        assert_eq!(read_fq(early), Some((None, Reason::Truncated)));
        assert_eq!(
            read_fq(
                "KO_2_S8_R1_001.fastq.gz:1:1: [P001] NamesValidator: names mismatch: expected '@x0', got '@r0'"
            ),
            Some((Some("KO_2_S8_R1_001.fastq.gz".into()), Reason::PairNames))
        );
        assert_eq!(
            read_fq("Error: r2-src unexpectedly ended"),
            Some((None, Reason::PairLengths))
        );
        assert_eq!(
            read_fq("notfq_R2_001.fastq.gz:1:1: [S003] NameValidator: missing @ prefix"),
            Some((Some("notfq_R2_001.fastq.gz".into()), Reason::NotFastq))
        );
        assert_eq!(
            read_fq(
                "KO_2_S8_R2_001.fastq.gz:4018:1: [S005] ConsistentSeqQualValidator: sequence-quality scores lengths mismatch: expected 50, got 18"
            ),
            Some((Some("KO_2_S8_R2_001.fastq.gz".into()), Reason::Damaged))
        );
        assert_eq!(read_fq("fq-lint start"), None);
    }

    #[test]
    fn the_damaged_file_is_named_in_the_drawn_words() {
        let dir = crate::quick::test_common::tempdir().unwrap();
        let good = dir.path().join("KO_2_S8_R1_001.fastq.gz");
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gz, b"@r0 1\nACGT\n+\nIIII\n").unwrap();
        let bytes = gz.finish().unwrap();
        std::fs::write(&good, &bytes).unwrap();
        let cut = dir.path().join("KO_2_S8_R2_001.fastq.gz");
        std::fs::write(&cut, &bytes[..bytes.len() - 6]).unwrap();
        let sample = SheetSample {
            name: "KO_2".into(),
            paired: true,
            lanes: vec![[
                good.to_string_lossy().into_owned(),
                cut.to_string_lossy().into_owned(),
            ]],
            bytes: 0,
            atac: None,
        };
        // fq names no file for a compressed file that ends early.
        let found = damaged_file(&sample, None, None).unwrap();
        assert_eq!(found, cut.to_string_lossy());
        let issue = damaged(
            "NFCORE_RNASEQ:RNASEQ:FASTQ_QC_TRIM_FILTER_SETSTRANDEDNESS:FQ_LINT",
            "KO_2",
            None,
            Some(&found),
            Some(Reason::Truncated),
        );
        assert_eq!(
            issue.message,
            "KO_2_S8_R2_001.fastq.gz ends in the middle of a read. It was probably not copied completely."
        );
        assert_eq!(
            issue.advice,
            "Copy it again and check it against the facility's checksum, then Continue Counting: finished steps are reused. Or leave KO_2 out."
        );
        assert_eq!(issue.file.as_deref(), Some(found.as_str()));
        // A file fq names is found by its name; a merged lane by its read.
        assert_eq!(
            damaged_file(&sample, None, Some("KO_2_S8_R1_001.fastq.gz")).as_deref(),
            Some(good.to_string_lossy().as_ref())
        );
        assert_eq!(
            damaged_file(&sample, None, Some("KO_2_1.merged.fastq.gz")),
            None,
            "read 1 is whole"
        );
        assert_eq!(
            damaged_file(&sample, None, Some("KO_2_2.merged.fastq.gz")).as_deref(),
            Some(cut.to_string_lossy().as_ref())
        );
        // Without a file, the sample is named.
        assert_eq!(
            damaged("FQ_LINT", "KO_2", None, None, Some(Reason::Truncated)).message,
            "One of KO_2's files ends in the middle of a read. It was probably not copied completely."
        );
        assert_eq!(
            damaged("FQ_LINT", "KO_2", None, None, Some(Reason::PairNames)).message,
            "KO_2's read 1 and read 2 have different read names, so they aren't a pair."
        );
    }

    #[test]
    fn an_image_that_couldnt_be_fetched_is_named_with_its_tool() {
        // Nextflow 26.10.7's words when a pull fails before a step.
        let log = "executor >  local (12)\nERROR ~ Error executing process > 'NFCORE_RNASEQ:RNASEQ:QUALIMAP_RNASEQ (WT_1)'\n\nCaused by:\n  Failed to pull singularity image\n    command: apptainer pull  --name depot.galaxyproject.org-singularity-qualimap-2.3--hdfd78af_0.img.pulling.1764320000000 https://depot.galaxyproject.org/singularity/qualimap:2.3--hdfd78af_0 > /dev/null\n    status : 143\n    hint   : Try and increase apptainer.pullTimeout in the config (current is \"20m\")\n    message:\n      INFO:    Downloading network image\n";
        let issue = pull_failure(log).unwrap();
        assert_eq!(issue.kind, Kind::Network);
        assert_eq!(issue.tool.as_deref(), Some("Qualimap"));
        assert_eq!(issue.step.as_deref(), Some("QUALIMAP_RNASEQ"));
        assert_eq!(
            issue.image.as_deref(),
            Some("https://depot.galaxyproject.org/singularity/qualimap:2.3--hdfd78af_0")
        );
        assert_eq!(issue.reason, Some(Reason::RegistryTimeout));
        assert_eq!(
            issue.message,
            "This server couldn't fetch the image for Qualimap: the registry stopped answering."
        );
        let refused = log.replace("status : 143", "status : 255").replace(
            "INFO:    Downloading network image",
            "FATAL:   Unable to handle docker://x: manifest unknown",
        );
        assert_eq!(
            pull_failure(&refused).unwrap().reason,
            Some(Reason::RegistryRefused)
        );
        assert!(pull_failure("ERROR ~ Error executing process > 'X'").is_none());
        // Docker pulls when the step starts; its words are in the step's log.
        let docker = docker_pull(
            "NFCORE_RNASEQ:RNASEQ:QUALIMAP_RNASEQ",
            "Unable to find image 'quay.io/biocontainers/qualimap:2.3--hdfd78af_0' locally\ndocker: Error response from daemon: Get \"https://quay.io/v2/\": net/http: request canceled while waiting for connection (Client.Timeout exceeded while awaiting headers).\n",
        )
        .unwrap();
        assert_eq!(
            docker.image.as_deref(),
            Some("quay.io/biocontainers/qualimap:2.3--hdfd78af_0")
        );
        assert_eq!(docker.reason, Some(Reason::RegistryTimeout));
    }

    #[test]
    fn githubs_hourly_limit_is_a_fetch_to_try_again() {
        let log = "Pulling nf-core/rnaseq:f24c6c0e ...\nWARN: Cannot read project manifest -- Cause: API rate limit exceeded -- Provide your GitHub user name and password to get a higher rate limit\n";
        assert_eq!(network().kind, Kind::Network);
        assert!(NETWORK_WORDS.iter().any(|w| log.contains(w)));
    }
}
