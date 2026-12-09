//! The parameters, rows and failures specific to nf-core/chipseq
//! (`docs/design/chip-cut-plan.md`, sections 3, 7 and 8).

use sandhill_proto::{
    AtacReview, ChipChoice, PipelineAction, PipelineFailure, PipelineFailureKind,
    PipelineSampleStage as Sample, PipelineSetupStep as Setup, PipelineStudyStep as Study,
};

use super::atac::failure;
use super::state::Step;
use super::{SheetSample, index};
use crate::quick::reads::reference;
use reference::pipeline::Sources;

/// What nf-core/chipseq's sheet checker refuses, and every sample's control
/// in the run: it finds no peaks without one (Q984).
pub(super) fn sheet_problems(samples: &[SheetSample]) -> Vec<String> {
    let mut problems = super::atac::sheet_problems(samples);
    for sample in samples {
        let Some(row) = sample
            .atac
            .as_ref()
            .filter(|row| !row.assignment.is_control())
        else {
            continue;
        };
        match &row.assignment.control {
            None => problems.push(format!(
                "{} has no control: nf-core/chipseq finds no peaks without one. Give it one in Your reads.",
                sample.name
            )),
            Some(control) if !samples.iter().any(|other| other.name == *control) => {
                problems.push(format!(
                    "{}'s control {control} isn't in this run. Tick it in Your reads, or choose another.",
                    sample.name
                ));
            }
            Some(_) => {}
        }
    }
    problems
}

/// nf-core/chipseq's steps on its default route, by the page's rows.
pub(super) fn classify(process: &str) -> Option<Step> {
    let name = process.rsplit(':').next().unwrap_or(process);
    let under = |part: &str| process.split(':').any(|segment| segment == part);
    Some(match name {
        "BWA_INDEX" => Step::Setup(Setup::BuildingBwaIndex),
        _ if under("PREPARE_GENOME") => Step::Setup(Setup::PreparingReference),
        "SAMPLESHEET_CHECK" | "FASTQC" => Step::Sample(Sample::Checking),
        "TRIMGALORE" => Step::Sample(Sample::Trimming),
        "MULTIQC" | "IGV" | "PLOT_MACS3_QC" | "PLOT_HOMER_ANNOTATEPEAKS" => {
            Step::Study(Study::MakingReport)
        }
        "DESEQ2_QC" => Step::Study(Study::ComparingSamples),
        _ if under("BED_CONSENSUS_QUANTIFY_QC_BEDTOOLS_FEATURECOUNTS_DESEQ2") => {
            Step::Study(Study::ConsensusRegions)
        }
        _ if under("FASTQ_ALIGN_BWA") || name == "BWA_MEM" => Step::Sample(Sample::Aligning),
        "PICARD_MERGESAMFILES" => Step::Sample(Sample::Filtering),
        _ if under("BAM_MARKDUPLICATES_PICARD") || under("BAM_FILTER_BAMTOOLS") => {
            Step::Sample(Sample::Filtering)
        }
        "MACS3_CALLPEAK" | "HOMER_ANNOTATEPEAKS" | "FRIP_SCORE" | "MULTIQC_CUSTOM_PEAKS" => {
            Step::Sample(Sample::FindingPeaks)
        }
        "PICARD_COLLECTMULTIPLEMETRICS"
        | "PRESEQ_LCEXTRAP"
        | "PHANTOMPEAKQUALTOOLS"
        | "MULTIQC_CUSTOM_PHANTOMPEAKQUALTOOLS"
        | "DEEPTOOLS_PLOTFINGERPRINT"
        | "DEEPTOOLS_COMPUTEMATRIX"
        | "DEEPTOOLS_PLOTPROFILE"
        | "DEEPTOOLS_PLOTHEATMAP" => Step::Sample(Sample::MeasuringQuality),
        _ if under("BAM_BEDGRAPH_BIGWIG_BEDTOOLS_UCSC") => Step::Sample(Sample::MeasuringQuality),
        _ => return None,
    })
}

