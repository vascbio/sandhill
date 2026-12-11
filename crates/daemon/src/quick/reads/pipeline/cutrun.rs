//! The sheet, rows, review and failures specific to nf-core/cutandrun
//! (`docs/design/chip-cut-plan.md`, sections 4 to 9; the screens drawn in
//! `docs/design/ui/chip-cut/phase3-drawings.html`, approved on 2026-12-09).
//!
//! What the pinned commit (`4dbdddb2`) does, read in its code: the sheet
//! names each sample's control group, and a control group of one replicate
//! serves every sample that names it, so each IgG is written as a group of
//! its own and each sample gets the IgG Your reads names; every step and
//! file is named `<group>_R<replicate>`, technical replicates (lanes)
//! joined; a sample without a control while others have one silently gets
//! no peaks; Preseq's step may fail without stopping the run.

use std::fmt::Write as _;

use sandhill_proto::{
    AtacReview, AtacSample, ChipChoice, PipelineAction, PipelineFailure, PipelineFailureKind,
    PipelineSampleStage as Sample, PipelineSetupStep as Setup, PipelineStudyStep as Study,
};

use super::atac::failure;
use super::state::Step;
use super::{SheetSample, index};
use crate::quick::reads::reference;
use reference::pipeline::Sources;

/// The steps nf-core lets fail without stopping the run (`error_ignore`):
/// a failure there marks no sample Failed.
pub(super) const IGNORED_STEPS: &[&str] = &["PRESEQ_LCEXTRAP"];

/// nf-core's heat maps of a sample, drawn after its peaks, track and
/// fingerprint: they don't take a done sample back (`Pipeline::after_ends`).
pub(super) const AFTER_ENDS: &[&str] = &[
    "DEEPTOOLS_COMPUTEMATRIX_GENE",
    "DEEPTOOLS_PLOTHEATMAP_GENE",
    "DEEPTOOLS_COMPUTEMATRIX_PEAKS",
    "DEEPTOOLS_PLOTHEATMAP_PEAKS",
];

/// The group a row has in nf-core's sheet: a sample's group, or for a
/// control a group of its own (its group and number, `K562_IgG_1`).
pub(crate) fn nf_group(row: &AtacSample) -> String {
    if row.assignment.is_control() {
        format!("{}_{}", row.pipeline_group, row.pipeline_replicate)
    } else {
        row.pipeline_group.clone()
    }
}

/// The replicate a row has in nf-core's sheet: a control is the only one
/// of its group.
fn nf_replicate(row: &AtacSample) -> u32 {
    if row.assignment.is_control() {
        1
    } else {
        row.pipeline_replicate
    }
}

/// nf-core's name for a sample or control in every step and file:
/// `K562_R1`, `K562_IgG_1_R1`.
pub(crate) fn nf_id(row: &AtacSample) -> String {
    format!("{}_R{}", nf_group(row), nf_replicate(row))
}

/// nf-core/cutandrun's five columns, `group,replicate,fastq_1,fastq_2,control`,
/// one row per lane (technical replicates share the replicate number).
pub(crate) fn sheet(samples: &[SheetSample]) -> String {
    let mut text = String::from("group,replicate,fastq_1,fastq_2,control\n");
    let rows: std::collections::HashMap<&str, &AtacSample> = samples
        .iter()
        .filter_map(|sample| Some((sample.name.as_str(), sample.atac.as_ref()?)))
        .collect();
    for sample in samples {
        let Some(row) = &sample.atac else { continue };
        let control = if row.assignment.is_control() {
            String::new()
        } else {
            row.assignment
                .control
                .as_deref()
                .and_then(|name| rows.get(name))
                .map(|control| nf_group(control))
                .unwrap_or_default()
        };
        for [read1, read2] in &sample.lanes {
            let _ = writeln!(
                text,
                "{},{},{},{},{}",
                super::files::csv(&nf_group(row)),
                nf_replicate(row),
                super::files::csv(read1),
                super::files::csv(read2),
                super::files::csv(&control),
            );
        }
    }
    text
}

