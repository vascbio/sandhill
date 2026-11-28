//! Put the next step beside a short reason. Keep the original tool output in
//! Jobs and in the sample logs.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use sandhill_proto::{
    ReadsAction::*, ReadsFailure, ReadsFailureKind as Kind, ReadsOrganism, ReadsStage,
};

pub(super) fn issue(
    kind: Kind,
    sample: Option<&str>,
    file: Option<&str>,
    message: impl Into<String>,
    advice: impl Into<String>,
    actions: &[sandhill_proto::ReadsAction],
) -> ReadsFailure {
    ReadsFailure {
        kind,
        sample: sample.map(str::to_owned),
        file: file.map(str::to_owned),
        message: message.into(),
        advice: advice.into(),
        actions: actions.to_vec(),
    }
}

#[derive(Debug)]
pub(super) struct Reported(pub(super) ReadsFailure);

impl std::fmt::Display for Reported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.message)
    }
}

impl std::error::Error for Reported {}

#[derive(Debug, thiserror::Error)]
#[error("{completed} of {total} samples counted.")]
pub(super) struct Partial {
    pub(super) completed: usize,
    pub(super) total: usize,
}

pub(super) fn log_tail(path: &Path) -> String {
    let read = || -> std::io::Result<String> {
        let mut f = File::open(path)?;
        let length = f.metadata()?.len();
        f.seek(SeekFrom::Start(length.saturating_sub(32 * 1024)))?;
        let mut raw = Vec::new();
        f.take(32 * 1024).read_to_end(&mut raw)?;
        Ok(String::from_utf8_lossy(&raw).into_owned())
    };
    read().unwrap_or_default()
}

pub(super) fn damaged(sample: &str, file: &str) -> ReadsFailure {
    let name = Path::new(file)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(file);
    issue(
        Kind::DamagedFastq,
        Some(sample),
        Some(file),
        format!(
            "{name} ends in the middle of a read or is damaged. It may not have been copied completely."
        ),
        "Check the file against the facility's checksum and copy it again. Then continue counting, or leave this sample out.",
        &[ReplaceFastq, Continue, LeaveOut],
    )
}

pub(super) fn pair(sample: &str, file: Option<&str>, different_lengths: bool) -> ReadsFailure {
    let problem = if different_lengths {
        "two files have different numbers of reads"
    } else {
        "read 1 and read 2 have different read names"
    };
    issue(
        Kind::PairMismatch,
        Some(sample),
        file,
        format!("{sample}'s {problem}, so they aren't a pair."),
        "Choose the right files in Your reads.",
        &[ChooseFiles, LeaveOut],
    )
}

pub(super) fn missing_input(sample: &str, file: Option<&str>) -> ReadsFailure {
    issue(
        Kind::MissingFastq,
        Some(sample),
        file,
        format!("A FASTQ file for {sample} couldn't be opened."),
        "Put the file back, or choose it again in Your reads.",
        &[ChooseFiles, Continue, LeaveOut],
    )
}

pub(super) fn not_fastq(sample: &str, file: &str) -> ReadsFailure {
    let name = Path::new(file)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(file);
    issue(
        Kind::NotFastq,
        Some(sample),
        Some(file),
        format!("{name} doesn't contain FASTQ reads."),
        "Choose the FASTQ file from the sequencer.",
        &[ChooseFiles, LeaveOut],
    )
}

pub(super) fn low_mapping(
    sample: &str,
    percent: f64,
    reference: &sandhill_proto::ReadsReferenceUsed,
) -> ReadsFailure {
    let question = match reference.organism {
        ReadsOrganism::Human => "Is this mouse?",
        ReadsOrganism::Mouse => "Is this human?",
        ReadsOrganism::Other => "Is this the right organism and assembly?",
    };
    issue(
        Kind::LowMapping,
        Some(sample),
        None,
        format!(
            "Only {percent:.0}% of sample {sample}'s reads match the {} reference. {question}",
            reference.organism_name()
        ),
        "Check the organism in Your reads, leave this sample out, or go on with the selected reference.",
        &[ChangeOrganism, LeaveOut, GoOn],
    )
}

pub(super) fn reference_input(reason: &str) -> ReadsFailure {
    issue(
        Kind::ReferenceInput,
        None,
        None,
        reason,
        "Check the reference files in Your reads and choose files from the same assembly and release.",
        &[ChooseFiles, ChangeOrganism],
    )
}

pub(super) fn library_type(sample: &str, library: &str, usual: &str) -> ReadsFailure {
    issue(
        Kind::LibraryType,
        Some(sample),
        None,
        format!("{sample} is {library}. The other samples are mostly {usual}."),
        "Check the sample's files and how the libraries were made, leave this sample out, or go on.",
        &[ChooseFiles, LeaveOut, GoOn],
    )
}

