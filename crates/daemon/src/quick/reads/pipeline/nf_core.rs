//! One record for each pinned nf-core pipeline: its pin, sample sheet,
//! settings, step table, aligner index, server lines, hand-over and the
//! words that differ. The runner asks the record what to do and never
//! which pipeline it is running, so a third pipeline is a third record
//! here (with its pin, sheet writer, step table and readers beside it).
//!
//! Two kinds of hand-over exist, and they set the page's shape: a gene
//! count table (nf-core/rnaseq) or peaks with their regions and counts
//! (nf-core/atacseq). Where the runner differs by that, it asks
//! [`Pipeline::hand_over`]; everything else is a field of the record.

use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Context, Result};
use sandhill_proto::{
    GuidedKind, PipelineAlignments, PipelineName, PipelinePlan, PipelineSetupStep as Setup,
    PipelineStage, PipelineStudyStep as Study,
};

use super::state::Step;
use super::{
    ATAC_PIN, CHIP_PIN, CUT_PIN, PIN, Pin, SheetSample, Work, atac, chip, cutrun, files, index,
    outputs,
};
use crate::quick::reads::reference::pipeline as sources;

/// What a pipeline hands to the Guide when it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HandOver {
    /// One gene count table; Read quality from nf-core's own numbers.
    Counts,
    /// Peaks, the regions they make up and the counts in them.
    Peaks,
}

/// The aligner index a pipeline builds once and Sandhill keeps.
pub(crate) struct Index {
    /// Its name in the words: "STAR", "BWA".
    pub tool: &'static str,
    /// nf-core's folder under `genome/index/`: `star`.
    pub dir: &'static str,
    /// The parameter that names a kept index: `star_index`, `bowtie2`.
    pub param: &'static str,
    /// Where nf-core saves the built index under the results.
    pub saved: &'static str,
    /// Its version in the pin.
    pub version: fn(&Pin) -> &str,
    /// The receipt beside a kept index.
    pub receipt: &'static str,
    /// nf-core's step that builds it.
    pub step: &'static str,
    /// Room and time to build it (estimates until a run measures them).
    pub build_bytes: u64,
    pub build_seconds: u64,
    /// Endings of the files a finished build must have, each not empty.
    pub files: &'static [&'static str],
    /// A kept index serves only runs of the commit that built it.
    pub same_commit_only: bool,
    /// The kept index is named for the tool's version alone and serves
    /// every pipeline with the same version (BWA's, for ATAC-seq and
    /// ChIP-seq: `docs/design/chip-cut-plan.md`, section 6).
    pub shared: bool,
    /// The receipt names the analysis that built it.
    pub names_builder: bool,
    /// A run that uses a kept index still asks nf-core to save the
    /// reference (the genome copy Motifs reads).
    pub save_reference_always: bool,
    /// The index is kept as soon as nf-core has saved it, while the run
    /// goes on, not only when it ends.
    pub keep_while_running: bool,
    /// The page's stage and lines while waiting for, building and keeping it.
    pub waiting_stage: PipelineStage,
    pub waiting: Setup,
    pub building: Setup,
    pub keeping: Setup,
    /// The review's line for the reference folder's disk.
    pub disk_label: &'static str,
}

/// What a server needs, and the review's room and time.
pub(crate) struct Server {
    pub minimum_cores: u32,
    pub minimum_memory_bytes: u64,
    pub typical_free_bytes: u64,
    /// The minimums are settled: a server under them can't start. When not,
    /// they are a first estimate and the review only warns.
    pub firm_minimum: bool,
    /// Room for the results and for the work folder: bytes for each byte
    /// of reads, plus a fixed amount.
    pub results_room: (u64, u64),
    pub work_room: (u64, u64),
    /// The reference folder also keeps a filtered copy of the annotation.
    pub filtered_annotation: bool,
    /// Seconds for this many bytes of reads on this many cores, with or
    /// without building the index.
    pub estimate: fn(super::plan::ReadBytes, u32, bool) -> u64,
}

