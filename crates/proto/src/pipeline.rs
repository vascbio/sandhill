//! The full pipeline, nf-core/rnaseq, on one server (FASTQ phase 4a). The
//! daemon owns the review and the record; a job runs Nextflow so the run
//! outlives a connection or a daemon restart.

use serde::{Deserialize, Serialize};

use crate::{GuidedLeftOut, READS_COUNTS, ReadsReferenceAnalysis, ReadsReferenceFile};
use crate::{ReadsReferenceUsed, ReadsSpace, ReadsToolsPlan};

/// The rounded gene counts handed over from nf-core's Salmon table.
pub const PIPELINE_COUNTS: &str = "results/pipeline/gene_counts.tsv";
/// nf-core's `outdir`.
pub const PIPELINE_RESULTS: &str = "results/pipeline";
/// The four files the person owns, and Nextflow's launch folder.
pub const PIPELINE_FOLDER: &str = "pipeline";
pub const PIPELINE_SHEET: &str = "pipeline/samplesheet.csv";
pub const PIPELINE_PARAMS: &str = "pipeline/params.yaml";
pub const PIPELINE_LIMITS: &str = "pipeline/sandhill.config";
pub const PIPELINE_SCRIPT: &str = "pipeline/run-pipeline.sh";
pub const PIPELINE_MULTIQC: &str = "results/pipeline/multiqc/star_salmon/multiqc_report.html";

/// Whether a project-relative file is a count table Sandhill made from reads.
pub fn generated_counts(file: &str) -> bool {
    matches!(file, READS_COUNTS | PIPELINE_COUNTS | crate::ATAC_COUNTS)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PipelineName {
    #[serde(rename = "nf-core/rnaseq")]
    Rnaseq,
    #[serde(rename = "nf-core/atacseq")]
    Atacseq,
    #[serde(rename = "nf-core/chipseq")]
    Chipseq,
    #[serde(rename = "nf-core/cutandrun")]
    Cutandrun,
}

impl PipelineName {
    /// nf-core's name: `nf-core/chipseq`.
    pub const fn nf_core(self) -> &'static str {
        match self {
            Self::Rnaseq => "nf-core/rnaseq",
            Self::Atacseq => "nf-core/atacseq",
            Self::Chipseq => "nf-core/chipseq",
            Self::Cutandrun => "nf-core/cutandrun",
        }
    }

    /// The pipeline named this way, by nf-core's name.
    pub fn from_nf_core(name: &str) -> Option<Self> {
        [Self::Rnaseq, Self::Atacseq, Self::Chipseq, Self::Cutandrun]
            .into_iter()
            .find(|pipeline| pipeline.nf_core() == name)
    }

    /// It hands over peaks, their regions and counts.
    pub const fn peaks(self) -> bool {
        matches!(self, Self::Atacseq | Self::Chipseq | Self::Cutandrun)
    }

    /// The aligner whose index it builds once and Sandhill keeps.
    pub const fn index_tool(self) -> &'static str {
        match self {
            Self::Rnaseq => "STAR",
            Self::Atacseq | Self::Chipseq => "BWA",
            Self::Cutandrun => "Bowtie2",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineContainerKind {
    Apptainer,
    Singularity,
    Docker,
    /// Noticed but never used (it needs an administrator's setup).
    Podman,
}

impl PipelineContainerKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Apptainer => "Apptainer",
            Self::Singularity => "Singularity",
            Self::Docker => "Docker",
            Self::Podman => "Podman",
        }
    }

    /// nf-core's `-profile` for this system.
    pub fn profile(self) -> &'static str {
        match self {
            Self::Apptainer => "apptainer",
            Self::Singularity => "singularity",
            Self::Docker => "docker",
            Self::Podman => "podman",
        }
    }
}

/// A container system seen in the login shell the run will use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineContainer {
    pub kind: PipelineContainerKind,
    pub version: Option<String>,
    /// Where the login shell finds the program.
    pub path: String,
    /// Apptainer and Singularity run as the person. Docker only when this
    /// account may already use it without `sudo`. Podman never.
    pub usable: bool,
    /// Why a system seen is not used, in plain words.
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineContainers {
    /// The system the run uses: Apptainer, then Singularity, then Docker.
    pub chosen: Option<PipelineContainer>,
    /// Everything seen, usable or not, in the order checked.
    pub found: Vec<PipelineContainer>,
    /// The administrator line when nothing usable was found.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineOptions {
    /// Change…: Cores to use. Null keeps the rule (all but two, up to 16).
    #[serde(default)]
    pub cores: Option<u32>,
    /// If given, it must match the analysis's kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pipeline: Option<PipelineName>,
}