/// The sample a step's tag names: nf-core tags every step `<group>_R<rep>`.
pub(super) fn sample_for_tag<'a>(
    tag: &str,
    active: &'a [SheetSample],
    _: &'a [String],
) -> Option<&'a str> {
    let tag = tag.trim();
    active.iter().find_map(|sample| {
        sample
            .atac
            .as_ref()
            .filter(|row| nf_id(row) == tag)
            .map(|_| sample.name.as_str())
    })
}

/// What nf-core/cutandrun refuses or silently drops: single-end reads, and
/// a sample without IgG in a run where others have one (it gets no peaks).
pub(super) fn sheet_problems(samples: &[SheetSample]) -> Vec<String> {
    let mut problems = super::atac::sheet_problems(samples);
    if samples.iter().all(|sample| !sample.paired) && !samples.is_empty() {
        problems.push(
            "nf-core/cutandrun takes paired-end reads only: “This pipeline does not support single-end reads.” Every file here is a read 1 with no read 2."
                .into(),
        );
    } else {
        for sample in samples.iter().filter(|sample| !sample.paired) {
            problems.push(crate::quick::reads::chip_samples::single_end_reason(
                &sample.name,
            ));
        }
    }
    let any_control = samples
        .iter()
        .filter_map(|sample| sample.atac.as_ref())
        .any(|row| row.assignment.is_control());
    // One way for the whole study (Q1234).
    if sandhill_proto::CutCaller::of(
        samples
            .iter()
            .filter_map(|sample| sample.atac.as_ref())
            .map(|row| &row.assignment),
    )
    .is_none()
    {
        problems.push(sandhill_proto::CUT_MIXED_CONTROLS.into());
    }
    for sample in samples {
        let Some(row) = sample
            .atac
            .as_ref()
            .filter(|row| !row.assignment.is_control())
        else {
            continue;
        };
        match &row.assignment.control {
            None if any_control => problems.push(format!(
                "{} has no control while other samples have one: nf-core/cutandrun would find no peaks in it. Give it one in Your reads, or leave every control out.",
                sample.name
            )),
            Some(control) if !samples.iter().any(|other| other.name == *control) => {
                problems.push(format!(
                    "{}'s control {control} isn't in this run. Tick it in Your reads, or choose another.",
                    sample.name
                ));
            }
            _ => {}
        }
    }
    problems
}

/// nf-core/cutandrun's steps on its default route, by the page's rows.
pub(super) fn classify(process: &str) -> Option<Step> {
    let name = process.rsplit(':').next().unwrap_or(process);
    let under = |part: &str| process.split(':').any(|segment| segment == part);
    Some(match name {
        "BOWTIE2_BUILD_TARGET" => Step::Setup(Setup::BuildingBowtie2Index),
        _ if under("PREPARE_GENOME") => Step::Setup(Setup::PreparingReference),
        "CAT_FASTQ" | "FASTQC" => Step::Sample(Sample::Checking),
        "TRIMGALORE" => Step::Sample(Sample::Trimming),
        _ if under("ALIGN_BOWTIE2")
            || under("EXTRACT_BT2_TARGET_META")
            || under("EXTRACT_BT2_SPIKEIN_META") =>
        {
            Step::Sample(Sample::Aligning)
        }
        _ if under("FILTER_READS")
            || under("MARK_DUPLICATES_PICARD")
            || under("DEDUPLICATE_PICARD")
            || under("EXTRACT_PICARD_DUP_META") =>
        {
            Step::Sample(Sample::Filtering)
        }
        _ if under("CONSENSUS_PEAKS_ALL") || name == "CONSENSUS_PEAK_COUNTS" => {
            Step::Study(Study::ConsensusRegions)
        }
        "IGV_SESSION"
        | "MULTIQC"
        | "PLOT_CONSENSUS_PEAKS"
        | "FRAG_LEN_HIST"
        | "DEEPTOOLS_COMPUTEMATRIX_GENE_ALL"
        | "DEEPTOOLS_PLOTHEATMAP_GENE_ALL" => Step::Study(Study::MakingReport),
        "DEEPTOOLS_MULTIBAMSUMMARY" | "DEEPTOOLS_PLOTCORRELATION" | "DEEPTOOLS_PLOTPCA" => {
            Step::Study(Study::ComparingSamples)
        }
        _ if under("PREPARE_PEAKCALLING") => Step::Sample(Sample::FindingPeaks),
        "SEACR_CALLPEAK_IGG"
        | "SEACR_CALLPEAK_NOIGG"
        | "MACS2_CALLPEAK_IGG"
        | "MACS2_CALLPEAK_NOIGG"
        | "PEAK_TO_BED"
        | "AWK_EXTRACT_SUMMITS"
        | "AWK_NAME_PEAK_BED" => Step::Sample(Sample::FindingPeaks),
        "PRESEQ_LCEXTRAP"
        | "DEEPTOOLS_PLOTFINGERPRINT"
        | "DEEPTOOLS_COMPUTEMATRIX_GENE"
        | "DEEPTOOLS_PLOTHEATMAP_GENE"
        | "DEEPTOOLS_COMPUTEMATRIX_PEAKS"
        | "DEEPTOOLS_PLOTHEATMAP_PEAKS"
        | "SAMTOOLS_CUSTOMVIEW" => Step::Sample(Sample::MeasuringQuality),
        _ if under("EXTRACT_FRAGMENTS") || under("PEAK_QC") => {
            Step::Sample(Sample::MeasuringQuality)
        }
        _ => return None,
    })
}

