//! Read counting on the device that holds the FASTQ files.

use serde::{Deserialize, Serialize};

use crate::{PlannedPackage, SetupStep};

pub const READS_COUNTS: &str = "results/reads/gene_counts.tsv";
pub const READS_SHEET: &str = "data/reads.csv";
pub const READS_SCRIPT: &str = "count-reads.sh";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsOrganism {
    Human,
    Mouse,
}

impl ReadsOrganism {
    pub fn name(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Mouse => "mouse",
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
    pub name: String,
    pub included: bool,
    pub lanes: Vec<ReadsLane>,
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedReads {
    pub selection: ReadsSelection,
    pub reference: Option<ReadsReferenceUsed>,
    pub tools: Vec<ReadsToolVersion>,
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
}

impl ReadsIndex {
    pub fn name(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Full => "full",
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
    pub salmon_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsReferenceFile {
    pub name: String,
    pub url: String,
    pub md5: String,
    pub bytes: u64,
    pub ready: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsReferencePlan {
    pub reference: ReadsReferenceUsed,
    pub ready: bool,
    pub files: Vec<ReadsReferenceFile>,
    pub download_bytes: u64,
    pub build_bytes: u64,
    pub build_seconds: u64,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsReferenceEntry {
    pub reference: ReadsReferenceUsed,
    pub built_on: String,
    pub bytes: u64,
    pub in_use: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsReferences {
    pub folder: String,
    pub entries: Vec<ReadsReferenceEntry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsOptions {
    #[serde(default)]
    pub cores: Option<u32>,
    #[serde(default)]
    pub keep_trimmed: bool,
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
    pub stage: ReadsStage,
    pub terminal: Option<String>,
    pub started_at: Option<u64>,
    pub elapsed_seconds: u64,
    pub estimated_remaining_seconds: Option<u64>,
    pub completed_samples: usize,
    pub samples: Vec<ReadsSampleProgress>,
    pub transfer: Option<ReadsTransfer>,
    pub message: Option<String>,
    pub counts: Option<String>,
    pub multiqc_report: Option<String>,
    pub can_continue: bool,
    pub temporary_bytes: u64,
}