/// The review's part for ChIP-seq: ATAC-seq's, with the choices, no
/// mitochondrial setting and no gene starts.
pub(super) fn review(
    sources: Option<&Sources>,
    samples: &[SheetSample],
    read_length: Option<u32>,
    chip: ChipChoice,
) -> AtacReview {
    let mut review =
        super::atac::review_for(&super::nf_core::CHIPSEQ, sources, samples, read_length);
    review.reference_files = sources.map(reference::atac::chip_files).unwrap_or_default();
    review.mito_name = None;
    review
        .warnings
        .retain(|warning| !warning.starts_with("Single-end reads can find peaks"));
    review
        .warnings
        .retain(|warning| !warning.starts_with("nf-core writes consensus counts"));
    // ATAC-seq's 45-base line: ChIP-seq's Read quality has its own note on
    // reads under ENCODE's 50 bases, and the approved review has none.
    review
        .warnings
        .retain(|warning| !warning.starts_with("The shortest read checked is"));
    if samples
        .iter()
        .filter(|sample| {
            sample
                .atac
                .as_ref()
                .is_some_and(|row| !row.assignment.is_control())
        })
        .count()
        == 1
    {
        review.warnings.push("nf-core merges and counts the peaks only when two or more samples have peaks. With one sample you can see its peaks and Read quality.".into());
    }
    review.chip = Some(chip);
    review
}

/// On 14 cores, 1,000 seconds for each GB of compressed single-end reads
/// and 1,800 for paired-end, at least half an hour, plus the BWA index
/// once (Juanjose, 2026-12-09, Q1169). Measured on 16 cores without
/// deepTools' profiles: GM12878's H3K27me3, 2.8 GB single-end, 41 min;
/// LNCaP's androgen receptor, 25.3 GB paired-end, 11 h 22 min, the server
/// shared for part of it. BWA runs one sample at a time, and paired reads
/// add the orphan filter and a heavier cross-correlation.
pub(super) fn estimate(bytes: super::plan::ReadBytes, cores: u32, building: bool) -> u64 {
    bytes
        .single
        .saturating_mul(1000)
        .saturating_add(bytes.paired.saturating_mul(1800))
        .div_ceil(1_000_000_000)
        .saturating_mul(14)
        .div_ceil(u64::from(cores.max(1)))
        .max(1800)
        + if building {
            index::BWA_BUILD_SECONDS
        } else {
            0
        }
}

#[cfg(test)]
mod estimate_tests {
    use super::super::plan::ReadBytes;
    use super::estimate;

    /// The two measured runs, on the lab server's 16 cores, within a tenth.
    #[test]
    fn the_estimate_follows_the_measured_runs() {
        let near = |seconds: u64, measured: u64| seconds.abs_diff(measured) * 10 <= measured;
        let gm12878 = ReadBytes {
            single: 2_822_000_000,
            paired: 0,
        };
        assert!(near(estimate(gm12878, 16, false), 41 * 60));
        let lncap = ReadBytes {
            single: 0,
            paired: 25_300_000_000,
        };
        assert!(near(estimate(lncap, 16, false), 11 * 3600 + 22 * 60));
        // Building the shared BWA index adds its own time once.
        assert!(estimate(gm12878, 16, true) > estimate(gm12878, 16, false));
    }
}

/// MACS3 couldn't work out a weak single-end sample's fragment length.
pub(super) fn fragment_length(sample: &str) -> PipelineFailure {
    failure(
        PipelineFailureKind::FragmentLength,
        Some(sample),
        format!(
            "MACS3 couldn't find enough clear peaks in {sample} to measure its fragment length. Its antibody may have pulled down little."
        ),
        &format!(
            "Continue with {} Bases tells MACS3 that this sample's fragments are {} bases long, nf-core's length for its tracks, and finds its peaks again; the other samples and the finished steps are kept. Or leave the sample out.",
            super::files::FIXED_FRAGMENT,
            super::files::FIXED_FRAGMENT
        ),
        &[
            PipelineAction::ContinueWithFragmentLength,
            PipelineAction::LeaveOut,
            PipelineAction::ShowStepLog,
        ],
    )
}

/// No peaks were found in a sample against its control.
pub(super) fn no_peaks(sample: &str, control: Option<&str>) -> PipelineFailure {
    let against = control.map_or_else(String::new, |c| format!(" against its control, {c}"));
    failure(
        PipelineFailureKind::NoPeaks,
        Some(sample),
        format!(
            "No peaks were found in {sample}{against}. Its antibody may have pulled down little."
        ),
        "Look at Read quality or leave this sample out and Continue Finding Peaks.",
        &[PipelineAction::LeaveOut, PipelineAction::ShowLog],
    )
}

