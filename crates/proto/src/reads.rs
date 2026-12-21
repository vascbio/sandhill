//! Read counting on the device that holds the FASTQ files.

use serde::{Deserialize, Serialize};

use crate::{
    GuidedFigure, GuidedLeftOut, GuidedOutcome, GuidedPipeline, PlannedPackage, SetupStep,
};

pub const READS_COUNTS: &str = "results/reads/gene_counts.tsv";
pub const READS_SHEET: &str = "data/reads.csv";
pub const READS_SCRIPT: &str = "count-reads.sh";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsOrganism {
    Human,
    Mouse,
    Other,
}

impl ReadsOrganism {
    pub fn name(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Mouse => "mouse",
            Self::Other => "other organism",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsFile {
    /// Path on the counting device.
    pub path: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsLane {
    pub lane: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    pub read1: ReadsFile,
    pub read2: Option<ReadsFile>,
}

impl ReadsLane {
    pub fn files(&self) -> impl Iterator<Item = &ReadsFile> {
        std::iter::once(&self.read1).chain(self.read2.as_ref())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsSample {
    /// Unique library name used by the counter and its job log.
    pub name: String,
    pub included: bool,
    pub lanes: Vec<ReadsLane>,
    /// Shared biological sample name for separately counted single-cell libraries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kit: Option<ReadsKit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_cells: Option<u32>,
    /// Bulk RNA-seq: the experiment the sample is in, when one reads folder
    /// holds several (`docs/design/experiment-groups-plan.md`). None in a
    /// folder of one experiment, and for a sample in no experiment when
    /// others have one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub experiment: Option<String>,
}

impl ReadsSample {
    pub fn sample_name(&self) -> &str {
        self.sample_name.as_deref().unwrap_or(&self.name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsKit {
    TenxV2,
    TenxV3,
    TenxV4,
    TenxV25Prime,
    TenxV35Prime,
}

impl ReadsKit {
    pub const ALL: [Self; 5] = [
        Self::TenxV2,
        Self::TenxV3,
        Self::TenxV4,
        Self::TenxV25Prime,
        Self::TenxV35Prime,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::TenxV2 => "10x 3′ v2",
            Self::TenxV3 => "10x 3′ v3 / v3.1",
            Self::TenxV4 => "10x 3′ v4",
            Self::TenxV25Prime => "10x 5′ v1 / v2",
            Self::TenxV35Prime => "10x 5′ v3",
        }
    }

    pub fn chemistry(self) -> &'static str {
        match self {
            Self::TenxV2 => "10xv2",
            Self::TenxV3 => "10xv3",
            Self::TenxV4 => "10xv4-3p",
            Self::TenxV25Prime => "10xv2-5p",
            Self::TenxV35Prime => "10xv3-5p",
        }
    }

    pub fn read1_letters(self) -> usize {
        match self {
            Self::TenxV2 | Self::TenxV25Prime => 26,
            Self::TenxV3 | Self::TenxV4 | Self::TenxV35Prime => 28,
        }
    }

    pub fn barcode_kit(self) -> Self {
        match self {
            Self::TenxV25Prime => Self::TenxV2,
            kit => kit,
        }
    }

    pub fn barcode_name(self) -> &'static str {
        match self {
            Self::TenxV2 | Self::TenxV25Prime => "737K-august-2016",
            Self::TenxV3 => "3M-february-2018",
            Self::TenxV4 => "3M-3pgex-may-2023",
            Self::TenxV35Prime => "3M-5pgex-jan-2023",
        }
    }

    pub fn barcode_label(self) -> &'static str {
        match self.barcode_kit() {
            Self::TenxV2 => "10x 3′ v2 and 5′ v1 / v2",
            kit => kit.label(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsBarcodeList {
    pub kit: ReadsKit,
    pub name: String,
    pub url: String,
    pub sha256: String,
    pub bytes: u64,
    pub ready: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadsKitEvidence {
    pub kit: Option<ReadsKit>,
    pub read1_letters: usize,
    pub percent_valid_barcodes: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsExcluded {
    pub file: ReadsFile,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsLayout {
    Empty,
    SingleEnd,
    PairedEnd,
    Mixed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsFound {
    pub folder: String,
    pub samples: Vec<ReadsSample>,
    pub excluded: Vec<ReadsExcluded>,
    pub layout: ReadsLayout,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReadsSheet {
    /// The FASTQ paths are relative to the sheet or absolute on this device.
    NfCore { samples: Vec<ReadsSample> },
    /// Columns other than the sample name are labels. The UI confirms any
    /// matches it guesses. Supply the confirmed labels to Your samples.
    Conditions {
        samples: Vec<String>,
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsSelection {
    pub organism: ReadsOrganism,
    pub samples: Vec<ReadsSample>,
    #[serde(default)]
    pub sample_sheet: Option<String>,
    /// Required for Other. Human and mouse use their pinned GENCODE files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<ReadsReferenceInput>,
}

/// The experiments of the counted samples among `samples`, in the order
/// first met; empty when they are one experiment.
pub fn experiments_in(samples: &[ReadsSample]) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    if !has_experiments_in(samples) {
        return out;
    }
    for name in samples
        .iter()
        .filter(|s| s.included)
        .filter_map(|s| s.experiment.as_deref())
    {
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// The counted samples among `samples` have at least two different
/// experiments, "in no experiment" counting as one.
pub fn has_experiments_in(samples: &[ReadsSample]) -> bool {
    let mut counted = samples.iter().filter(|s| s.included);
    let Some(first) = counted.next() else {
        return false;
    };
    let mut named = first.experiment.is_some();
    let mut differ = false;
    for sample in counted {
        named |= sample.experiment.is_some();
        differ |= sample.experiment != first.experiment;
    }
    named && differ
}

impl ReadsSelection {
    /// The experiments of the counted samples, in the order first met
    /// (`docs/design/experiment-groups-plan.md`); empty in a folder of one
    /// experiment.
    pub fn experiments(&self) -> Vec<&str> {
        experiments_in(&self.samples)
    }

    /// The reads hold several experiments: the counted samples have at
    /// least two different experiments, "in no experiment" counting as one.
    /// The run then ends at Experiments, which makes an analysis for each.
    pub fn has_experiments(&self) -> bool {
        has_experiments_in(&self.samples)
    }

    /// The experiment a counted sample is in, in a run of several.
    pub fn experiment_of(&self, sample: &str) -> Option<&str> {
        if !self.has_experiments() {
            return None;
        }
        self.samples
            .iter()
            .find(|s| s.included && s.name == sample)?
            .experiment
            .as_deref()
    }

    /// The counted samples of one experiment, by name, in order.
    pub fn samples_of(&self, experiment: &str) -> Vec<&str> {
        self.samples
            .iter()
            .filter(|s| s.included && s.experiment.as_deref() == Some(experiment))
            .map(|s| s.name.as_str())
            .collect()
    }
}

/// Paths in a file choice are on the device that will count the reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReadsReferenceInput {
    Ensembl {
        species: String,
    },
    Files {
        name: String,
        genome: Option<String>,
        annotation: String,
        transcripts: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsReferenceSpecies {
    pub organism: ReadsOrganism,
    pub species: String,
    pub name: String,
    pub scientific_name: String,
    pub provider: String,
    pub release: String,
    pub genome: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedReads {
    pub selection: ReadsSelection,
    pub reference: Option<ReadsReferenceUsed>,
    pub tools: Vec<ReadsToolVersion>,
    /// The count table the analysis uses, project-relative: the quick
    /// count's or the full pipeline's. Null in records made before the full
    /// pipeline, where it is the quick count's table once that is an input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts: Option<String>,
    /// The full pipeline's record, once it has run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pipeline: Option<Box<GuidedPipeline>>,
    /// Confirmed in Your reads before an ATAC pipeline starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atac: Option<Box<crate::AtacReadGroups>>,
    /// With both counts: the report adds a paragraph on their comparison
    /// (the tick at the end of Read quality's comparison).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub compare_in_report: bool,
    /// Why a FASTQ in the full pipeline's report has no checksum yet.
    /// An empty map means the pipeline's checksum job found no issues.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fastq_checksum_issues: Option<std::collections::BTreeMap<String, FastqChecksumIssue>>,
    /// An experiment's analysis made from a run of several: where its
    /// samples were counted (`docs/design/experiment-groups-plan.md`,
    /// section 3.4). Its reads steps are done and read-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counted_in: Option<Box<CountedIn>>,
    /// A run of several experiments: the analyses its Experiments step made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub made: Vec<MadeExperiment>,
}

/// Where an experiment's analysis was counted: the run's folder and name,
/// and what else the run counted, for "Counted in Run 2026-12-15, with 10
/// samples of 2 other experiments.".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CountedIn {
    /// The run's folder on the device that counted, as it was when the
    /// analysis was made.
    pub run: String,
    pub run_name: String,
    pub experiment: String,
    /// The run's counted samples in other experiments, and those experiments.
    pub other_samples: usize,
    pub other_experiments: usize,
    /// A sample's name here and in the run, where the run had to make it
    /// unique (`ctrl_1` here, `ctrl_1.2` in the run).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub run_names: std::collections::BTreeMap<String, String>,
}

/// An analysis the Experiments step made, and its folder as made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MadeExperiment {
    pub experiment: String,
    pub project: String,
}

/// Where a guess of the experiments came from (`docs/design/experiment-groups-plan.md`,
/// section 3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExperimentsFrom {
    /// Sub-folders that each hold several samples.
    Folders,
    /// The sample sheet's Experiment, Project or Sample_Project column.
    Sheet,
    /// The first part of the names.
    Names,
}

/// Each sample's guessed experiment; empty when the reads look like one
/// experiment.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExperimentsGuess {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<ExperimentsFrom>,
    /// Sample name to experiment; a sample left out is in no experiment.
    #[serde(default)]
    pub samples: std::collections::BTreeMap<String, String>,
}

/// The Experiments step of a run of several: each experiment, what the
/// counts say of them, and the analyses made.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadsExperiments {
    pub experiments: Vec<ReadsExperiment>,
    /// Counted samples in no experiment.
    #[serde(default)]
    pub outside: Vec<String>,
    /// Whether the counts were compared (the run's table is there).
    #[serde(default)]
    pub compared: bool,
    /// Samples whose counts are most like another experiment's.
    #[serde(default)]
    pub unlike: Vec<ExperimentUnlike>,
    /// Where the analyses are made: the run's own parent folder.
    pub parent: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadsExperiment {
    pub name: String,
    /// Its counted samples, by the run's names.
    pub samples: Vec<String>,
    /// IDs in its own analysis, when any run-wide suffix can be dropped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plan_samples: Vec<String>,
    /// Its counts were added up from its own samples.
    #[serde(default)]
    pub added_up: bool,
    /// The analysis made for it, if any, and whether its folder is still there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analysis: Option<String>,
    #[serde(default)]
    pub analysis_missing: bool,
    /// The folder name its analysis gets.
    #[serde(default)]
    pub folder_name: String,
    /// Groups among its samples in the first factor, when the run knows them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub groups: Option<usize>,
}

/// A sample whose counts are most like another experiment's samples.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExperimentUnlike {
    pub sample: String,
    /// Its experiment, or none.
    pub experiment: Option<String>,
    /// The experiment its counts are most like.
    pub like: String,
}

/// Pearson correlations in experiment order. The rows and columns have the
/// same sample order; samples without an experiment come last.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadsSimilarity {
    pub samples: Vec<(String, Option<String>)>,
    pub correlations: Vec<Vec<f32>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExperimentPlanChoice {
    pub project: String,
    pub name: String,
    /// An existing plan with counts stays visible but cannot receive them.
    pub unavailable: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExperimentPlanReview {
    pub planned_samples: Vec<String>,
    pub missing: Vec<String>,
    pub unexpected: Vec<String>,
    pub unavailable: Option<String>,
    /// The exact sheet reviewed, checked again on confirmation.
    pub sheet_sha256: Option<String>,
}

/// The design and its sheet for Continue on… to the counting device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExperimentPlanCopy {
    pub source: crate::DesignContinued,
    pub name: String,
    pub design: Box<crate::GuidedDesign>,
    pub step: Option<crate::GuidedStep>,
    pub files: Vec<crate::DesignFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExperimentPlanDestination {
    Here { project: String },
    Continue { plan: Box<ExperimentPlanCopy> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FastqChecksumIssue {
    Unfinished,
    Missing,
    Unreadable,
    Changed,
}

impl FastqChecksumIssue {
    pub fn reason(self) -> &'static str {
        match self {
            Self::Unfinished => "checksum has not finished for this run",
            Self::Missing => "file moved or was removed",
            Self::Unreadable => "file could not be read",
            Self::Changed => "file changed after the run was reviewed or during the checksum",
        }
    }
}

impl GuidedReads {
    /// The count table in use, project-relative, before checking it is an input.
    pub fn counts_file(&self) -> &str {
        self.counts.as_deref().unwrap_or(READS_COUNTS)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsToolVersion {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsIndex {
    Small,
    Full,
    SingleCell,
}

impl ReadsIndex {
    pub fn name(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Full => "full",
            Self::SingleCell => "single-cell",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsReferenceUsed {
    pub organism: ReadsOrganism,
    pub release: String,
    pub genome: String,
    pub index: ReadsIndex,
    pub folder: String,
    /// The index builder version (Salmon or piscem).
    pub salmon_version: String,
    #[serde(default, skip_serializing_if = "ReadsReferenceOrigin::is_gencode")]
    pub origin: ReadsReferenceOrigin,
}

impl ReadsReferenceUsed {
    pub fn organism_name(&self) -> &str {
        match &self.origin {
            ReadsReferenceOrigin::Gencode => self.organism.name(),
            ReadsReferenceOrigin::Ensembl { name, .. }
            | ReadsReferenceOrigin::Files { name, .. } => name,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReadsReferenceOrigin {
    #[default]
    Gencode,
    Ensembl {
        species: String,
        name: String,
    },
    Files {
        name: String,
        fingerprint: String,
    },
}

impl ReadsReferenceOrigin {
    pub fn is_gencode(&self) -> bool {
        matches!(self, Self::Gencode)
    }

    pub fn provider(&self) -> &'static str {
        match self {
            Self::Gencode => "GENCODE",
            Self::Ensembl { .. } => "Ensembl",
            Self::Files { .. } => "Your files",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsReferenceRole {
    Transcripts,
    Annotation,
    Genome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsReferenceFile {
    pub name: String,
    pub url: String,
    pub md5: String,
    pub bytes: u64,
    pub ready: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<ReadsReferenceRole>,
    /// User-selected source. Sandhill's managed copy has its own name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsReferenceCheck {
    pub files: Vec<ReadsReferenceFile>,
    pub transcripts: Option<usize>,
    pub genes: Option<usize>,
    pub problems: Vec<String>,
}

/// A review and resumable progress report for the published reference files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsReferenceSend {
    pub reference: ReadsReferenceUsed,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub barcode_kits: Vec<ReadsKit>,
    pub files: Vec<ReadsReferenceSendFile>,
    pub space: ReadsSpace,
    /// The full pipeline's files: said back when asked for. An older
    /// server leaves it out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pipeline: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsReferenceFetchPlan {
    pub reference: ReadsReferenceUsed,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub barcode_kits: Vec<ReadsKit>,
    pub files: Vec<ReadsReferenceFile>,
    pub download_bytes: u64,
    pub space: ReadsSpace,
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsReferenceSendFile {
    pub name: String,
    pub bytes: u64,
    pub received: u64,
    pub ready: bool,
}

pub const READS_SEND_CHUNK: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsReferenceChunk {
    pub offset: u64,
    /// Base64, at most READS_SEND_CHUNK bytes after decoding.
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsReferencePlan {
    pub reference: ReadsReferenceUsed,
    pub ready: bool,
    pub files: Vec<ReadsReferenceFile>,
    pub download_bytes: u64,
    #[serde(default)]
    pub copy_bytes: u64,
    pub build_bytes: u64,
    pub build_seconds: u64,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsReferenceEntry {
    pub reference: ReadsReferenceUsed,
    /// Files downloaded or sent here, awaiting an index.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sources_only: bool,
    pub built_on: String,
    pub bytes: u64,
    pub in_use: bool,
    #[serde(default)]
    pub intact: bool,
    /// Checked downloads, shared by all indexes of this release here.
    #[serde(default)]
    pub source_bytes: u64,
    /// Bytes removed by confirming this row, including sources if it is the last index.
    #[serde(default)]
    pub removable_bytes: u64,
    #[serde(default)]
    pub downloads_next_time: u64,
    #[serde(default)]
    pub build_seconds: Option<u64>,
    #[serde(default)]
    pub analyses: Vec<ReadsReferenceAnalysis>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsReferenceAnalysis {
    pub project: String,
    pub name: String,
    pub counting: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsReferences {
    pub folder: String,
    pub entries: Vec<ReadsReferenceEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub barcode_lists: Vec<ReadsStoredBarcodeList>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsStoredBarcodeList {
    pub folder: String,
    pub list: ReadsBarcodeList,
    pub bytes: u64,
    pub in_use: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsOptions {
    #[serde(default)]
    pub cores: Option<u32>,
    #[serde(default)]
    pub keep_trimmed: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_mapping: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_cells: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsSpace {
    pub path: String,
    pub purposes: Vec<String>,
    pub free_bytes: u64,
    pub reserve_bytes: u64,
    pub needed_bytes: u64,
    pub enough: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsToolsState {
    NotInstalled,
    Ready,
    NeedsRepair,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadsToolsPlan {
    pub name: String,
    pub folder: String,
    pub tool: String,
    pub state: ReadsToolsState,
    pub packages: Vec<PlannedPackage>,
    pub download_bytes: u64,
    pub installed_bytes: u64,
    pub steps: Vec<SetupStep>,
}

impl ReadsToolsPlan {
    pub fn is_single_cell(&self) -> bool {
        self.packages.iter().any(|pin| pin.name == "simpleaf")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadsToolsReview {
    pub plan: ReadsToolsPlan,
    pub review: Option<String>,
    pub space: Option<ReadsSpace>,
    pub bytes: u64,
    pub in_use: bool,
    /// Present only for an installation that can be removed with RemoveInstalled.
    pub installed: Option<crate::InstalledKey>,
    pub pinned_packages: Vec<PlannedPackage>,
    pub differences: Vec<ReadsToolDifference>,
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsToolDifference {
    pub name: String,
    pub expected: Option<String>,
    pub installed: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadsPlan {
    /// An approval for this project and review on this connection's daemon.
    /// Absent when the device cannot run the count.
    pub review: Option<String>,
    pub options: ReadsOptions,
    pub device_cores: u32,
    pub memory_bytes: Option<u64>,
    pub minimum_cores: u32,
    pub minimum_memory_bytes: u64,
    pub full_index_memory_bytes: u64,
    pub cores_to_use: u32,
    pub scheduler: Option<String>,
    pub tools: ReadsToolsPlan,
    pub reference: ReadsReferencePlan,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub barcode_lists: Vec<ReadsBarcodeList>,
    pub space: Vec<ReadsSpace>,
    pub download_bytes: u64,
    pub estimated_seconds: Option<u64>,
    pub problems: Vec<String>,
    pub script: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsStage {
    #[default]
    NotStarted,
    InstallingTools,
    WaitingForReference,
    DownloadingReference,
    BuildingIndex,
    CountingSamples,
    AddingUpCounts,
    MakingReport,
    Done,
    Stopped,
    Failed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsSampleStage {
    #[default]
    Waiting,
    Trimming,
    Counting,
    FindingCells,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadsSampleProgress {
    pub name: String,
    pub stage: ReadsSampleStage,
    pub reads: Option<u64>,
    pub percent_counted: Option<f64>,
    pub library_type: Option<String>,
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cells: Option<ReadsCellMetrics>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsTransfer {
    pub file: String,
    /// Cumulative across this reference's files.
    pub bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadsRunState {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub single_cell: bool,
    pub stage: ReadsStage,
    pub terminal: Option<String>,
    pub started_at: Option<u64>,
    pub elapsed_seconds: u64,
    pub estimated_remaining_seconds: Option<u64>,
    pub completed_samples: usize,
    pub samples: Vec<ReadsSampleProgress>,
    pub transfer: Option<ReadsTransfer>,
    pub message: Option<String>,
    /// `results/reads/gene_counts.tsv` once the count added it up.
    pub counts: Option<String>,
    /// The analysis's count table is this one; else it waits beside the
    /// full pipeline's for Use These Counts (FASTQ phase 4b).
    #[serde(default)]
    pub counts_in_use: bool,
    pub multiqc_report: Option<String>,
    pub can_continue: bool,
    pub temporary_bytes: u64,
    #[serde(default)]
    pub quick_check: ReadsQuickCheck,
    #[serde(default)]
    pub failures: Vec<ReadsFailure>,
    /// Samples that can be assigned to groups now. After counting, these
    /// are the columns in the published count table.
    #[serde(default)]
    pub assignment_samples: Vec<String>,
    /// When true, save group names normally and wait to check the counts.
    #[serde(default)]
    pub assignments_wait_for_counts: bool,
    /// This attempt published counts for the samples that finished.
    #[serde(default)]
    pub partial: bool,
    #[serde(default)]
    pub left_out: Vec<GuidedLeftOut>,
    /// A running bulk count is still taking exclusions before adding up genes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub can_leave_out: bool,
    /// A run of several experiments: how many (Recent's "Counts ready · 3
    /// experiments"); 0 otherwise.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub experiments: usize,
    /// An experiment's analysis made from a run: the run's name (Recent's
    /// "From Run 2026-12-15"). Its counting is the run's, done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counted_in: Option<String>,
    /// That run's folder, while its analysis is still there (Open the
    /// Run); none once it was moved or deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_folder: Option<String>,
    /// In a run of several, how many experiments' analyses made from it
    /// are still there (Recent's Delete Folder… says they keep their
    /// counts).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub made: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsCheckStage {
    #[default]
    Waiting,
    Checking,
    Paused,
    Checked,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadsQuickCheck {
    pub stage: ReadsCheckStage,
    pub sample: Option<String>,
    pub samples: Vec<ReadsCheckedSample>,
    pub problems: Vec<ReadsFailure>,
    pub checksums: Vec<ReadsChecksumList>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadsCheckedSample {
    pub sample: String,
    /// Read pairs for paired-end inputs, reads for single-end inputs.
    pub examined: u64,
    pub percent_counted: f64,
    pub library_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kit: Option<ReadsKitEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsChecksumList {
    pub file: String,
    pub matched_files: usize,
    /// Distinct files with a checksum, including any outside this selection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub named_files: Option<usize>,
    #[serde(default)]
    pub selected_files: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsCheckDecision {
    LeaveOut,
    GoOn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsFailureKind {
    Memory,
    Disk,
    DamagedFastq,
    PairMismatch,
    NotFastq,
    MissingFastq,
    InputChanged,
    MissingTool,
    Network,
    Checksum,
    ReferenceFolder,
    ReferenceInput,
    LowMapping,
    LibraryType,
    Kit,
    SwappedReads,
    ShortRead,
    GeneExpression,
    BarcodeDownload,
    Restarted,
    RStopped,
    Multiqc,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsAction {
    SmallerIndex,
    OtherDevice,
    FreeSpace,
    Continue,
    ReplaceFastq,
    LeaveOut,
    ChooseFiles,
    RepairTools,
    TryAgain,
    DownloadAndSend,
    ChangeReferenceFolder,
    ChangeOrganism,
    ChooseKit,
    SwapReads,
    GoOn,
    Run,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsFailure {
    pub kind: ReadsFailureKind,
    pub sample: Option<String>,
    pub file: Option<String>,
    pub message: String,
    pub advice: String,
    pub actions: Vec<ReadsAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsCleanupPlan {
    pub review: Option<String>,
    pub items: Vec<ReadsCleanupItem>,
    pub bytes: u64,
    pub keeps: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsCleanupItem {
    pub sample: String,
    pub path: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadsQuality {
    /// Which way counted these reads. The full pipeline's numbers come from
    /// nf-core's files: the share aligned replaces the share counted.
    #[serde(default)]
    pub route: ReadsRoute,
    pub summary: String,
    pub samples: Vec<ReadsQualitySample>,
    pub median_reads: Option<f64>,
    pub median_percent_counted: Option<f64>,
    pub warning_count: usize,
    pub checks: Vec<ReadsQualityCheck>,
    /// Project-relative paths, suitable for the table and figure viewers.
    pub table: String,
    pub figures: Vec<GuidedFigure>,
    pub figure_notes: Vec<String>,
    pub multiqc_report: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadsQualitySample {
    pub sample: String,
    pub paired: bool,
    /// Input, retained and mapped fragments, in pairs for paired-end samples.
    pub reads: Option<u64>,
    pub kept: Option<u64>,
    pub counted: Option<u64>,
    pub percent_kept: Option<f64>,
    pub percent_counted: Option<f64>,
    pub library_type: Option<String>,
    pub library_type_label: Option<String>,
    pub percent_duplicated: Option<f64>,
    pub percent_ribosomal: Option<f64>,
    pub percent_mitochondrial: Option<f64>,
    /// The full pipeline only: STAR's uniquely aligned share of the kept reads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent_aligned: Option<f64>,
    /// The full pipeline only: STAR's share aligned to several places.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent_multimapped: Option<f64>,
    /// The full pipeline only: RSeQC's check of nf-core's library type guess.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_type_confirmed: Option<bool>,
    /// The full pipeline only, from RSeQC: reads in exons, introns and
    /// between genes, as shares of the reads it could place (0 to 100).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent_exonic: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent_intronic: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent_intergenic: Option<f64>,
    /// The full pipeline only, from Qualimap: coverage along genes, 5' to 3'
    /// (1 is even).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage_bias: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cells: Option<ReadsCellMetrics>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadsCellMetrics {
    pub kit: ReadsKit,
    pub called: usize,
    pub median_genes: Option<f64>,
    pub median_molecules: Option<f64>,
    pub mean_reads: Option<f64>,
    pub percent_valid_barcodes: f64,
    pub percent_reads_in_cells: Option<f64>,
    pub percent_saturation: Option<f64>,
    pub clear_cliff: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsRoute {
    #[default]
    Quick,
    Pipeline,
    SingleCell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsQualityCheckKind {
    Counted,
    ReadDepth,
    LibraryType,
    Ribosomal,
    /// The full pipeline: STAR's uniquely aligned share.
    Aligned,
    /// The full pipeline: reads landing between genes.
    Intergenic,
    ValidBarcodes,
    ReadsInCells,
    CellCount,
    CellCliff,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsQualityCheck {
    pub kind: ReadsQualityCheckKind,
    pub outcome: GuidedOutcome,
    pub sample: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsNoticeKind {
    Ready,
    Partial,
    Stopped,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsNotice {
    pub terminal: String,
    pub project: String,
    pub ended_ms: i64,
    pub kind: ReadsNoticeKind,
    pub title: String,
    pub body: String,
    pub completed_samples: usize,
    pub total_samples: usize,
    pub elapsed_seconds: u64,
    /// ChIP-seq, CUT&RUN or CUT&Tag (Q1251): the antibody, the pipeline,
    /// and the controls apart from the samples, which the counts above then
    /// hold alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chip: Option<ReadsNoticeChip>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsNoticeChip {
    pub antibody: String,
    /// nf-core's name: `nf-core/cutandrun`.
    pub pipeline: String,
    pub completed_controls: usize,
    pub total_controls: usize,
}