/// The review's part for CUT&RUN and CUT&Tag: the choices, `chrM` named,
/// the CUT&RUN suspect list and, with *E. coli* DNA named, its genome.
/// SEACR uses no effective genome size; MACS2, against Input DNA, does.
pub(super) fn review(
    sources: Option<&Sources>,
    samples: &[SheetSample],
    read_length: Option<u32>,
    chip: ChipChoice,
) -> AtacReview {
    let mut review =
        super::atac::review_for(&super::nf_core::CUTANDRUN, sources, samples, read_length);
    review.reference_files = sources.map(reference::atac::cut_files).unwrap_or_default();
    if chip.spike_in == sandhill_proto::ChipSpikeIn::EColi
        && let Some(sources) = sources
    {
        review
            .reference_files
            .push(reference::spike::genome_file(&sources.release));
    }
    let caller = sandhill_proto::CutCaller::of(
        samples
            .iter()
            .filter_map(|sample| sample.atac.as_ref())
            .map(|row| &row.assignment),
    );
    if caller != Some(sandhill_proto::CutCaller::Macs2) {
        review.macs_gsize = None;
    }
    review.warnings.retain(|warning| {
        !warning.starts_with("Single-end reads can find peaks")
            && !warning.starts_with("nf-core writes consensus counts")
            && !warning.starts_with("The shortest read checked is")
    });
    let targets = samples
        .iter()
        .filter(|sample| {
            sample
                .atac
                .as_ref()
                .is_some_and(|row| !row.assignment.is_control())
        })
        .count();
    if targets == 1 {
        review.warnings.push("nf-core merges the peaks only when two or more samples have peaks, and Sandhill counts them in the merged peaks. With one sample you can see its peaks and Read quality.".into());
    }
    review.chip = Some(chip);
    review
}

/// Forty minutes, plus 1,700 seconds for each GB of compressed reads on 14
/// cores, plus the Bowtie2 index once (phase 3's runs on the lab server's
/// 16 cores, 2026-12-09, recalculated without nf-core's heat maps, Q1205).
/// Measured with the heat maps on and up to four runs sharing the server:
/// the CUT&Tag tutorial's H3K27me3 (0.41 GB) took 2 h 23 min, its peaks
/// all merged by 45 minutes, and the heat maps held its cores for more
/// than an hour; Henikoff's CTCF CUT&RUN (3.29 GB) took 4 h 10 min, its
/// heat maps about three hours of it. Without them, about 35 to 55 minutes
/// and one to three hours.
pub(super) fn estimate(bytes: super::plan::ReadBytes, cores: u32, building: bool) -> u64 {
    2400 + bytes
        .paired
        .saturating_add(bytes.single)
        .saturating_mul(1700)
        .div_ceil(1_000_000_000)
        .saturating_mul(14)
        .div_ceil(u64::from(cores.max(1)))
        + if building {
            index::BOWTIE2_BUILD_SECONDS
        } else {
            0
        }
}

