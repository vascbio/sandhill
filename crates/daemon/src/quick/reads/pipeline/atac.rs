//! The parameters, rows and failures specific to nf-core/atacseq.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    AtacReview, PipelineAction, PipelineBwaIndex, PipelineFailure, PipelineFailureKind,
    PipelineSampleStage as Sample, PipelineSetupStep as Setup, PipelineStarIndexState,
    PipelineStudyStep as Study,
};

use super::nf_core::ATACSEQ;
use super::state::Step;
use super::{SheetSample, Work, index};
use crate::quick::reads::{Sample as ReadsSample, check, reference};
use reference::pipeline::Sources;

pub(super) fn sheet_problems(samples: &[SheetSample]) -> Vec<String> {
    let mut problems = Vec::new();
    for sample in samples {
        for file in sample
            .lanes
            .iter()
            .flatten()
            .filter(|file| !file.is_empty())
        {
            if file.contains(char::is_whitespace) || file.contains([',', '"']) {
                problems.push(format!("nf-core can't read {}'s file path {file}. Remove spaces, commas or quotes from the path.", sample.name));
            } else if !file.ends_with(".fastq.gz") && !file.ends_with(".fq.gz") {
                problems.push(format!(
                    "{}'s file {file} needs to end in .fastq.gz or .fq.gz.",
                    sample.name
                ));
            } else if Path::new(file)
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.starts_with(['.', '-'])
                        || name.contains([
                            '\'', '`', '$', '\\', ';', '&', '|', '<', '>', '*', '?', '[', ']', '(',
                            ')', '{', '}', '!',
                        ])
                })
            {
                problems.push(format!("The file name for {} contains characters nf-core's trimming command cannot use. Rename {file}.", sample.name));
            }
        }
    }
    problems
}

fn sample_lanes(sample: &SheetSample) -> ReadsSample {
    ReadsSample {
        name: sample.name.clone(),
        lanes: sample
            .lanes
            .iter()
            .map(|lane| {
                lane.iter()
                    .filter(|path| !path.is_empty())
                    .cloned()
                    .collect()
            })
            .collect(),
        sample_name: None,
        kit: None,
        expected_cells: None,
    }
}

pub(super) fn read_length(samples: &[SheetSample]) -> Result<u32> {
    let mut length = None;
    for sample in samples {
        let mut row = sample_lanes(sample);
        for lane in std::mem::take(&mut row.lanes) {
            row.lanes = vec![lane];
            let pairs = check::read_pairs(
                Path::new(""),
                &row,
                &HashMap::new(),
                1,
                &|| Ok(()),
                |r1, r2| {
                    for record in std::iter::once(r1).chain(r2) {
                        let n = u32::try_from(record.bases().len())?;
                        length = Some(length.map_or(n, |old: u32| old.min(n)));
                    }
                    Ok(())
                },
            )
            .map_err(|error| check_error(&row.name, error))?;
            ensure!(pairs == 1, "{} has an empty FASTQ file.", row.name);
        }
    }
    length.context("Choose FASTQ files with reads in them.")
}

fn check_error(sample: &str, error: anyhow::Error) -> anyhow::Error {
    if let Some(read) = error.downcast_ref::<crate::quick::reads::failure::Reported>() {
        let mut issue = failure(
            PipelineFailureKind::DamagedFastq,
            Some(sample),
            read.0.message.clone(),
            "Replace the FASTQ file and Continue Finding Peaks, or leave the sample out.",
            &[
                PipelineAction::ReplaceFastq,
                PipelineAction::Continue,
                PipelineAction::LeaveOut,
            ],
        );
        issue.file = read.0.file.clone();
        super::run::Reported(issue).into()
    } else {
        error
    }
}

pub(super) fn verify_checksums(work: &Work, stop: &dyn Fn() -> Result<()>) -> Result<()> {
    let samples = work.active_samples();
    let paths = samples
        .iter()
        .flat_map(|sample| sample.lanes.iter().flatten())
        .filter(|path| !path.is_empty())
        .map(|path| (path.as_str(), path.as_str()))
        .collect();
    let mut checksums = check::Checksums::read(check::checksum_lists(&paths), &paths);
    for sample in &samples {
        checksums
            .verify(Path::new(""), &sample_lanes(sample), &paths, stop)
            .map_err(|error| check_error(&sample.name, error))?;
    }
    Ok(())
}

pub(super) fn review(
    sources: Option<&Sources>,
    samples: &[SheetSample],
    read_length: Option<u32>,
) -> AtacReview {
    review_for(&ATACSEQ, sources, samples, read_length)
}