/// One pinned nf-core pipeline.
pub(crate) struct Pipeline {
    /// The metro map of the pipeline, where Sandhill has one
    /// (`docs/design/metro-map-plan.md`): nf-core/rnaseq's, and Sandhill's own
    /// for nf-core/atacseq.
    pub metro: Option<&'static super::map::Table>,
    pub name: PipelineName,
    /// The Guide that runs it.
    pub kind: GuidedKind,
    pin: &'static LazyLock<Pin>,
    /// The start of every step's name in Nextflow: `NFCORE_ATACSEQ:`.
    pub process_prefix: &'static str,
    pub hand_over: HandOver,
    /// The job's title, which also finds its jobs.
    pub title: &'static str,
    pub continue_label: &'static str,
    /// How the run script and the review name the settings.
    pub script_settings: &'static str,
    pub review_settings: &'static str,
    /// The review's problem on a device that isn't Intel or AMD Linux.
    pub needs_linux: &'static str,
    /// What the log says when Nextflow can't load the pinned code.
    pub load_failure: Option<&'static str>,
    /// The sample sheet, and what nf-core's sheet checker would refuse.
    pub sheet: fn(&[SheetSample]) -> String,
    pub sheet_problems: fn(&[SheetSample]) -> Vec<String>,
    /// params.yaml's lines after the sheet, the output and the genome.
    pub settings: fn(&files::Inputs) -> Result<String>,
    /// nf-core puts `multiqc_title` inside a shell command line.
    pub title_in_shell: bool,
    /// The pinned code needs Nextflow's strict syntax parser.
    pub strict_syntax: bool,
    /// nf-core's `gencode` switch applies (GENCODE's transcript names).
    pub takes_gencode: bool,
    /// The step table: which row a step of nf-core's default route is.
    pub classify: fn(&str) -> Option<Step>,
    /// The steps every sample finishes; once all are done it is Done.
    pub sample_ends: &'static [&'static str],
    /// The steps every control finishes: controls find no peaks.
    pub control_ends: &'static [&'static str],
    /// Steps nf-core lets fail without stopping the run: they fail no sample.
    pub ignored_steps: &'static [&'static str],
    /// Steps nf-core runs for a sample after its own last ones (nf-core/cutandrun's
    /// heat maps): a sample stays done while they run, not back to measuring
    /// quality (seen on the lab server, 2026-12-09: 4 of 4 done became 3 of 4).
    pub after_ends: &'static [&'static str],
    /// The rows for the whole study, with or without group tracks.
    pub study_steps: fn(bool) -> &'static [Study],
    /// The sample a step's tag belongs to.
    pub sample_for_tag: for<'a> fn(&str, &'a [SheetSample], &'a [String]) -> Option<&'a str>,
    /// The sheet numbers replicates within a group, so they close up when
    /// a sample is left out, and earlier results move aside first.
    pub numbers_replicates: bool,
    /// nf-core makes one track for each group, which can be skipped.
    pub group_tracks: bool,
    /// The reads' recorded checksums are checked before Nextflow starts.
    pub checks_reads: bool,
    /// Sandhill prepares reference files of its own before Nextflow starts.
    pub(in crate::quick::reads) prepare_reference: Option<super::run::PrepareReference>,
    /// The page shows Installing Nextflow as done when it was ready.
    pub shows_ready_tools: bool,
    pub index: Index,
    pub server: Server,
    /// nf-core's table of counts as handed over, and its MultiQC page.
    pub counts: &'static str,
    pub multiqc: &'static str,
    /// What a finished run hands over, and what a failed one still reads.
    pub(in crate::quick::reads) finish: super::run::Finish,
    pub(in crate::quick::reads) after_failure: Option<super::run::AfterFailure>,
    /// The alignments the run keeps, and their folder under the results.
    pub alignments: fn(&Path, &Work) -> Option<PipelineAlignments>,
    pub alignments_folder: &'static str,
}

impl PartialEq for Pipeline {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for Pipeline {}

impl std::fmt::Debug for Pipeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.pin().name)
    }
}