/// No read of a sample was left after aligning: too short for BWA.
pub(super) fn no_reads_aligned(sample: &str, length: Option<u32>) -> PipelineFailure {
    let why = length.map_or_else(
        || format!(", and BWA can't place reads shorter than about {} bases", crate::quick::reads::chip_samples::SHORTEST_READ),
        |n| {
            format!(
                ": its reads are {n} bases long, and BWA can't place reads shorter than about {} bases",
                crate::quick::reads::chip_samples::SHORTEST_READ
            )
        },
    );
    failure(
        PipelineFailureKind::NoReadsAligned,
        Some(sample),
        format!("No reads of {sample} were left after aligning{why}."),
        "Leave this sample out and Continue Finding Peaks.",
        &[PipelineAction::LeaveOut, PipelineAction::ShowStepLog],
    )
}

/// MACS3's log says it couldn't build its model.
pub(super) fn model_failed(log: &str) -> bool {
    log.contains("paired peaks at + and - strand to build the model")
        || log.contains("Too few paired peaks")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_route_step_has_its_row() {
        for (process, step) in [
            (
                "NFCORE_CHIPSEQ:PREPARE_GENOME:BWA_INDEX",
                Step::Setup(Setup::BuildingBwaIndex),
            ),
            (
                "NFCORE_CHIPSEQ:PREPARE_GENOME:GENOME_BLACKLIST_REGIONS",
                Step::Setup(Setup::PreparingReference),
            ),
            (
                "NFCORE_CHIPSEQ:CHIPSEQ:FASTQ_FASTQC_UMITOOLS_TRIMGALORE:TRIMGALORE",
                Step::Sample(Sample::Trimming),
            ),
            (
                "NFCORE_CHIPSEQ:CHIPSEQ:FASTQ_ALIGN_BWA:BWA_MEM",
                Step::Sample(Sample::Aligning),
            ),
            (
                "NFCORE_CHIPSEQ:CHIPSEQ:FASTQ_ALIGN_BWA:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_SORT",
                Step::Sample(Sample::Aligning),
            ),
            (
                "NFCORE_CHIPSEQ:CHIPSEQ:BAM_FILTER_BAMTOOLS:BAMTOOLS_FILTER",
                Step::Sample(Sample::Filtering),
            ),
            (
                "NFCORE_CHIPSEQ:CHIPSEQ:PHANTOMPEAKQUALTOOLS",
                Step::Sample(Sample::MeasuringQuality),
            ),
            (
                "NFCORE_CHIPSEQ:CHIPSEQ:BAM_PEAKS_CALL_QC_ANNOTATE_MACS3_HOMER:MACS3_CALLPEAK",
                Step::Sample(Sample::FindingPeaks),
            ),
            (
                "NFCORE_CHIPSEQ:CHIPSEQ:BAM_PEAKS_CALL_QC_ANNOTATE_MACS3_HOMER:PLOT_MACS3_QC",
                Step::Study(Study::MakingReport),
            ),
            (
                "NFCORE_CHIPSEQ:CHIPSEQ:BED_CONSENSUS_QUANTIFY_QC_BEDTOOLS_FEATURECOUNTS_DESEQ2:SUBREAD_FEATURECOUNTS",
                Step::Study(Study::ConsensusRegions),
            ),
            (
                "NFCORE_CHIPSEQ:CHIPSEQ:BED_CONSENSUS_QUANTIFY_QC_BEDTOOLS_FEATURECOUNTS_DESEQ2:DESEQ2_QC",
                Step::Study(Study::ComparingSamples),
            ),
            (
                "NFCORE_CHIPSEQ:CHIPSEQ:MULTIQC",
                Step::Study(Study::MakingReport),
            ),
        ] {
            assert_eq!(classify(process), Some(step), "{process}");
        }
    }

    #[test]
    fn macs3s_model_failure_is_read_from_its_log() {
        assert!(model_failed(
            "WARNING @ ... MACS3 needs at least 100 paired peaks at + and - strand to build the model, but can only find 0!"
        ));
        assert!(!model_failed("MACS3 finished"));
    }
}