/// The peaks pipelines' shared review: the read length, the groups, the
/// kept BWA index and the reference files.
pub(super) fn review_for(
    pipeline: &'static super::nf_core::Pipeline,
    sources: Option<&Sources>,
    samples: &[SheetSample],
    read_length: Option<u32>,
) -> AtacReview {
    let mut warnings = Vec::new();
    if let Some(n) = read_length.filter(|n| *n < 45) {
        warnings.push(format!(
            "The shortest read checked is {n} bases. ENCODE recommends at least 45."
        ));
    }
    let mut counts = BTreeMap::new();
    for row in samples
        .iter()
        .filter_map(|sample| sample.atac.as_ref())
        .filter(|row| !row.assignment.is_control())
    {
        *counts.entry(&row.assignment.group).or_insert(0) += 1;
    }
    for (group, _) in counts.into_iter().filter(|(_, count)| *count == 1) {
        warnings.push(format!("Group {group} has one replicate. It can run, but Find changed regions needs replicate groups."));
    }
    if samples.len() == 1 {
        warnings.push("nf-core writes consensus counts only when at least two samples have peaks. With one sample you can see its peaks and Read quality.".into());
    }
    if samples.iter().any(|sample| !sample.paired) {
        warnings.push(
            "Single-end reads can find peaks. Fragment-size checks need both ends of a fragment."
                .into(),
        );
    }
    let bwa_index = sources.map_or_else(
        || PipelineBwaIndex {
            state: PipelineStarIndexState::BuiltByThisRun,
            folder: String::new(),
            version: pipeline.index_version().into(),
            bytes: None,
            built_on: None,
            built_by: None,
            build_bytes: pipeline.index.build_bytes,
            build_seconds: pipeline.index.build_seconds,
            builder: None,
            builder_started_at: None,
        },
        |sources| {
            index::status_for(
                pipeline,
                &sources.release,
                &sources.genome,
                &sources.annotation,
            )
        },
    );
    AtacReview {
        samples: samples
            .iter()
            .filter_map(|sample| sample.atac.clone())
            .collect(),
        bwa_index,
        reference_files: sources.map(reference::atac::files).unwrap_or_default(),
        read_length,
        macs_gsize: sources.and_then(|sources| {
            reference::atac::effective_size(sources, read_length.unwrap_or(50))
        }),
        mito_name: sources.and_then(reference::atac::mito),
        warnings,
        chip: None,
    }
}

/// On 14 cores, 950 seconds for each GB of compressed reads, at least an
/// hour, plus the BWA index once (Juanjose, 2026-12-13, Q1281,
/// `docs/design/performance-plan.md`, phase 4). Measured on the lab server
/// with ENCODE's GM12878 and K562, 18.6 GB paired-end, the index built by
/// each run: 2 h 56 min on 30 cores, and 4 h 40 min on 16 before the
/// gene-body matrix was left out. The first estimate, half an hour for each
/// GB, said 9.6 hours for the second. Past 30 cores nothing has been
/// measured and memory is what limits a run, so more cores than that don't
/// shorten the estimate.
pub(super) fn estimate(bytes: super::plan::ReadBytes, cores: u32, building: bool) -> u64 {
    bytes
        .total()
        .saturating_mul(950)
        .div_ceil(1_000_000_000)
        .saturating_mul(14)
        .div_ceil(u64::from(cores.clamp(1, 30)))
        .max(3600)
        + if building {
            index::BWA_BUILD_SECONDS
        } else {
            0
        }
}