impl Pipeline {
    pub(crate) fn pin(&self) -> &'static Pin {
        LazyLock::force(self.pin)
    }

    pub(crate) fn index_version(&self) -> &'static str {
        (self.index.version)(self.pin())
    }

    /// The kept index's folder in the release folder: `bwa-0.7.19` when
    /// shared, else named for the pipeline too (`star-2.7.11b-rnaseq-3.28.0`).
    pub(crate) fn index_name(&self) -> String {
        if self.index.shared {
            return format!("{}-{}", self.index.dir, self.index_version());
        }
        self.pipeline_index_name()
    }

    /// The name a kept index had before indexes were shared:
    /// `bwa-0.7.19-atacseq-2.2.0dev`.
    fn pipeline_index_name(&self) -> String {
        format!(
            "{}-{}-{}-{}",
            self.index.dir,
            self.index_version(),
            self.pin().name.trim_start_matches("nf-core/"),
            self.pin().release,
        )
    }

    /// Names a shared index was kept under by an earlier Sandhill, by any
    /// pipeline with the same tool and version.
    pub(crate) fn earlier_index_names(&self) -> Vec<String> {
        if !self.index.shared {
            return Vec::new();
        }
        ALL.into_iter()
            .filter(|other| {
                other.index.shared
                    && other.index.dir == self.index.dir
                    && other.index_version() == self.index_version()
            })
            .map(Pipeline::pipeline_index_name)
            .collect()
    }

    /// Whether a sample's step names are a control's: controls find no peaks.
    pub(crate) fn ends_for(&self, control: bool) -> &'static [&'static str] {
        if control && !self.control_ends.is_empty() {
            self.control_ends
        } else {
            self.sample_ends
        }
    }
}

/// Every pinned pipeline.
pub(crate) static ALL: [&Pipeline; 4] = [&RNASEQ, &ATACSEQ, &CHIPSEQ, &CUTANDRUN];

/// The pipeline a Guide runs: for the ChIP-seq, CUT&RUN or CUT&Tag Guide,
/// nf-core/chipseq until another method is chosen.
pub(crate) fn for_kind(kind: GuidedKind) -> Option<&'static Pipeline> {
    ALL.into_iter().find(|pipeline| pipeline.kind == kind)
}

/// The pipeline an analysis runs: CUT&RUN and CUT&Tag run nf-core/cutandrun
/// (`docs/design/chip-cut-plan.md`, section 4).
pub(crate) fn for_analysis(analysis: &sandhill_proto::GuidedAnalysis) -> Option<&'static Pipeline> {
    if analysis.kind == GuidedKind::ChipCut
        && analysis.chip().is_some_and(|chip| chip.method.is_cut())
    {
        return Some(&CUTANDRUN);
    }
    for_kind(analysis.kind)
}

/// The pipeline a review was made for, by the release it names. A review
/// with no known release name is nf-core/atacseq's when it has an ATAC
/// review, as before the records.
pub(crate) fn for_plan(plan: &PipelinePlan) -> &'static Pipeline {
    ALL.into_iter()
        .find(|pipeline| pipeline.pin().name == plan.pipeline.name)
        .unwrap_or(if plan.atac.is_some() {
            &ATACSEQ
        } else {
            &RNASEQ
        })
}

/// The pipeline a step belongs to, by its name; nf-core/rnaseq's when the
/// name has no known start.
pub(crate) fn for_process(process: &str) -> &'static Pipeline {
    ALL.into_iter()
        .find(|pipeline| process.starts_with(pipeline.process_prefix))
        .unwrap_or(&RNASEQ)
}

/// The pipeline whose jobs have this title.
pub(crate) fn for_title(title: &str) -> Option<&'static Pipeline> {
    ALL.into_iter().find(|pipeline| pipeline.title == title)
}

fn bowtie2_version(pin: &Pin) -> &str {
    &pin.bowtie2_version
}

fn star_version(pin: &Pin) -> &str {
    &pin.star_version
}

fn bwa_version(pin: &Pin) -> &str {
    &pin.bwa_version
}