pub(super) fn mixed_libraries(sample: &str, library: &str) -> ReadsFailure {
    issue(
        Kind::LibraryType,
        Some(sample),
        None,
        format!("{sample} is {library}. This study has more than one library type."),
        "Check the sample's files and how the libraries were made, leave this sample out, or go on.",
        &[ChooseFiles, LeaveOut, GoOn],
    )
}

pub(super) fn missing_tool(tool: &str) -> ReadsFailure {
    issue(
        Kind::MissingTool,
        None,
        None,
        format!("{tool} isn't where Sandhill installed it, or couldn't start."),
        "Check and repair sandhill-rnaseq, then continue counting.",
        &[RepairTools, Continue],
    )
}

pub(super) fn disk(sample: Option<&str>, free: Option<u64>, need: Option<u64>) -> ReadsFailure {
    let mut message = "The disk holding the analysis is full.".to_owned();
    if let (Some(free), Some(need)) = (free, need) {
        message = format!(
            "The disk holding the analysis is full: {} free, the next sample needs about {}.",
            super::plan::size(free),
            super::plan::size(need),
        );
    }
    issue(
        Kind::Disk,
        sample,
        None,
        message,
        "Free up space, then continue counting.",
        &[FreeSpace, Continue],
    )
}

pub(super) fn reference_folder(folder: &str, detail: &str) -> ReadsFailure {
    issue(
        Kind::ReferenceFolder,
        None,
        None,
        format!("Sandhill couldn't prepare the reference in {folder}. {detail}"),
        "Choose a writable reference folder with enough free space and review the count again.",
        &[ChangeReferenceFolder],
    )
}

pub(super) fn memory(
    building: bool,
    sample: Option<&str>,
    total: Option<u64>,
    full: bool,
) -> ReadsFailure {
    let mut message = if building {
        "Salmon ran out of memory while building the index.".to_owned()
    } else if let Some(sample) = sample {
        format!("The device ran out of memory while counting {sample}.")
    } else {
        "The device ran out of memory while counting.".to_owned()
    };
    if building && let Some(total) = total {
        let need = if full { "30 GB" } else { "6 GB" };
        message.push_str(&format!(
            " This device has {}. The build needs about {need}.",
            super::plan::size(total)
        ));
    }
    issue(
        Kind::Memory,
        sample,
        None,
        message,
        if building && full {
            "Use the smaller index or count on another device."
        } else {
            "Count on a device with more memory."
        },
        if building && full {
            &[SmallerIndex, OtherDevice]
        } else {
            &[OtherDevice]
        },
    )
}

pub(super) fn restarted(done: usize, total: usize, restarted: bool) -> ReadsFailure {
    let reason = if restarted && cfg!(target_os = "macos") {
        "Counting stopped when this Mac restarted."
    } else if restarted {
        "Counting stopped when the server restarted."
    } else {
        "Counting stopped unexpectedly."
    };
    issue(
        Kind::Restarted,
        None,
        None,
        format!("{reason} {done} of {total} samples are done."),
        "Continue counting to pick up where it stopped.",
        &[Continue],
    )
}

fn has(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| text.contains(needle))
}

/// The bulk quick count has its own approved wording. The shared checks
/// still return the original messages for the single-cell count.
pub(super) fn bulk_words(mut failure: ReadsFailure) -> ReadsFailure {
    let message = &failure.message;
    let drawn = match failure.kind {
        Kind::DamagedFastq => message
            .strip_suffix(" ends in the middle of a read or is damaged. It may not have been copied completely.")
            .map(|name| format!("{name} ends in the middle of a read. It was probably not copied completely.")),
        Kind::PairMismatch if message.ends_with("'s two files have different numbers of reads, so they aren't a pair.") => {
            failure.sample.as_ref().map(|sample| format!("{sample}’s two files have different numbers of reads, so they aren’t a pair."))
        }
        Kind::MissingTool => message.strip_suffix(" isn't where Sandhill installed it, or couldn't start.")
            .map(|tool| format!("{tool} isn’t where Sandhill installed it.")),
        Kind::Network => message.strip_prefix("This device couldn't reach ").map(|source| {
            let device = if cfg!(target_os = "macos") { "This Mac" } else { "This server" };
            format!("{device} couldn’t reach {source}")
        }),
        Kind::Checksum if failure.sample.is_none() && message == "The reference download was damaged and was thrown away." => {
            Some("The download was damaged on the way and was thrown away.".into())
        }
        Kind::Memory => message.strip_prefix("Salmon ran out of memory while building the index.").map(|detail| {
            let device = if cfg!(target_os = "macos") { "This Mac" } else { "The server" };
            let mut text = format!("{device} ran out of memory while building the index.");
            if let Some((total, need)) = detail.strip_prefix(" This device has ")
                .and_then(|detail| detail.split_once(". The build needs about "))
            {
                text.push_str(&format!(" It has {total}; this needs about {need}"));
            }
            text
        }),
        Kind::Restarted => message.strip_prefix("Counting stopped when this Mac restarted.")
            .map(|detail| format!("Counting stopped when this Mac was shut down.{detail}")),
        _ => None,
    };
    if let Some(message) = drawn {
        failure.message = message;
    }
    failure
}