pub(super) fn classify(process: &str) -> Option<Step> {
    let name = process.rsplit(':').next().unwrap_or(process);
    let under = |part: &str| process.split(':').any(|segment| segment == part);
    Some(match name {
        "BWA_INDEX" => Step::Setup(Setup::BuildingBwaIndex),
        _ if under("PREPARE_GENOME") => Step::Setup(Setup::PreparingReference),
        "SAMPLESHEET_CHECK" | "FASTQC" => Step::Sample(Sample::Checking),
        "TRIMGALORE" => Step::Sample(Sample::Trimming),
        "MULTIQC"
        | "IGV"
        | "MERGED_LIBRARY_ATAQV_MKARV"
        | "PLOT_MACS3_QC"
        | "PLOT_HOMER_ANNOTATEPEAKS" => Step::Study(Study::MakingReport),
        "DESEQ2_QC" => Step::Study(Study::ComparingSamples),
        _ if under("MERGED_LIBRARY_CONSENSUS_PEAKS")
            || under("MERGED_REPLICATE_CONSENSUS_PEAKS") =>
        {
            Step::Study(Study::ConsensusRegions)
        }
        _ if group_track(process) => Step::Study(Study::GroupTracks),
        _ if under("MERGED_REPLICATE_CALL_ANNOTATE_PEAKS")
            || under("MERGED_REPLICATE_MARKDUPLICATES_PICARD")
            || name == "PICARD_MERGESAMFILES_REPLICATE" =>
        {
            Step::Study(Study::ComparingSamples)
        }
        _ if under("FASTQ_ALIGN_BWA") || name == "BWA_MEM" => Step::Sample(Sample::Aligning),
        "PICARD_MERGESAMFILES_LIBRARY" | "BAMTOOLS_FILTER" | "BAM_REMOVE_ORPHANS" => {
            Step::Sample(Sample::Filtering)
        }
        _ if under("MERGED_LIBRARY_MARKDUPLICATES_PICARD")
            || under("MERGED_LIBRARY_FILTER_BAM") =>
        {
            Step::Sample(Sample::Filtering)
        }
        "MACS3_CALLPEAK" | "HOMER_ANNOTATEPEAKS" | "FRIP_SCORE" | "MULTIQC_CUSTOM_PEAKS" => {
            Step::Sample(Sample::FindingPeaks)
        }
        "MERGED_LIBRARY_ATAQV_ATAQV"
        | "MERGED_LIBRARY_PICARD_COLLECTMULTIPLEMETRICS"
        | "MERGED_LIBRARY_DEEPTOOLS_PLOTFINGERPRINT" => Step::Sample(Sample::MeasuringQuality),
        _ if under("MERGED_LIBRARY_BAM_TO_BIGWIG")
            || under("MERGED_LIBRARY_BIGWIG_PLOT_DEEPTOOLS") =>
        {
            Step::Sample(Sample::MeasuringQuality)
        }
        _ => return None,
    })
}

pub(super) fn group_track(process: &str) -> bool {
    process
        .split(':')
        .any(|part| part == "MERGED_REPLICATE_BAM_TO_BIGWIG")
}

pub(super) fn failure(
    kind: PipelineFailureKind,
    sample: Option<&str>,
    message: String,
    advice: &str,
    actions: &[PipelineAction],
) -> PipelineFailure {
    PipelineFailure {
        kind,
        sample: sample.map(str::to_owned),
        step: None,
        tool: None,
        message,
        advice: advice.into(),
        actions: actions.to_vec(),
        step_log: None,
        file: None,
        reason: None,
        image: None,
    }
}

pub(super) fn no_peaks(sample: &str) -> PipelineFailure {
    failure(
        PipelineFailureKind::NoPeaks,
        Some(sample),
        format!("No open places were found in {sample}. Its reads may be mostly background."),
        "Look at Read quality or leave this sample out and Continue Finding Peaks.",
        &[PipelineAction::LeaveOut, PipelineAction::ShowLog],
    )
}

pub(super) fn too_few_reads(sample: &str) -> PipelineFailure {
    failure(
        PipelineFailureKind::TooFewReads,
        Some(sample),
        format!(
            "{sample} had fewer than 10,000 reads or read pairs left after trimming. nf-core left it out."
        ),
        "Replace its reads or leave this sample out and Continue Finding Peaks.",
        &[
            PipelineAction::ReplaceFastq,
            PipelineAction::LeaveOut,
            PipelineAction::Continue,
        ],
    )
}

#[cfg(test)]
mod estimate_tests {
    use super::super::plan::ReadBytes;
    use super::estimate;

    /// The two measured runs of ENCODE's GM12878 and K562 on the lab
    /// server, each building the index, within a tenth.
    #[test]
    fn the_estimate_follows_the_measured_runs() {
        let near = |seconds: u64, measured: u64| seconds.abs_diff(measured) * 10 <= measured;
        let encode = ReadBytes {
            single: 0,
            paired: 18_600_000_000,
        };
        assert!(near(estimate(encode, 30, true), 2 * 3600 + 56 * 60));
        assert!(near(estimate(encode, 16, true), 4 * 3600 + 40 * 60));
        // More cores than were measured promise nothing more.
        assert_eq!(estimate(encode, 64, false), estimate(encode, 30, false));
        assert!(estimate(encode, 30, true) > estimate(encode, 30, false));
        // A small study still says an hour.
        let small = ReadBytes {
            single: 0,
            paired: 1_000_000,
        };
        assert_eq!(estimate(small, 30, false), 3600);
    }
}