fn rnaseq_study(_group_tracks_skipped: bool) -> &'static [Study] {
    &[
        Study::AddingUpCounts,
        Study::ComparingSamples,
        Study::MakingReport,
    ]
}

fn atacseq_study(group_tracks_skipped: bool) -> &'static [Study] {
    if group_tracks_skipped {
        &[
            Study::ConsensusRegions,
            Study::ComparingSamples,
            Study::MakingReport,
        ]
    } else {
        &[
            Study::GroupTracks,
            Study::ConsensusRegions,
            Study::ComparingSamples,
            Study::MakingReport,
        ]
    }
}

fn chipseq_study(_group_tracks_skipped: bool) -> &'static [Study] {
    &[
        Study::ConsensusRegions,
        Study::ComparingSamples,
        Study::MakingReport,
    ]
}

/// nf-core/cutandrun's study rows, and Sandhill's count after it ends.
fn cutandrun_study(_group_tracks_skipped: bool) -> &'static [Study] {
    &[
        Study::ConsensusRegions,
        Study::ComparingSamples,
        Study::MakingReport,
        Study::CountingFragments,
    ]
}

fn rnaseq_sample<'a>(tag: &str, _: &'a [SheetSample], names: &'a [String]) -> Option<&'a str> {
    super::sample_of(tag, names)
}

/// nf-core/atacseq tags a step with `GROUP_REP1`, and a sample's
/// separate runs with `_T1`, `_T2`… after it.
fn atacseq_sample<'a>(tag: &str, active: &'a [SheetSample], _: &'a [String]) -> Option<&'a str> {
    let tag = tag.trim();
    let stem = tag
        .rsplit_once("_T")
        .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or(tag, |(id, _)| id);
    active.iter().find_map(|sample| {
        sample
            .atac
            .as_ref()
            .filter(|row| row.pipeline_sample() == stem)
            .map(|_| sample.name.as_str())
    })
}

fn rnaseq_settings(inputs: &files::Inputs) -> Result<String> {
    let mut text = format!("gtf: {}\n", files::yaml_path(inputs.gtf)?);
    if inputs.gencode {
        text.push_str("gencode: true\n");
    }
    Ok(text)
}

fn chipseq_settings(inputs: &files::Inputs) -> Result<String> {
    Ok(files::chip_params(
        inputs.atac.context("The ChIP-seq review is missing.")?,
    ))
}

fn cutandrun_settings(inputs: &files::Inputs) -> Result<String> {
    Ok(files::cut_params(
        inputs.atac.context("The CUT&RUN review is missing.")?,
    ))
}

fn atacseq_settings(inputs: &files::Inputs) -> Result<String> {
    Ok(files::atac_params(
        inputs.atac.context("The ATAC review is missing.")?,
    ))
}