pub(super) fn reference_space(folder: &Path, disk: &sandhill_proto::ReadsSpace) -> ReadsFailure {
    let mut failure = reference_folder(&folder.to_string_lossy(), &super::plan::disk_problem(disk));
    let device = if cfg!(target_os = "macos") {
        "this Mac"
    } else {
        "this server"
    };
    failure.message = format!(
        "Sandhill can’t write the reference to {} on {device}: {} free; it needs about {}.",
        folder.display(),
        super::plan::size(disk.free_bytes),
        super::plan::size(disk.needed_bytes),
    );
    failure
}

/// For old saved logs and errors without a structured marker. Starts with
/// conditions visible in more than one stage before stage-specific cases.
pub(super) fn classify(
    stage: ReadsStage,
    sample: Option<&str>,
    file: Option<&str>,
    log: &str,
    killed: bool,
) -> ReadsFailure {
    use ReadsStage::*;
    let text = log.to_ascii_lowercase();
    let reference = matches!(
        stage,
        WaitingForReference | DownloadingReference | BuildingIndex
    );
    if stage == DownloadingReference && has(&text, &["checksum", "larger than the pinned file"]) {
        return issue(
            Kind::Checksum,
            None,
            None,
            "The reference download was damaged and was thrown away.",
            "Try the download again.",
            &[TryAgain],
        );
    }
    if !reference
        && has(
            &text,
            &["no space left", "disk quota exceeded", "too little space"],
        )
    {
        return disk(sample, None, None);
    }
    if has(
        &text,
        &[
            "out of memory",
            "std::bad_alloc",
            "cannot allocate memory",
            "memoryerror",
            "signal: 9 (sigkill)",
        ],
    ) || (killed && matches!(stage, BuildingIndex | CountingSamples))
    {
        return memory(stage == BuildingIndex, sample, None, false);
    }
    if has(
        &text,
        &[
            "command not found",
            "no such file or directory",
            "could not load",
            "dyld: library not loaded",
        ],
    ) && let Some(tool) = [
        "Salmon",
        "fastp",
        "MultiQC",
        "Rscript",
        "simpleaf",
        "piscem",
        "alevin-fry",
    ]
    .into_iter()
    .find(|tool| text.contains(&tool.to_ascii_lowercase()))
    {
        return missing_tool(tool);
    }
    if matches!(stage, InstallingTools | DownloadingReference)
        && has(
            &text,
            &[
                "couldn't download",
                "connection",
                "dns",
                "could not resolve",
                "couldn't get",
                "timed out",
                "network",
                "ssl",
                "http",
            ],
        )
    {
        let source = if reference && text.contains("ensembl") {
            "Ensembl (ftp.ensembl.org)"
        } else if reference {
            "GENCODE (ftp.ebi.ac.uk)"
        } else {
            "the download site for the counting tools"
        };
        return issue(
            Kind::Network,
            None,
            None,
            format!("This device couldn't reach {source}."),
            if reference {
                "Check its network connection, or download on this Mac and send the files."
            } else {
                "Check its network connection and try again."
            },
            if reference {
                &[TryAgain, DownloadAndSend]
            } else {
                &[TryAgain]
            },
        );
    }
    if let Some(sample) = sample {
        if has(
            &text,
            &[
                "different numbers of reads",
                "not a pair",
                "paired reads have different",
            ],
        ) {
            return pair(sample, file, true);
        }
        if has(
            &text,
            &[
                "unexpected end",
                "ends early",
                "invalid fastq",
                "incomplete fastq",
                "incomplete read",
                "truncated",
                "crc error",
                "damaged",
            ],
        ) {
            return file.map_or_else(|| issue(
                Kind::DamagedFastq, Some(sample), None,
                format!("A FASTQ file for {sample} ends in the middle of a read or is damaged."),
                "Open the sample log and check the file against the facility's checksum. Copy it again, then continue counting.",
                &[ReplaceFastq, Continue, LeaveOut],
            ), |file| damaged(sample, file));
        }
        if has(&text, &["changed while", "changed during"]) {
            return issue(
                Kind::InputChanged,
                Some(sample),
                file,
                format!("A FASTQ file for {sample} changed while it was being counted."),
                "Wait for the copy to finish, then continue counting.",
                &[Continue],
            );
        }
        if has(&text, &["couldn't be opened", "couldn't be read"]) {
            return missing_input(sample, file);
        }
    }
    match stage {
        AddingUpCounts => issue(
            Kind::RStopped,
            None,
            None,
            "R stopped before this step finished. Nothing already saved was changed.",
            "Run the step again to start R and finish it.",
            &[Run],
        ),
        MakingReport => issue(
            Kind::Multiqc,
            None,
            None,
            "MultiQC stopped before it finished the report. The gene counts are available.",
            "Continue counting to make the report again.",
            &[Continue],
        ),
        _ => issue(
            Kind::Other,
            sample,
            file,
            sample.map_or_else(
                || "Read counting stopped before it finished.".to_owned(),
                |sample| format!("Counting didn't finish for {sample}."),
            ),
            "Open the log to see what stopped, then continue counting.",
            &[Continue],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bulk_failures_take_the_drawn_words_and_leave_shared_checks_alone() {
        let cut = damaged("KO_2", "/reads/KO_2_R2.fastq.gz");
        assert_eq!(
            cut.message,
            "KO_2_R2.fastq.gz ends in the middle of a read or is damaged. It may not have been copied completely."
        );
        assert_eq!(
            bulk_words(cut).message,
            "KO_2_R2.fastq.gz ends in the middle of a read. It was probably not copied completely."
        );
        assert_eq!(
            bulk_words(pair("KO_2", None, true)).message,
            "KO_2’s two files have different numbers of reads, so they aren’t a pair."
        );
        let mismatched_names = pair("KO_2", None, false);
        assert_eq!(bulk_words(mismatched_names.clone()), mismatched_names);
        let salmon = missing_tool("Salmon");
        assert_eq!(
            salmon.message,
            "Salmon isn't where Sandhill installed it, or couldn't start."
        );
        assert_eq!(
            bulk_words(salmon).message,
            "Salmon isn’t where Sandhill installed it."
        );
        let memory = bulk_words(memory(true, None, Some(32_000_000_000), true));
        assert!(memory.message.ends_with(
            "ran out of memory while building the index. It has 32 GB; this needs about 30 GB."
        ));
        assert_eq!(
            disk(Some("next"), Some(2_000_000_000), Some(6_000_000_000)).message,
            "The disk holding the analysis is full: 2 GB free, the next sample needs about 6 GB."
        );
    }

    #[test]
    fn failures_from_the_run_have_reasons_and_recovery_actions() {
        use ReadsStage::*;
        let cases = [
            (
                BuildingIndex,
                None,
                None,
                "bad allocation: std::bad_alloc",
                Kind::Memory,
                OtherDevice,
            ),
            (
                CountingSamples,
                Some("edited"),
                Some("edited_R2.fastq.gz"),
                "gzip: unexpected end of file",
                Kind::DamagedFastq,
                ReplaceFastq,
            ),
            (
                CountingSamples,
                Some("mixed"),
                None,
                "Paired reads have different numbers of reads",
                Kind::PairMismatch,
                ChooseFiles,
            ),
            (
                CountingSamples,
                None,
                None,
                "sed: write error: No space left on device",
                Kind::Disk,
                FreeSpace,
            ),
            (
                CountingSamples,
                None,
                None,
                "bin/salmon: No such file or directory",
                Kind::MissingTool,
                RepairTools,
            ),
            (
                DownloadingReference,
                None,
                None,
                "DNS connection error",
                Kind::Network,
                TryAgain,
            ),
            (
                DownloadingReference,
                None,
                None,
                "doesn't match GENCODE's checksum",
                Kind::Checksum,
                TryAgain,
            ),
            (
                AddingUpCounts,
                None,
                None,
                "R exited before saving",
                Kind::RStopped,
                Run,
            ),
            (
                MakingReport,
                None,
                None,
                "MultiQC: module failed",
                Kind::Multiqc,
                Continue,
            ),
            (
                CountingSamples,
                None,
                None,
                "unrecognized tool error",
                Kind::Other,
                Continue,
            ),
        ];
        for (stage, sample, file, log, kind, action) in cases {
            let issue = classify(stage, sample, file, log, false);
            assert_eq!(issue.kind, kind, "{issue:?}");
            assert!(issue.actions.contains(&action) && !issue.advice.is_empty());
        }
        let full = memory(true, None, Some(32_000_000_000), true);
        assert!(full.actions.contains(&SmallerIndex) && full.message.contains("32 GB"));
        let disk = disk(Some("next"), Some(2_000_000_000), Some(6_000_000_000));
        assert!(disk.message.contains("2 GB") && disk.message.contains("6 GB"));
        assert_eq!(restarted(7, 12, true).actions, [Continue]);
        assert_eq!(
            reference_folder("/scratch", "There is too little space.").actions,
            [ChangeReferenceFolder]
        );
        assert_eq!(not_fastq("s", "s.fastq").kind, Kind::NotFastq);
    }
}