/// One tool image the pinned release uses, with its measured size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineImage {
    /// nf-core's steps that use it, e.g. `STAR_ALIGN`.
    pub steps: Vec<String>,
    /// Packages inside, e.g. `star=2.7.11b`.
    pub tools: Vec<String>,
    pub bytes: u64,
    /// Already in Sandhill's images folder (Apptainer and Singularity).
    pub ready: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineRelease {
    /// `nf-core/rnaseq`.
    pub name: String,
    /// `3.28.0`.
    pub release: String,
    /// The exact commit the run uses.
    pub commit: String,
    pub nextflow_minimum: String,
    pub plugins: Vec<String>,
    pub star_version: String,
    pub salmon_version: String,
    /// "nf-core's default settings".
    pub settings: String,
    pub images: Vec<PipelineImage>,
    pub image_bytes: u64,
    /// Bytes of images still to fetch (0 with Docker, whose store is its own).
    pub image_download_bytes: u64,
    /// Null with Docker: its images stay in Docker's own store.
    pub images_folder: Option<String>,
    /// Room the container system needs beside the images while it
    /// converts the images given by a Docker address, the first time
    /// (Juanjose, 2026-12-08, Q1009: never in /tmp).
    #[serde(default)]
    pub scratch_bytes: u64,
    /// Whether Nextflow already has this commit (no fetch needed).
    pub fetched: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineStarIndexState {
    /// Kept in the reference folder; this run passes `--star_index`.
    Kept,
    /// This run builds it with `--save_reference`, then Sandhill keeps it.
    BuiltByThisRun,
    /// Another analysis on this server is building it now: this run waits
    /// for it, then uses it.
    BuildingElsewhere,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineStarIndex {
    pub state: PipelineStarIndexState,
    /// `<release folder>/star-<STAR>-rnaseq-<release>`.
    pub folder: String,
    pub star_version: String,
    pub bytes: Option<u64>,
    pub built_on: Option<String>,
    /// Estimates until a real run measures them.
    pub build_bytes: u64,
    pub build_seconds: u64,
    /// While another analysis's run builds it: that analysis's name.
    #[serde(default)]
    pub builder: Option<String>,
}

/// The reference the run aligns to: the genome FASTA and GTF in the
/// quick count's release folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineReference {
    /// The release's reference choice (the full index's pins), for the
    /// organism name, provider, release and genome.
    pub reference: ReadsReferenceUsed,
    /// The release folder.
    pub folder: String,
    /// The genome FASTA and the GTF, with `ready` for the checked ones.
    pub files: Vec<ReadsReferenceFile>,
    pub download_bytes: u64,
    pub copy_bytes: u64,
    /// GENCODE: the run passes `gencode: true`.
    pub gencode: bool,
    pub star_index: PipelineStarIndex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineProblemKind {
    /// Not Intel/AMD Linux.
    System,
    Cores,
    Memory,
    /// A disk lacks room: Free Up Space, or Change… where the work folder goes.
    Disk,
    /// No usable Apptainer, Singularity or Docker: the administrator line.
    Containers,
    /// sandhill-nextflow can't be made here.
    Tools,
    /// The reference can't be used (transcripts only, folder not writable).
    Reference,
    /// The samples or files don't suit nf-core (a name it refuses).
    Samples,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineProblem {
    pub kind: PipelineProblemKind,
    pub text: String,
}

/// A file Sandhill writes into the analysis, shown behind Show the Files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineFile {
    /// Project-relative.
    pub path: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PipelinePlan {
    /// An approval for this project on this daemon. Null when the server
    /// can't run the pipeline; then `problems` says why.
    pub review: Option<String>,
    pub options: PipelineOptions,
    pub device_cores: u32,
    pub memory_bytes: Option<u64>,
    pub minimum_cores: u32,
    pub minimum_memory_bytes: u64,
    /// About 500 GB for a typical study: shown with the server's line.
    pub typical_free_bytes: u64,
    pub cores_to_use: u32,
    /// The server's memory less 8 GB, the most any step may use.
    pub memory_to_use_bytes: u64,
    pub scheduler: Option<String>,
    pub containers: PipelineContainers,
    /// sandhill-nextflow (Nextflow and Java), the same shape as sandhill-rnaseq's.
    pub tools: ReadsToolsPlan,
    pub pipeline: PipelineRelease,
    pub reference: PipelineReference,
    /// Where Nextflow's work folder goes for this analysis.
    pub work_folder: String,
    /// One row per disk with its purposes and the settled reserve.
    pub space: Vec<ReadsSpace>,
    /// Nextflow and Java, a missing genome, and images still to fetch.
    pub download_bytes: u64,
    pub estimated_seconds: Option<u64>,
    pub problems: Vec<PipelineProblem>,
    pub files: Vec<PipelineFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atac: Option<crate::AtacReview>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineStage {
    #[default]
    NotStarted,
    InstallingNextflow,
    DownloadingGenome,
    WaitingForStarIndex,
    WaitingForBwaIndex,
    WaitingForBowtie2Index,
    /// Nextflow is starting: fetching the pipeline, its plugins, its images.
    Starting,
    Running,
    /// Keeping the STAR index, rounding the counts, reading the quality files.
    HandingOver,
    Done,
    Stopped,
    Failed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineSampleStage {
    #[default]
    Waiting,
    /// nf-core's file check, merging lanes, guessing the strandedness.
    Checking,
    Trimming,
    Aligning,
    Counting,
    Filtering,
    FindingPeaks,
    MeasuringQuality,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PipelineSampleProgress {
    pub name: String,
    pub stage: PipelineSampleStage,
    /// A step ran out of memory and nf-core is trying it again with more.
    pub retrying: bool,
    pub paired: bool,
    /// Read pairs (reads for single-end) after the file check, once known.
    pub reads: Option<u64>,
    /// STAR's uniquely aligned share, 0 to 100, once known.
    pub percent_aligned: Option<f64>,
    /// Steps reused from an earlier attempt by Continue Counting.
    pub reused_steps: usize,
    /// The failure for this sample, in plain words.
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atac: Option<crate::AtacSampleProgress>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineStepState {
    #[default]
    Waiting,
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineStudyStep {
    /// Adding up the counts (tximport).
    AddingUpCounts,
    GroupTracks,
    ConsensusRegions,
    /// Comparing the samples (DESeq2's sample plots).
    ComparingSamples,
    /// Making the report (MultiQC).
    MakingReport,
    /// CUT&RUN and CUT&Tag: Sandhill counts the fragments in the merged
    /// peaks once nf-core has ended (plan section 10, Q983).
    CountingFragments,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineStudyRow {
    pub step: PipelineStudyStep,
    pub state: PipelineStepState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineSetupStep {
    InstallingNextflow,
    DownloadingGenome,
    WaitingForStarIndex,
    WaitingForBwaIndex,
    FetchingPipeline,
    /// "Getting the tools' images: 3.1 GB of about 7 GB".
    GettingImages,
    PreparingReference,
    /// Building the STAR index, once on this server.
    BuildingStarIndex,
    /// Moving the built index into the reference folder.
    KeepingStarIndex,
    BuildingBwaIndex,
    KeepingBwaIndex,
    WaitingForBowtie2Index,
    BuildingBowtie2Index,
    KeepingBowtie2Index,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineSetupLine {
    pub step: PipelineSetupStep,
    pub state: PipelineStepState,
    pub bytes: Option<u64>,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineFailureKind {
    /// A step ran out of memory even after nf-core's retry.
    Memory,
    /// Sandhill stopped the run before the work folder's disk filled.
    Disk,
    /// nf-core's file check refused a sample's reads.
    DamagedFastq,
    /// Any other step failed; nf-core let running steps finish, then stopped.
    StepFailed,
    /// A sample aligned too little and nf-core left it out of the counts.
    LowMapping,
    TooFewReads,
    NoPeaks,
    GroupTrackMemory,
    /// MACS3 couldn't work out a weak single-end sample's fragment length
    /// (nf-core/chipseq issue 524).
    FragmentLength,
    /// No read of a sample was left after aligning: its reads are too short
    /// for BWA.
    NoReadsAligned,
    /// The container system wouldn't start the tools for this account.
    Containers,
    /// The pipeline, a plugin or an image couldn't be fetched.
    Network,
    /// Nextflow or Java missing or changed.
    Tools,
    /// The server restarted or the session ended.
    Restarted,
    /// The reference couldn't be prepared (folder, download, checksum).
    Reference,
    /// CUT&RUN and CUT&Tag: Sandhill's count of the fragments in the
    /// merged peaks failed after nf-core ended.
    CountFailed,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineAction {
    UseQuickCount,
    OtherServer,
    FreeSpace,
    Continue,
    ReplaceFastq,
    LeaveOut,
    ShowStepLog,
    ChangeOrganism,
    GoOn,
    TryAgain,
    RepairTools,
    ShowLog,
    AskAdministrator,
    ChangeReferenceFolder,
    ContinueWithoutGroupTracks,
    /// Tells MACS3 the failed sample's fragments are 200 bases long and
    /// finds its peaks again (Q1008: that sample only).
    ContinueWithFragmentLength,
    /// A control's file is damaged: choose another control in Your reads.
    ChooseControl,
    /// The server couldn't download a reference file: Download on This
    /// Mac and Send.
    DownloadAndSend,
    /// Runs Sandhill's count of the fragments in the peaks again.
    CountAgain,
    /// CUT&RUN and CUT&Tag with too few spike-in reads: finds the peaks
    /// again with each sample's own size, reusing the alignments.
    FindPeaksBySampleSize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineFailure {
    pub kind: PipelineFailureKind,
    pub sample: Option<String>,
    /// nf-core's step, e.g. `STAR_ALIGN`.
    pub step: Option<String>,
    /// The tool's name, e.g. `STAR`.
    pub tool: Option<String>,
    pub message: String,
    pub advice: String,
    pub actions: Vec<PipelineAction>,
    /// The failed step's own log in the work folder, for Show the Step's Log.
    pub step_log: Option<String>,
    /// The file the failure is about, where Sandhill can name it: a damaged
    /// FASTQ file as the sheet names it, or a reference download.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// What exactly went wrong, when Sandhill can tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<PipelineFailureReason>,
    /// The tool's image that couldn't be fetched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineFailureReason {
    /// The compressed file ends early: probably not copied completely.
    Truncated,
    /// A read is broken inside the file, or it ends in the middle of one.
    Damaged,
    /// The file holds no FASTQ reads.
    NotFastq,
    /// Read 1 and read 2 have different read names.
    PairNames,
    /// The two files have different numbers of reads.
    PairLengths,
    /// The registry stopped answering before the image arrived.
    RegistryTimeout,
    /// The server couldn't reach the registry at all.
    RegistryUnreachable,
    /// The registry refused the image.
    RegistryRefused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineOutputKind {
    /// `<sample>.markdup.sorted.bam`.
    Alignment,
    /// Its `.bai` index.
    AlignmentIndex,
    /// Coverage for a genome browser.
    Coverage,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineOutputFile {
    /// Project-relative.
    pub path: String,
    pub sample: Option<String>,
    pub kind: PipelineOutputKind,
    pub bytes: u64,
}

/// The alignments nf-core keeps: one BAM per sample with its index, and
/// the bigWig coverage files. They open in a genome browser such as IGV.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineAlignments {
    /// Project-relative folder (`results/pipeline/star_salmon`).
    pub folder: String,
    pub files: Vec<PipelineOutputFile>,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineWorkFolder {
    pub path: String,
    /// Measured, or null while a delete or the run is going on.
    pub bytes: Option<u64>,
    pub inside_analysis: bool,
    /// A delete job is removing it now.
    pub deleting: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineDeleteKind {
    WorkFolder,
    Alignments,
}

/// What a Delete asked in its row removes. Pass `review` back to confirm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineDeletePlan {
    pub review: Option<String>,
    pub kind: PipelineDeleteKind,
    /// Absolute paths.
    pub paths: Vec<String>,
    pub bytes: u64,
    /// The one line on what happens after, e.g. that Continue Counting
    /// won't be possible.
    pub consequence: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PipelineRunState {
    pub stage: PipelineStage,
    pub terminal: Option<String>,
    /// The worker can write its final stage before the job actually exits.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub terminal_running: bool,
    pub started_at: Option<u64>,
    pub elapsed_seconds: u64,
    /// Only once samples have finished.
    pub estimated_remaining_seconds: Option<u64>,
    pub completed_samples: usize,
    pub samples: Vec<PipelineSampleProgress>,
    pub study: Vec<PipelineStudyRow>,
    /// Setting-up lines, only those that apply.
    pub setup: Vec<PipelineSetupLine>,
    pub message: Option<String>,
    pub failures: Vec<PipelineFailure>,
    pub can_continue: bool,
    /// Steps reused from an earlier attempt.
    pub reused_steps: usize,
    /// `results/pipeline/gene_counts.tsv` once handed over.
    pub counts: Option<String>,
    /// The analysis's count table is this one (else a second count, 4b).
    pub counts_in_use: bool,
    /// Samples missing from nf-core's table, named.
    pub missing_samples: Vec<String>,
    pub multiqc_report: Option<String>,
    pub alignments: Option<PipelineAlignments>,
    pub work_folder: Option<PipelineWorkFolder>,
    pub left_out: Vec<GuidedLeftOut>,
    /// The kept STAR index this analysis used or built.
    pub star_index: Option<String>,
    /// While waiting for the STAR index: the analysis whose run builds it.
    #[serde(default)]
    pub star_builder: Option<String>,
    /// When this analysis's run built the kept STAR index, and how long
    /// STAR took (its trace's time).
    #[serde(default)]
    pub star_built_on: Option<String>,
    #[serde(default)]
    pub star_build_seconds: Option<u64>,
    /// As the quick count's: samples to name groups for in Your samples
    /// now; once counted, the columns of the handed-over table.
    #[serde(default)]
    pub assignment_samples: Vec<String>,
    /// While true, save the groups and wait to check the counts.
    #[serde(default)]
    pub assignments_wait_for_counts: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atac: Option<crate::AtacProgress>,
    /// The metro map's stations (`docs/design/metro-map-plan.md`, phase
    /// 1): only for a pipeline Sandhill has a map of, once it has started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<PipelineMap>,
}

impl PipelineRunState {
    /// The samples' rows done and in all, without the controls; and the
    /// controls' apart, when the run has any (ChIP-seq, CUT&RUN and
    /// CUT&Tag: the run page's top line, Recent and the notification,
    /// Q1251).
    pub fn samples_and_controls(&self) -> ((usize, usize), Option<(usize, usize)>) {
        let control = |row: &&PipelineSampleProgress| {
            row.atac
                .as_ref()
                .is_some_and(|atac| atac.sample.assignment.is_control())
        };
        let (controls, samples): (Vec<_>, Vec<_>) = self.samples.iter().partition(control);
        if controls.is_empty() {
            return ((self.completed_samples, self.samples.len()), None);
        }
        let done = |rows: &[&PipelineSampleProgress]| {
            rows.iter()
                .filter(|row| row.stage == PipelineSampleStage::Done)
                .count()
        };
        (
            (done(&samples), samples.len()),
            Some((done(&controls), controls.len())),
        )
    }
}

/// The metro map of a run: each station's state, joined by its id to the
/// map file the app carries, drawn only when `commit` is that file's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PipelineMap {
    /// `nf-core/rnaseq`.
    pub pipeline: String,
    /// `3.28.0`.
    pub release: String,
    /// The pinned commit the map file was made from.
    pub commit: String,
    /// nf-core's line this run takes: `star_salmon`; for nf-core/atacseq the
    /// samples' line, `samples`.
    pub line: String,
    /// Other lines this run takes, drawn in their own colour: nf-core/atacseq's
    /// groups' line, `groups`, when a group's replicates are merged.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more_lines: Vec<String>,
    /// The stations this run stops at or passes, and any other a step of
    /// the run landed on. A station not listed is not in this run.
    pub stations: Vec<PipelineStation>,
    /// Steps of the run with no place on the map (a newer release's step,
    /// a setting nobody foresaw): the map leaves them out and says so.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unplaced: Vec<PipelineUnplaced>,
    /// The method a pipeline that serves two ran for: nf-core/cutandrun
    /// runs CUT&RUN and CUT&Tag alike, so its map is the same for both and
    /// its legend names which (metro map plan, phase 5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<crate::ChipMethod>,
}

/// One station of the map in this run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineStation {
    /// The map file's station id: `star`.
    pub id: String,
    pub route: PipelineStationRoute,
    pub state: PipelineStationState,
    /// Samples (or, for a station of the whole study, the one study) with
    /// every task here finished, kept ones included.
    pub done: u32,
    /// Samples the station serves, or 1 for the study's.
    pub total: u32,
    /// Samples with a task of the station running now.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub running: u32,
    /// Samples whose tasks here were all kept from an earlier attempt.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub reused: u32,
    /// Samples whose task here failed for good.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failed: Vec<String>,
    /// A sample's task here is being tried again (out of memory).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub retrying: bool,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Whether the run stops at a station, passes it, or takes another line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineStationRoute {
    /// On this run's line and run.
    Stop,
    /// On this run's line, skipped by its settings.
    Pass,
    /// On another line.
    Off,
}

/// A station's look (`docs/design/metro-map-plan.md`, section 3), in the
/// order that wins: failed, then running, done or part done, waiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineStationState {
    /// Another line's, or one this run's settings skip.
    NotInRun,
    /// On the route, no task yet.
    Waiting,
    /// A task runs now (or is being tried again).
    Running,
    /// Some samples done, none running here now.
    PartDone,
    /// Every sample's tasks finished.
    Done,
    /// Every sample's tasks were kept from an earlier attempt.
    Reused,
    /// A task failed for good.
    Failed,
}

/// One station's samples, for its popup (`docs/design/metro-map-plan.md`,
/// phase 2: the second ask, made when a station is clicked).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PipelineStationDetail {
    /// The map file's station id.
    pub id: String,
    /// One row per sample the station serves, in the sheet's order, or one
    /// for the study (its `sample` empty).
    pub rows: Vec<PipelineStationRow>,
    /// The work folder was deleted: the steps' logs went with it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub logs_gone: bool,
}

/// A sample at a station: its state there, how long its steps there took
/// (or have run so far), and its step's own log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineStationRow {
    /// The sample; empty for the study's one row.
    pub sample: String,
    pub state: PipelineStationRowState,
    /// Seconds: the steps' own time once ended, the time so far while one
    /// runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u64>,
    /// The step's `.command.log` in the work folder, while it is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
}

/// A sample's state at one station.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineStationRowState {
    Waiting,
    Running,
    /// nf-core tries it again (out of memory).
    TryingAgain,
    Done,
    /// Kept from an earlier attempt.
    Reused,
    Failed,
    /// Stop ended it before it finished.
    Stopped,
}

/// A step of the run the map has no place for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineUnplaced {
    /// Its last part: `SAMTOOLS_NEWSTEP`.
    pub name: String,
    pub state: PipelineStepState,
}

/// Change… where the work folder goes, remembered per server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineWorkFolders {
    /// Null: inside each analysis (`pipeline/work`).
    pub folder: Option<String>,
    pub free_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineStarIndexEntry {
    pub reference: ReadsReferenceUsed,
    pub folder: String,
    /// The aligner: empty for STAR; `BWA` for the index Bulk ATAC-seq and
    /// ChIP-seq share (Juanjose, 2026-12-08, Q1011).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tool: String,
    /// The aligner's version (STAR's, or BWA's).
    pub star_version: String,
    /// `nf-core/rnaseq 3.28.0`.
    pub pipeline: String,
    pub bytes: u64,
    pub built_on: String,
    pub in_use: bool,
    pub analyses: Vec<ReadsReferenceAnalysis>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineStorageFolder {
    pub folder: String,
    pub bytes: u64,
    pub files: usize,
    pub in_use: bool,
    /// The analyses whose full pipeline uses it ("used by …").
    #[serde(default)]
    pub analyses: Vec<ReadsReferenceAnalysis>,
    /// The pipelines and versions it holds or serves, in Sandhill's order
    /// ("nf-core/cutandrun 3.3.0dev"): Nextflow's folder the ones it
    /// fetched, the images folder those of the analyses that use it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub releases: Vec<String>,
}

/// A work folder Sandhill made on another disk for an analysis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineWorkFolderEntry {
    pub folder: String,
    /// The analysis it belongs to, and its name when it can be read.
    pub project: String,
    pub name: Option<String>,
    /// Measured when Nextflow last ended.
    pub bytes: Option<u64>,
    pub in_use: bool,
}

/// The pipeline's rows in Sandhill's Files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineStorage {
    pub star_indexes: Vec<PipelineStarIndexEntry>,
    /// The tools' images (Apptainer, Singularity), beside the references.
    pub images: Option<PipelineStorageFolder>,
    /// Nextflow's copies of the nf-core pipelines and their plugins.
    pub pipelines: Option<PipelineStorageFolder>,
    /// Work folders on another disk (Change…); those inside an analysis
    /// are part of it.
    #[serde(default)]
    pub work_folders: Vec<PipelineWorkFolderEntry>,
    /// The Signal tab's gene files, one per reference release
    /// (`docs/design/done/genome-browser-plan.md`, sections 4 and 7).
    #[serde(default)]
    pub gene_files: Vec<PipelineGeneFileEntry>,
}

/// A gene file the Signal tab made from a release's annotation, kept in
/// the release folder's `signal-genes`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineGeneFileEntry {
    /// `<release>/signal-genes`.
    pub folder: String,
    /// What it was made from, "GENCODE 50".
    pub label: String,
    pub bytes: u64,
    pub built_on: String,
    /// Being made now: Remove waits for it.
    #[serde(default)]
    pub making: bool,
    /// The ATAC-seq analyses whose Signal reads it ("used by …"); the app
    /// keeps Remove from it while one has its Signal tab open.
    #[serde(default)]
    pub analyses: Vec<ReadsReferenceAnalysis>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PipelineStorageItem {
    StarIndex {
        folder: String,
    },
    Images {
        folder: String,
    },
    Pipelines {
        folder: String,
    },
    /// Deleted by a job, as from the analysis.
    WorkFolder {
        folder: String,
    },
    /// The Signal tab's gene file; the next Signal made after it makes it
    /// again (about ten seconds for human).
    GeneFile {
        folder: String,
    },
}

/// The pipeline's record in `analysis.json`, for the methods and Continue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedPipeline {
    pub name: String,
    pub release: String,
    pub commit: String,
    pub nextflow_version: String,
    pub java_version: String,
    pub container: Option<PipelineContainer>,
    pub reference: ReadsReferenceUsed,
    pub gencode: bool,
    /// The kept STAR index folder this run used or built.
    pub star_index: Option<String>,
    pub star_built_here: bool,
    /// `results/pipeline/gene_counts.tsv` once handed over.
    pub counts: Option<String>,
    /// Samples in the handed-over table.
    pub samples: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atac: Option<crate::GuidedAtacPipeline>,
}

// ---- Two counts in one analysis (FASTQ phase 4b) --------------------------

/// Where the comparison's tables and figure are saved.
pub const COMPARE_FOLDER: &str = "results/compare";

/// One way's card in the comparison.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadsCompareWay {
    pub route: crate::ReadsRoute,
    /// How long counting took.
    pub elapsed_seconds: Option<u64>,
    /// Genes and samples in its table.
    pub genes: usize,
    pub samples: Vec<String>,
    /// Your samples and the steps after it read this table.
    pub in_use: bool,
}

/// One sample both ways.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadsCompareSample {
    pub sample: String,
    pub paired: bool,
    /// Read pairs (reads for single-end) before trimming.
    pub reads: Option<u64>,
    pub kept_quick: Option<f64>,
    pub kept_pipeline: Option<f64>,
    /// The quick count's share counted, beside the full pipeline's share
    /// uniquely aligned.
    pub counted_quick: Option<f64>,
    pub aligned_pipeline: Option<f64>,
    /// Salmon's library type codes, e.g. `ISR`.
    pub library_quick: Option<String>,
    pub library_pipeline: Option<String>,
    /// Pearson's correlation of the two counts' logs, log2(count + 1), over
    /// the genes in both tables that either counts in this sample.
    pub correlation: Option<f64>,
}

/// Why a gene's two counts differ, where Sandhill can tell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReadsDifferReason {
    /// The quick count shares its reads with its copies on alternative
    /// versions of this chromosome (sequences only its annotation has).
    Copies { chromosome: String },
}

/// A gene whose two counts differ most.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadsCompareGene {
    pub gene_id: String,
    pub gene_name: String,
    /// Mean counts over the samples in both tables.
    pub quick_mean: f64,
    pub pipeline_mean: f64,
    pub reason: Option<ReadsDifferReason>,
}

/// The two tables gene by gene.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadsCompareGenes {
    pub quick: usize,
    pub pipeline: usize,
    pub both: usize,
    pub only_quick: usize,
    /// Of those, the genes on sequences the full pipeline's genome doesn't
    /// have: the genome's patches and alternative versions. Null when the
    /// annotation couldn't be read.
    pub only_quick_off_genome: Option<usize>,
    pub only_pipeline: usize,
    /// The lowest and highest of the samples' correlations.
    pub correlation_low: Option<f64>,
    pub correlation_high: Option<f64>,
    /// Genes that differ most are picked among those with a mean of at
    /// least this many counts either way.
    pub floor: f64,
}

/// One comparison Find changed genes makes, counted both ways.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadsCompareComparison {
    /// The output table's name, e.g. `gene_counts_KO_vs_WT`.
    pub name: String,
    /// The groups compared, e.g. "KO against WT", when the request says.
    pub label: Option<String>,
    pub both: usize,
    pub only_quick: usize,
    pub only_pipeline: usize,
    /// Of the genes found one way only, those that missed the other way
    /// narrowly: an adjusted p under twice the cut-off and a fold change
    /// within a quarter of the cut-off's.
    pub near_cutoff: usize,
    /// Pearson's correlation of the log2 fold changes of the genes found
    /// both ways.
    pub fold_change_correlation: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadsCompareChanged {
    pub comparisons: Vec<ReadsCompareComparison>,
    /// The samples both runs used: those in both tables.
    pub samples: Vec<String>,
    /// DESeq2, edgeR or limma-voom, as Find changed genes chose.
    pub method: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ReadsCompareChangedState {
    /// Find changed genes hasn't run yet: there are no groups and settings
    /// to use.
    WaitingForSettings,
    /// Ready to run on both tables (not run, or the tables or settings
    /// changed since).
    Ready,
    Running {
        started_at: Option<u64>,
    },
    Done,
    Failed {
        message: String,
    },
}

/// Both counts, side by side, at the end of Read quality.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadsComparison {
    pub quick: ReadsCompareWay,
    pub pipeline: ReadsCompareWay,
    pub samples: Vec<ReadsCompareSample>,
    pub genes: ReadsCompareGenes,
    /// Each gene's mean count both ways, when R could draw it.
    pub figure: Option<crate::GuidedFigure>,
    pub figure_note: Option<String>,
    pub differ: Vec<ReadsCompareGene>,
    /// Samples counted one way only: in the full pipeline's table but not
    /// the quick count's, and the other way round.
    pub only_pipeline_samples: Vec<String>,
    pub only_quick_samples: Vec<String>,
    /// The quick count's index: with the genome as a decoy, or transcripts
    /// only.
    pub quick_index: Option<crate::ReadsIndex>,
    /// The tools' versions: fastp's and Salmon's in the quick count, the
    /// pinned release (`nf-core/rnaseq 3.28.0`) and its Salmon.
    pub quick_fastp: Option<String>,
    pub quick_salmon: Option<String>,
    pub pipeline_release: String,
    pub pipeline_salmon: Option<String>,
    /// The reference both counted against: "GENCODE 50".
    pub reference: Option<String>,
    pub changed_state: ReadsCompareChangedState,
    pub changed: Option<ReadsCompareChanged>,
    /// Project-relative files saved in `results/compare/`.
    pub files: Vec<String>,
    /// The tick: the report adds a paragraph on the comparison.
    pub in_report: bool,
}