/// nf-core/rnaseq 3.28.0: STAR and Salmon, a gene count table.
pub(crate) static RNASEQ: Pipeline = Pipeline {
    metro: Some(&super::map::RNASEQ),
    name: PipelineName::Rnaseq,
    kind: GuidedKind::BulkRnaseq,
    pin: &PIN,
    process_prefix: "NFCORE_RNASEQ:",
    hand_over: HandOver::Counts,
    title: "Full pipeline",
    continue_label: "Continue Counting",
    script_settings: "nf-core's default settings",
    review_settings: "nf-core's default settings",
    needs_linux: "The full pipeline runs on Intel or AMD Linux servers. Use the quick count on this device.",
    load_failure: None,
    sheet: files::rnaseq_sheet,
    sheet_problems: super::sheet_problems,
    settings: rnaseq_settings,
    title_in_shell: false,
    strict_syntax: false,
    takes_gencode: true,
    classify: super::state::classify,
    sample_ends: &[
        "SALMON_QUANT",
        "PICARD_MARKDUPLICATES",
        "QUALIMAP_RNASEQ",
        "RSEQC_READDISTRIBUTION",
    ],
    control_ends: &[],
    ignored_steps: &[],
    after_ends: &[],
    study_steps: rnaseq_study,
    sample_for_tag: rnaseq_sample,
    numbers_replicates: false,
    group_tracks: false,
    checks_reads: false,
    prepare_reference: None,
    shows_ready_tools: false,
    index: Index {
        tool: "STAR",
        dir: "star",
        param: "star_index",
        saved: "genome/index/star",
        version: star_version,
        receipt: sources::STAR_RECEIPT,
        step: "STAR_GENOMEGENERATE",
        build_bytes: index::BUILD_BYTES,
        build_seconds: index::BUILD_SECONDS,
        files: &[],
        same_commit_only: false,
        shared: false,
        names_builder: false,
        save_reference_always: false,
        keep_while_running: false,
        waiting_stage: PipelineStage::WaitingForStarIndex,
        waiting: Setup::WaitingForStarIndex,
        building: Setup::BuildingStarIndex,
        keeping: Setup::KeepingStarIndex,
        disk_label: "Reference and STAR index",
    },
    server: Server {
        minimum_cores: super::plan::MIN_CORES,
        minimum_memory_bytes: super::plan::MIN_MEMORY,
        typical_free_bytes: super::plan::TYPICAL_FREE,
        firm_minimum: true,
        results_room: (2, 5_000_000_000),
        work_room: (6, 40_000_000_000),
        filtered_annotation: false,
        estimate: super::plan::rnaseq_estimate,
    },
    counts: sandhill_proto::PIPELINE_COUNTS,
    multiqc: sandhill_proto::PIPELINE_MULTIQC,
    finish: super::run::rnaseq_finish,
    after_failure: None,
    alignments: outputs::rnaseq_alignments,
    alignments_folder: "star_salmon",
};

/// nf-core/atacseq 2.2.0dev: BWA and MACS3 narrow peaks, the regions and
/// their counts.
pub(crate) static ATACSEQ: Pipeline = Pipeline {
    metro: Some(&super::map::ATACSEQ),
    name: PipelineName::Atacseq,
    kind: GuidedKind::BulkAtacseq,
    pin: &ATAC_PIN,
    process_prefix: "NFCORE_ATACSEQ:",
    hand_over: HandOver::Peaks,
    title: "Find the peaks",
    continue_label: "Continue Finding Peaks",
    script_settings: "nf-core's defaults with narrow peaks, without its gene-body profile figure",
    review_settings: "nf-core's default settings, with narrow peaks and without its gene-body profile figure",
    needs_linux: "Find the peaks runs on Intel or AMD Linux servers. Choose a connected server that holds the reads.",
    load_failure: Some("Nextflow couldn't load the pinned ATAC-seq pipeline or its plugin."),
    sheet: files::atacseq_sheet,
    sheet_problems: atac::sheet_problems,
    settings: atacseq_settings,
    title_in_shell: true,
    strict_syntax: true,
    takes_gencode: false,
    classify: atac::classify,
    sample_ends: &[
        "MERGED_LIBRARY_ATAQV_ATAQV",
        "MERGED_LIBRARY_PICARD_COLLECTMULTIPLEMETRICS",
        // The heat map at gene starts is deepTools' last drawing now that
        // the gene-body matrix and its profile are left out
        // (`files::NO_GENE_BODY_MATRIX`); an earlier run drew it too.
        "DEEPTOOLS_PLOTHEATMAP",
        "MERGED_LIBRARY_DEEPTOOLS_PLOTFINGERPRINT",
    ],
    control_ends: &[],
    ignored_steps: &[],
    after_ends: &[],
    study_steps: atacseq_study,
    sample_for_tag: atacseq_sample,
    numbers_replicates: true,
    group_tracks: true,
    checks_reads: true,
    prepare_reference: Some(super::run::prepare_atac_reference),
    shows_ready_tools: true,
    index: Index {
        tool: "BWA",
        dir: "bwa",
        param: "bwa_index",
        saved: "genome/index/bwa",
        version: bwa_version,
        receipt: sources::BWA_RECEIPT,
        step: "BWA_INDEX",
        build_bytes: index::BWA_BUILD_BYTES,
        build_seconds: index::BWA_BUILD_SECONDS,
        files: &[".amb", ".ann", ".bwt", ".pac", ".sa"],
        same_commit_only: false,
        shared: true,
        names_builder: true,
        save_reference_always: true,
        keep_while_running: true,
        waiting_stage: PipelineStage::WaitingForBwaIndex,
        waiting: Setup::WaitingForBwaIndex,
        building: Setup::BuildingBwaIndex,
        keeping: Setup::KeepingBwaIndex,
        disk_label: "Reference and BWA index",
    },
    server: Server {
        minimum_cores: 8,
        minimum_memory_bytes: 32_000_000_000,
        typical_free_bytes: 200_000_000_000,
        firm_minimum: false,
        results_room: (1, 4_000_000_000),
        work_room: (5, 1_000_000_000),
        filtered_annotation: true,
        estimate: atac::estimate,
    },
    counts: sandhill_proto::ATAC_COUNTS,
    multiqc: sandhill_proto::ATAC_MULTIQC,
    finish: super::run::atacseq_finish,
    after_failure: Some(super::run::atacseq_after_failure),
    alignments: super::atac_outputs::alignments,

    alignments_folder: "bwa",
};

