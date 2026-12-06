//! Bulk ATAC-seq through the shared nf-core runner.

use serde::{Deserialize, Serialize};

use crate::{GuidedCheck, GuidedOutcome, PipelineStepState, ReadsSheet};

pub const ATAC_COUNTS: &str = "results/peaks/region_counts.tsv";
pub const ATAC_REGIONS: &str = "results/peaks/regions.bed";
pub const ATAC_LIBRARY_SIZES: &str = "results/peaks/library_sizes.tsv";
pub const ATAC_MULTIQC: &str = "results/pipeline/multiqc/narrow_peak/multiqc_report.html";
pub const ATAC_ATAQV: &str =
    "results/pipeline/bwa/merged_library/ataqv/narrow_peak/html/index.html";

/// One biological replicate. Extra lanes and runs belong to the same sample.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtacAssignment {
    pub sample: String,
    pub group: String,
    pub replicate: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtacReadGroups {
    pub assignments: Vec<AtacAssignment>,
    /// Suggested names are saved so Your reads can ask for confirmation on reopen.
    #[serde(default)]
    pub needs_confirmation: bool,
}

/// Which names nf-core sees and which names the person chose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtacSample {
    #[serde(flatten)]
    pub assignment: AtacAssignment,
    pub pipeline_group: String,
    pub pipeline_replicate: u32,
}

impl AtacSample {
    pub fn pipeline_sample(&self) -> String {
        format!("{}_REP{}", self.pipeline_group, self.pipeline_replicate)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AtacReadsSheet {
    pub sheet: ReadsSheet,
    pub assignments: Vec<AtacAssignment>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtacReferenceFile {
    pub label: String,
    /// Absolute path on the server.
    pub path: String,
    pub source: String,
    pub sha256: Option<String>,
    pub bytes: Option<u64>,
    pub ready: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineBwaIndex {
    pub state: crate::PipelineStarIndexState,
    pub folder: String,
    pub version: String,
    pub bytes: Option<u64>,
    pub built_on: Option<String>,
    #[serde(default)]
    pub built_by: Option<String>,
    pub build_bytes: u64,
    pub build_seconds: u64,
    pub builder: Option<String>,
    #[serde(default)]
    pub builder_started_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtacReview {
    pub samples: Vec<AtacSample>,
    pub bwa_index: PipelineBwaIndex,
    pub reference_files: Vec<AtacReferenceFile>,
    pub read_length: Option<u32>,
    pub macs_gsize: Option<u64>,
    pub mito_name: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtacKeptFile {
    /// Project-relative path. HTML reports can open in the Viewer.
    pub path: String,
    pub label: String,
    pub sample: Option<String>,
    pub group: Option<String>,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtacOutputs {
    pub regions: Option<String>,
    pub library_sizes: Option<String>,
    pub region_count: usize,
    pub peaks: Vec<AtacKeptFile>,
    pub tracks: Vec<AtacKeptFile>,
    pub ataqv_report: Option<String>,
    pub genome: Option<AtacKeptFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtacSampleProgress {
    #[serde(flatten)]
    pub sample: AtacSample,
    pub usable_fragments: Option<u64>,
    pub peaks: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtacGroupProgress {
    pub group: String,
    pub state: PipelineStepState,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtacProgress {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_counts: Option<(usize, usize)>,
    pub bwa_index: Option<String>,
    pub bwa_builder: Option<String>,
    pub bwa_built_on: Option<String>,
    pub bwa_build_seconds: Option<u64>,
    pub groups: Vec<AtacGroupProgress>,
    pub group_tracks_skipped: bool,
    pub outputs: Option<AtacOutputs>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedAtacPipeline {
    pub bwa_index: Option<String>,
    pub bwa_version: String,
    pub bwa_built_here: bool,
    pub reference_files: Vec<AtacReferenceFile>,
    pub macs_gsize: u64,
    pub mito_name: Option<String>,
    pub samples: Vec<AtacSample>,
    pub group_tracks_skipped: bool,
    pub outputs: AtacOutputs,
}

/// Per-sample Read quality. Shares are fractions from zero to one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AtacQualitySample {
    pub sample: String,
    pub paired: bool,
    /// Read pairs, or reads for single-end data.
    pub reads: Option<u64>,
    pub trimmed: Option<u64>,
    pub alignment: Option<f64>,
    pub high_quality_autosomal_share: Option<f64>,
    pub usable_fragments: Option<u64>,
    pub mitochondrial: Option<f64>,
    pub duplicate_autosomal: Option<f64>,
    pub tss_enrichment: Option<f64>,
    pub frip: Option<f64>,
    pub fragments_assigned: Option<u64>,
    pub fragments_counted: Option<u64>,
    pub peaks: Option<u64>,
    /// Pairs of fragment length in bases and observed count.
    pub fragment_sizes: Vec<(u32, u64)>,
    /// Signal around gene starts, by offset in bases.
    pub tss_profile: Vec<(i32, f64)>,
    pub checks: Vec<GuidedCheck>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AtacQuality {
    pub sentence: String,
    pub samples: Vec<AtacQualitySample>,
    /// The TSS scores were measured from filtered alignments using ENCODE v1.8.0.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub encode_tss: bool,
    /// Passing measurements summarized across samples, followed by individual flags.
    #[serde(default)]
    pub checks: Vec<GuidedCheck>,
    /// Per-sample results in acceptable bands, displayed without marks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub advisories: Vec<String>,
    pub notes: Vec<String>,
    pub table: String,
    pub multiqc_report: Option<String>,
    pub ataqv_report: Option<String>,
}

impl AtacQuality {
    pub fn warned_samples(&self) -> impl Iterator<Item = &str> {
        self.samples.iter().filter_map(|sample| {
            sample
                .checks
                .iter()
                .any(|check| check.outcome != GuidedOutcome::Pass)
                .then_some(sample.sample.as_str())
        })
    }
}