/// A sample with nothing left after aligning and filtering stops the whole
/// run at SEACR (nf-core/cutandrun's issue 303).
pub(super) fn no_fragments(sample: &str) -> PipelineFailure {
    failure(
        PipelineFailureKind::NoReadsAligned,
        Some(sample),
        format!(
            "No fragment of {sample} was left after aligning and filtering, so SEACR had nothing to find peaks in. nf-core/cutandrun stops the whole run when that happens."
        ),
        "Its reads may not be from human cells, or may be only adapters. Look at the step’s log, or leave this sample out and Continue Finding Peaks: the finished steps are kept.",
        &[PipelineAction::LeaveOut, PipelineAction::ShowStepLog],
    )
}

/// Sandhill's count of the fragments in the merged peaks failed after
/// nf-core ended; only the count runs again.
pub(super) fn count_failed(reason: &str) -> PipelineFailure {
    failure(
        PipelineFailureKind::CountFailed,
        None,
        format!("Counting the fragments in the peaks stopped: {reason}"),
        "Make room if the log says the disk is full, then Count Again: nf-core’s finished steps are reused, not run again, and the fragments are counted again. nf-core’s peaks, tracks and alignments are kept.",
        &[PipelineAction::CountAgain, PipelineAction::ShowStepLog],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::{AtacAssignment, ChipControlKind};

    fn row(sample: &str, group: &str, rep: u32, control: Option<&str>) -> AtacSample {
        AtacSample {
            assignment: AtacAssignment {
                sample: sample.into(),
                group: group.into(),
                replicate: rep,
                antibody: Some("CTCF".into()),
                control: control.map(Into::into),
                control_kind: None,
            },
            pipeline_group: group.into(),
            pipeline_replicate: rep,
        }
    }

    fn igg(sample: &str, group: &str, rep: u32) -> AtacSample {
        AtacSample {
            assignment: AtacAssignment {
                sample: sample.into(),
                control_kind: Some(ChipControlKind::Igg),
                ..AtacAssignment::default()
            },
            pipeline_group: group.into(),
            pipeline_replicate: rep,
        }
    }

    fn sheet_sample(name: &str, row: AtacSample, lanes: usize) -> SheetSample {
        SheetSample {
            name: name.into(),
            paired: true,
            lanes: (1..=lanes)
                .map(|lane| {
                    [
                        format!("/reads/{name}_L00{lane}_R1_001.fastq.gz"),
                        format!("/reads/{name}_L00{lane}_R2_001.fastq.gz"),
                    ]
                })
                .collect(),
            bytes: 1,
            atac: Some(row),
        }
    }

    fn study() -> Vec<SheetSample> {
        vec![
            sheet_sample(
                "K562_CTCF_rep1",
                row("K562_CTCF_rep1", "K562", 1, Some("K562_IgG_rep1")),
                2,
            ),
            sheet_sample(
                "K562_CTCF_rep2",
                row("K562_CTCF_rep2", "K562", 2, Some("K562_IgG_rep1")),
                1,
            ),
            sheet_sample("K562_IgG_rep1", igg("K562_IgG_rep1", "K562_IgG", 1), 1),
            sheet_sample("K562_IgG_rep2", igg("K562_IgG_rep2", "K562_IgG", 2), 1),
        ]
    }

    #[test]
    fn each_igg_is_a_group_of_its_own_and_lanes_share_a_replicate() {
        let text = sheet(&study());
        assert_eq!(
            text,
            "group,replicate,fastq_1,fastq_2,control\n\
             K562,1,/reads/K562_CTCF_rep1_L001_R1_001.fastq.gz,/reads/K562_CTCF_rep1_L001_R2_001.fastq.gz,K562_IgG_1\n\
             K562,1,/reads/K562_CTCF_rep1_L002_R1_001.fastq.gz,/reads/K562_CTCF_rep1_L002_R2_001.fastq.gz,K562_IgG_1\n\
             K562,2,/reads/K562_CTCF_rep2_L001_R1_001.fastq.gz,/reads/K562_CTCF_rep2_L001_R2_001.fastq.gz,K562_IgG_1\n\
             K562_IgG_1,1,/reads/K562_IgG_rep1_L001_R1_001.fastq.gz,/reads/K562_IgG_rep1_L001_R2_001.fastq.gz,\n\
             K562_IgG_2,1,/reads/K562_IgG_rep2_L001_R1_001.fastq.gz,/reads/K562_IgG_rep2_L001_R2_001.fastq.gz,\n"
        );
        // Both samples name K562_IgG_rep1 although there are two IgG: a group
        // of one replicate serves every sample that names it.
        let samples = study();
        assert_eq!(
            sample_for_tag("K562_R2", &samples, &[]),
            Some("K562_CTCF_rep2")
        );
        assert_eq!(
            sample_for_tag("K562_IgG_1_R1", &samples, &[]),
            Some("K562_IgG_rep1")
        );
        assert_eq!(sample_for_tag("K562_IgG_R1", &samples, &[]), None);
    }

    /// IgG and Input DNA in one study (Q1234): nf-core/cutandrun finds a
    /// whole study's peaks one way, so the run is refused.
    #[test]
    fn igg_and_input_dna_in_one_study_are_refused() {
        let mut samples = study();
        assert!(sheet_problems(&samples).is_empty());
        let control = samples
            .iter_mut()
            .filter_map(|s| s.atac.as_mut())
            .find(|row| row.assignment.is_control())
            .unwrap();
        control.assignment.control_kind = Some(sandhill_proto::ChipControlKind::InputDna);
        let mixed = samples
            .iter()
            .filter_map(|s| s.atac.as_ref())
            .filter(|row| row.assignment.is_control())
            .count()
            > 1;
        let problems = sheet_problems(&samples);
        assert_eq!(
            problems
                .iter()
                .any(|p| p == sandhill_proto::CUT_MIXED_CONTROLS),
            mixed,
            "{problems:?}"
        );
    }

    #[test]
    fn a_sample_without_igg_beside_others_with_one_is_refused() {
        let mut samples = study();
        assert!(sheet_problems(&samples).is_empty());
        samples[1].atac.as_mut().unwrap().assignment.control = None;
        let problems = sheet_problems(&samples);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].starts_with("K562_CTCF_rep2 has no control"));
        // Without any IgG the run is nf-core's 5% rule, not a problem.
        let alone: Vec<_> = samples
            .into_iter()
            .filter(|s| !s.atac.as_ref().unwrap().assignment.is_control())
            .map(|mut s| {
                s.atac.as_mut().unwrap().assignment.control = None;
                s
            })
            .collect();
        assert!(sheet_problems(&alone).is_empty());
    }

    #[test]
    fn single_end_reads_are_refused_in_nf_cores_words() {
        let mut samples = study();
        for sample in &mut samples {
            sample.paired = false;
        }
        let problems = sheet_problems(&samples);
        assert!(
            problems
                .iter()
                .any(|p| p.contains("does not support single-end reads"))
        );
    }

    #[test]
    fn every_route_step_has_its_row() {
        let p = "NFCORE_CUTANDRUN:CUTANDRUN:";
        for (process, step) in [
            (
                "PREPARE_GENOME:BOWTIE2_BUILD_TARGET",
                Step::Setup(Setup::BuildingBowtie2Index),
            ),
            (
                "PREPARE_GENOME:BOWTIE2_BUILD_SPIKEIN",
                Step::Setup(Setup::PreparingReference),
            ),
            (
                "PREPARE_GENOME:BLACKLIST_BEDTOOLS_COMPLEMENT",
                Step::Setup(Setup::PreparingReference),
            ),
            ("CAT_FASTQ", Step::Sample(Sample::Checking)),
            (
                "FASTQC_TRIMGALORE:TRIMGALORE",
                Step::Sample(Sample::Trimming),
            ),
            (
                "ALIGN_BOWTIE2:BOWTIE2_TARGET_ALIGN",
                Step::Sample(Sample::Aligning),
            ),
            (
                "ALIGN_BOWTIE2:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_SORT",
                Step::Sample(Sample::Aligning),
            ),
            (
                "EXTRACT_BT2_TARGET_META:AWK_SCRIPT",
                Step::Sample(Sample::Aligning),
            ),
            (
                "FILTER_READS:SAMTOOLS_VIEW",
                Step::Sample(Sample::Filtering),
            ),
            (
                "MARK_DUPLICATES_PICARD:PICARD_MARKDUPLICATES",
                Step::Sample(Sample::Filtering),
            ),
            (
                "DEDUPLICATE_PICARD:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_INDEX",
                Step::Sample(Sample::Filtering),
            ),
            ("PRESEQ_LCEXTRAP", Step::Sample(Sample::MeasuringQuality)),
            (
                "PREPARE_PEAKCALLING:DEEPTOOLS_BAMCOVERAGE",
                Step::Sample(Sample::FindingPeaks),
            ),
            (
                "PREPARE_PEAKCALLING:UCSC_BEDGRAPHTOBIGWIG",
                Step::Sample(Sample::FindingPeaks),
            ),
            ("SEACR_CALLPEAK_IGG", Step::Sample(Sample::FindingPeaks)),
            ("SEACR_CALLPEAK_NOIGG", Step::Sample(Sample::FindingPeaks)),
            ("MACS2_CALLPEAK_IGG", Step::Sample(Sample::FindingPeaks)),
            ("PEAK_TO_BED", Step::Sample(Sample::FindingPeaks)),
            ("AWK_NAME_PEAK_BED", Step::Sample(Sample::FindingPeaks)),
            (
                "CONSENSUS_PEAKS_ALL:BEDTOOLS_MERGE",
                Step::Study(Study::ConsensusRegions),
            ),
            (
                "PEAK_QC:CONSENSUS_PEAK_COUNTS",
                Step::Study(Study::ConsensusRegions),
            ),
            (
                "PEAK_QC:PRIMARY_PEAK_COUNTS",
                Step::Sample(Sample::MeasuringQuality),
            ),
            (
                "EXTRACT_FRAGMENTS:BEDTOOLS_BAMTOBED",
                Step::Sample(Sample::MeasuringQuality),
            ),
            (
                "DEEPTOOLS_QC:DEEPTOOLS_PLOTFINGERPRINT",
                Step::Sample(Sample::MeasuringQuality),
            ),
            (
                "DEEPTOOLS_QC:DEEPTOOLS_PLOTPCA",
                Step::Study(Study::ComparingSamples),
            ),
            ("FRAG_LEN_HIST", Step::Study(Study::MakingReport)),
            ("MULTIQC", Step::Study(Study::MakingReport)),
        ] {
            let full = format!("{p}{process}");
            assert_eq!(classify(&full), Some(step), "{full}");
        }
    }

    #[test]
    fn the_estimate_adds_the_index_once() {
        let bytes = super::super::plan::ReadBytes {
            single: 0,
            paired: 2_000_000_000,
        };
        assert!(estimate(bytes, 16, true) > estimate(bytes, 16, false));
        assert!(estimate(bytes, 16, false) >= 1800);
    }

    /// The measured runs on 16 cores, without the heat maps (Q1205): the
    /// estimate falls between what each would have taken at least and at
    /// most (see `estimate`).
    #[test]
    fn the_estimate_falls_within_the_measured_runs() {
        let paired = |bytes| super::super::plan::ReadBytes {
            single: 0,
            paired: bytes,
        };
        let h3k27me3 = estimate(paired(405_472_140), 16, false);
        assert!((35 * 60..=55 * 60).contains(&h3k27me3), "{h3k27me3}");
        let ctcf = estimate(paired(3_293_294_477), 16, false);
        assert!((3600..=3 * 3600).contains(&ctcf), "{ctcf}");
        // H3K4me3 built the index too: 10 min 17 s measured.
        let h3k4me3 = estimate(paired(318_913_300), 16, true);
        assert!(h3k4me3 > h3k27me3, "{h3k4me3}");
    }
}