/// nf-core/chipseq 2.2.0dev: BWA, each sample's MACS3 peaks against its
/// control, sharp or wide by what the antibody is against, the antibody's
/// merged peaks and their counts (`docs/design/chip-cut-plan.md`).
pub(crate) static CHIPSEQ: Pipeline = Pipeline {
    metro: Some(&super::map::CHIPSEQ),
    name: PipelineName::Chipseq,
    kind: GuidedKind::ChipCut,
    pin: &CHIP_PIN,
    process_prefix: "NFCORE_CHIPSEQ:",
    hand_over: HandOver::Peaks,
    title: "Find the ChIP-seq peaks",
    continue_label: "Continue Finding Peaks",
    script_settings: "nf-core's defaults",
    review_settings: "nf-core's default settings",
    needs_linux: "Find the peaks runs on Intel or AMD Linux servers. Choose a connected server that holds the reads.",
    load_failure: Some("Nextflow couldn't load the pinned ChIP-seq pipeline or its plugin."),
    sheet: files::chipseq_sheet,
    sheet_problems: chip::sheet_problems,
    settings: chipseq_settings,
    title_in_shell: true,
    strict_syntax: true,
    takes_gencode: false,
    classify: chip::classify,
    sample_ends: &[
        "MACS3_CALLPEAK",
        "PICARD_COLLECTMULTIPLEMETRICS",
        "PHANTOMPEAKQUALTOOLS",
        "DEEPTOOLS_PLOTFINGERPRINT",
        "UCSC_BEDGRAPHTOBIGWIG",
    ],
    control_ends: &[
        "PICARD_COLLECTMULTIPLEMETRICS",
        "PHANTOMPEAKQUALTOOLS",
        "UCSC_BEDGRAPHTOBIGWIG",
    ],
    ignored_steps: &[],
    after_ends: &[],
    study_steps: chipseq_study,
    sample_for_tag: atacseq_sample,
    numbers_replicates: true,
    group_tracks: false,
    checks_reads: true,
    prepare_reference: Some(super::run::prepare_chip_reference),
    shows_ready_tools: true,
    index: Index {
        tool: "BWA",
        dir: "bwa",
        param: "bwa_index",
        saved: "genome/index/bwa",
        version: bwa_version,
        receipt: sources::BWA_RECEIPT,
        step: "BWA_INDEX",
        build_bytes: index::BWA_BUILD_BYTES,
        build_seconds: index::BWA_BUILD_SECONDS,
        files: &[".amb", ".ann", ".bwt", ".pac", ".sa"],
        same_commit_only: false,
        shared: true,
        names_builder: true,
        save_reference_always: true,
        keep_while_running: true,
        waiting_stage: PipelineStage::WaitingForBwaIndex,
        waiting: Setup::WaitingForBwaIndex,
        building: Setup::BuildingBwaIndex,
        keeping: Setup::KeepingBwaIndex,
        disk_label: "Reference and BWA index",
    },
    server: Server {
        minimum_cores: 8,
        minimum_memory_bytes: 32_000_000_000,
        typical_free_bytes: 150_000_000_000,
        firm_minimum: false,
        // Measured on ENCODE's CTCF (2026-12-08): the results 6.1 times the
        // reads, the work folder 9.6 times, deepTools' matrices among them.
        results_room: (7, 4_000_000_000),
        work_room: (10, 1_000_000_000),
        filtered_annotation: true,
        estimate: chip::estimate,
    },
    counts: sandhill_proto::ATAC_COUNTS,
    multiqc: sandhill_proto::CHIP_MULTIQC,
    finish: super::run::chipseq_finish,
    after_failure: Some(super::run::chipseq_after_failure),
    alignments: super::atac_outputs::alignments,
    alignments_folder: "bwa",
};

/// nf-core/cutandrun 3.3.0dev: Bowtie2, each sample's SEACR peaks against
/// its IgG (or its strongest 5% without one), the antibody's peaks merged
/// across every sample and counted by Sandhill (`docs/design/chip-cut-plan.md`,
/// sections 4 to 10).
pub(crate) static CUTANDRUN: Pipeline = Pipeline {
    metro: Some(&super::map::CUTANDRUN),
    name: PipelineName::Cutandrun,
    kind: GuidedKind::ChipCut,
    pin: &CUT_PIN,
    process_prefix: "NFCORE_CUTANDRUN:",
    hand_over: HandOver::Peaks,
    title: "Find the CUT&RUN and CUT&Tag peaks",
    continue_label: "Continue Finding Peaks",
    script_settings: "nf-core's defaults",
    review_settings: "nf-core's default settings",
    needs_linux: "Find the peaks runs on Intel or AMD Linux servers. Choose a connected server that holds the reads.",
    load_failure: Some("Nextflow couldn't load the pinned CUT&RUN pipeline or its plugin."),
    sheet: cutrun::sheet,
    sheet_problems: cutrun::sheet_problems,
    settings: cutandrun_settings,
    title_in_shell: true,
    strict_syntax: true,
    takes_gencode: false,
    classify: cutrun::classify,
    sample_ends: &[
        "AWK_NAME_PEAK_BED",
        "DEEPTOOLS_PLOTFINGERPRINT",
        "UCSC_BEDGRAPHTOBIGWIG",
    ],
    control_ends: &["DEEPTOOLS_PLOTFINGERPRINT", "UCSC_BEDGRAPHTOBIGWIG"],
    ignored_steps: cutrun::IGNORED_STEPS,
    after_ends: cutrun::AFTER_ENDS,
    study_steps: cutandrun_study,
    sample_for_tag: cutrun::sample_for_tag,
    numbers_replicates: true,
    group_tracks: false,
    checks_reads: true,
    prepare_reference: Some(super::run::prepare_cut_reference),
    shows_ready_tools: true,
    index: Index {
        tool: "Bowtie2",
        dir: "bowtie2",
        param: "bowtie2",
        saved: "00_genome/index/bowtie2",
        version: bowtie2_version,
        receipt: sources::BOWTIE2_RECEIPT,
        step: "BOWTIE2_BUILD_TARGET",
        build_bytes: index::BOWTIE2_BUILD_BYTES,
        build_seconds: index::BOWTIE2_BUILD_SECONDS,
        files: &[
            ".1.bt2",
            ".2.bt2",
            ".3.bt2",
            ".4.bt2",
            ".rev.1.bt2",
            ".rev.2.bt2",
        ],
        same_commit_only: false,
        shared: true,
        names_builder: true,
        save_reference_always: true,
        keep_while_running: true,
        waiting_stage: PipelineStage::WaitingForBowtie2Index,
        waiting: Setup::WaitingForBowtie2Index,
        building: Setup::BuildingBowtie2Index,
        keeping: Setup::KeepingBowtie2Index,
        disk_label: "Reference and Bowtie2 index",
    },
    server: Server {
        minimum_cores: 8,
        minimum_memory_bytes: 32_000_000_000,
        typical_free_bytes: 100_000_000_000,
        firm_minimum: false,
        // Measured on phase 3's runs (2026-12-09): the work folder 21.0 GB
        // for the CUT&Tag tutorial's 0.41 GB of reads, 58.3 GB for CTCF's
        // 3.29 GB and 62.3 GB with E. coli named, about 13 times the reads
        // and 16 GB more (the genome unpacked and prepared in every run),
        // the spike-in's files beside; the alignments 0.66 to 1.02 times
        // the reads, the tracks and peaks 3% to 9% of them, with the
        // fragment files and reports beside. No IGV genome copy is kept.
        results_room: (2, 1_000_000_000),
        work_room: (14, 17_000_000_000),
        filtered_annotation: true,
        estimate: cutrun::estimate,
    },
    counts: sandhill_proto::ATAC_COUNTS,
    multiqc: sandhill_proto::CUT_MULTIQC,
    finish: super::run::cutandrun_finish,
    after_failure: Some(super::run::cutandrun_after_failure),
    alignments: super::cutrun_outputs::alignments,
    alignments_folder: "02_alignment",
};

#[cfg(test)]
mod tests {
    use super::*;

    /// CUT&RUN's room covers each measured work folder (2026-12-09)
    /// without asking for a quarter more than it took.
    #[test]
    fn cut_and_runs_work_room_follows_the_measured_runs() {
        let (multiple, extra) = CUTANDRUN.server.work_room;
        for (reads, measured) in [
            (405_472_140_u64, 20_956_107_029_u64),
            (3_293_294_477, 58_347_127_496),
            (3_293_294_477, 62_264_005_982),
        ] {
            let room = reads * multiple + extra;
            assert!(room >= measured, "{room} for {measured}");
            assert!(room * 4 <= measured * 5, "{room} for {measured}");
        }
        let (multiple, extra) = CUTANDRUN.server.results_room;
        // The alignments alone: 0.41 GB and 2.18 GB.
        assert!(405_472_140 * multiple + extra > 2 * 413_492_367);
        assert!(3_293_294_477 * multiple + extra > 2 * 2_175_413_099);
    }

    #[test]
    fn every_record_is_found_by_its_kind_title_steps_and_release() {
        for pipeline in ALL {
            // CUT&RUN and CUT&Tag share ChIP-seq's Guide: the method picks.
            if pipeline.name != PipelineName::Cutandrun {
                assert_eq!(for_kind(pipeline.kind), Some(pipeline));
            }
            assert_eq!(for_title(pipeline.title), Some(pipeline));
            assert_eq!(
                for_process(&format!(
                    "{}PREPARE_GENOME:GUNZIP_FASTA",
                    pipeline.process_prefix
                )),
                pipeline
            );
        }
        assert_eq!(for_kind(GuidedKind::SingleCell), None);
        assert_eq!(for_kind(GuidedKind::ChipCut), Some(&CHIPSEQ));
        // CUT&RUN's Bowtie2 index is named for Bowtie2's version alone.
        assert_eq!(CUTANDRUN.index_name(), "bowtie2-2.4.4");
        assert_eq!(for_title("Count the reads"), None);
        assert_eq!(for_process("STAR_ALIGN"), &RNASEQ);
        // ATAC-seq and ChIP-seq share BWA's index; RNA-seq keeps STAR's.
        assert_eq!(ATACSEQ.index_name(), "bwa-0.7.19");
        assert_eq!(CHIPSEQ.index_name(), ATACSEQ.index_name());
        assert_ne!(RNASEQ.index_name(), ATACSEQ.index_name());
        assert!(
            CHIPSEQ
                .earlier_index_names()
                .contains(&"bwa-0.7.19-atacseq-2.2.0dev".to_owned())
        );
        let titles: std::collections::BTreeSet<_> =
            ALL.iter().map(|pipeline| pipeline.title).collect();
        assert_eq!(
            titles.len(),
            ALL.len(),
            "each record's jobs have their own title"
        );
    }
}
