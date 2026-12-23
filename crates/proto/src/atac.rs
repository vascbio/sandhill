//! Bulk ATAC-seq through the shared nf-core runner.

use serde::{Deserialize, Serialize};

use crate::{GuidedCheck, GuidedFigure, GuidedOutcome, PipelineStepState, ReadsSheet};

pub const ATAC_COUNTS: &str = "results/peaks/region_counts.tsv";
pub const ATAC_REGIONS: &str = "results/peaks/regions.bed";
pub const ATAC_LIBRARY_SIZES: &str = "results/peaks/library_sizes.tsv";
/// Nearby genes' table of each region's nearest gene.
pub const ATAC_NEARBY_DIR: &str = "results/nearby";
/// Its table there: each region's nearest gene.
pub const ATAC_NEARBY_FILE: &str = "results/nearby/regions_nearby.csv";
/// Motifs' tables, one folder per comparison, and JASPAR's database.
pub const ATAC_MOTIFS_DIR: &str = "results/motifs";
/// Nearby genes' gene table, in the reference release folder beside BWA's
/// index, made once (Juanjose, 2026-12-06, question 788).
pub const ATAC_GENE_TABLE_DIR: &str = "chipseeker-genes";
pub const ATAC_GENE_TABLE_RECEIPT: &str = "genes.json";
/// JASPAR 2024's database, as the JASPAR2024 Bioconductor package (0.99.7)
/// fetches it; downloaded once into the analysis (`results/motifs`).
pub const JASPAR_FILE: &str = "results/motifs/JASPAR2024.sqlite";
pub const JASPAR_URL: &str = "https://jaspar2022.genereg.net/download/database/JASPAR2024.sqlite";
pub const JASPAR_BYTES: u64 = 11_755_520;
pub const JASPAR_MD5: &str = "0c3f2b6767c326447d65d48a724f2048";
pub const JASPAR_SHA256: &str = "63980aa1a71602cc33e38d47405639ee8972ae391c4a52716dd2fbf4b3e31b7e";
/// Promoters for Nearby genes: ChIPseeker's default, 3 kb either side of a
/// gene start.
pub const ATAC_PROMOTER: u32 = 3000;
/// Motifs reads at most this many regions from each bin (question 790).
pub const ATAC_MOTIFS_PER_BIN: u32 = 2000;
/// Motifs against the genome reads this many open regions, picked the same
/// way every time (Juanjose, 2026-12-07, Q903).
pub const ATAC_MOTIFS_GENOME_REGIONS: u32 = 20_000;
/// Motifs against the genome's table, beside `enriched_motifs.csv`.
pub const ATAC_MOTIFS_GENOME_TABLE: &str = "motifs_vs_genome.csv";

/// Nearby genes: ChIPseeker's `annotatePeak` on the consensus regions with
/// the release's gene table. The daemon fills in the paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtacNearbySettings {
    /// The region counts' region ID column.
    pub gene: String,
    /// ChIP-seq: the regions are peaks, said gained and lost
    /// (`RegionWords`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chip: bool,
    /// A wide mark's peaks: each also says the genes it covers, since for
    /// a mark over whole genes "which gene" matters more than "where"
    /// (`docs/design/chip-cut-plan.md`, section 10).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wide: bool,
    /// Promoters reach this many bases either side of a gene start.
    pub promoter: u32,
    /// The R variable for each region's nearest gene, also saved as
    /// `results/nearby/regions_nearby.csv`.
    pub output: String,
    #[serde(default)]
    pub regions: String,
    #[serde(default)]
    pub gtf: String,
    #[serde(default)]
    pub gene_table: String,
    #[serde(default)]
    pub directory: String,
}

/// A motif given with the request: its counts, rows A, C, G and T.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AtacMotif {
    pub id: String,
    pub name: String,
    pub matrix: Vec<Vec<f64>>,
}

/// Motifs: monaLisa on the changed regions of one comparison, binned by
/// fold change, closed and opened apart. The daemon fills in the paths and
/// JASPAR's pin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AtacMotifSettings {
    pub gene: String,
    /// ChIP-seq: the regions are peaks, said gained and lost
    /// (`RegionWords`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chip: bool,
    pub fc: String,
    pub padj: String,
    /// The daemon sets this from the saved reference organism.
    #[serde(default)]
    pub human: bool,
    #[serde(default)]
    pub cutoffs: crate::QuickCutoffs,
    pub per_bin: u32,
    /// Open regions read for Motifs against the genome; older records
    /// lack it and take [`ATAC_MOTIFS_GENOME_REGIONS`].
    #[serde(default = "genome_regions")]
    pub genome_regions: u32,
    pub seed: u32,
    /// Bases read around each summit.
    pub width: u32,
    #[serde(default)]
    pub cores: u32,
    /// The R variable of enriched motifs, also saved in `directory`.
    pub output: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparison: Option<crate::QuickComparison>,
    #[serde(default)]
    pub regions: String,
    #[serde(default)]
    pub genome: String,
    #[serde(default)]
    pub jaspar: String,
    #[serde(default)]
    pub jaspar_url: String,
    #[serde(default)]
    pub jaspar_bytes: u64,
    #[serde(default)]
    pub jaspar_md5: String,
    /// Relative to the project until resolved: `results/motifs/<output>`.
    #[serde(default)]
    pub directory: String,
    /// Motifs given instead of JASPAR's (the checks' own small list).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pwms: Option<Vec<AtacMotif>>,
}
const fn genome_regions() -> u32 {
    ATAC_MOTIFS_GENOME_REGIONS
}

pub const ATAC_MULTIQC: &str = "results/pipeline/multiqc/narrow_peak/multiqc_report.html";
/// nf-core/chipseq's MultiQC page for sharp peaks; wide peaks' is under
/// `broad_peak`.
pub const CHIP_MULTIQC: &str = "results/pipeline/multiqc/narrow_peak/multiqc_report.html";
/// nf-core/cutandrun's MultiQC page.
pub const CUT_MULTIQC: &str = "results/pipeline/04_reporting/multiqc/multiqc_report.html";
pub const ATAC_ATAQV: &str =
    "results/pipeline/bwa/merged_library/ataqv/narrow_peak/html/index.html";

/// One biological replicate. Extra lanes and runs belong to the same sample.
/// For ChIP-seq it also names the sample's antibody and its control; a
/// control is a row with a control kind, no group and no antibody.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtacAssignment {
    pub sample: String,
    pub group: String,
    pub replicate: u32,
    /// What the sample's antibody recognises: `CTCF`, `H3K27me3`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub antibody: Option<String>,
    /// The sample's control, by the control's sample name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<String>,
    /// Set on a control's own row: input DNA or IgG.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control_kind: Option<ChipControlKind>,
}

impl AtacAssignment {
    pub fn is_control(&self) -> bool {
        self.control_kind.is_some()
    }
}

/// How CUT&RUN and CUT&Tag find a study's peaks (Juanjose, 2026-12-10,
/// Q1229, Q1234): SEACR against IgG or with no control, MACS2 against
/// Input DNA. nf-core/cutandrun finds a whole study's peaks one way, so a
/// study with both kinds of control has none ([`CUT_MIXED_CONTROLS`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutCaller {
    Seacr,
    Macs2,
}

impl CutCaller {
    /// The caller the controls among `assignments` (the ticked rows) give.
    pub fn of<'a>(assignments: impl IntoIterator<Item = &'a AtacAssignment>) -> Option<Self> {
        let (mut igg, mut input) = (false, false);
        for row in assignments {
            match row.control_kind {
                Some(ChipControlKind::Igg) => igg = true,
                Some(ChipControlKind::InputDna) => input = true,
                None => {}
            }
        }
        match (igg, input) {
            (true, true) => None,
            (_, true) => Some(Self::Macs2),
            _ => Some(Self::Seacr),
        }
    }

    /// nf-core/cutandrun's name for it, in `peakcaller` and its files.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Seacr => "seacr",
            Self::Macs2 => "macs2",
        }
    }
}

/// A CUT&RUN or CUT&Tag study with IgG and Input DNA among its controls
/// (Q1234, as drawn in `docs/design/ui/chip-cut/input-controls-page.html`).
pub const CUT_MIXED_CONTROLS: &str = "Some controls are IgG and some Input DNA. nf-core/cutandrun finds a whole study’s peaks one way: make them one kind in the Antibody menu, or untick one kind.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtacReadGroups {
    pub assignments: Vec<AtacAssignment>,
    /// Suggested names are saved so Your reads can ask for confirmation on reopen.
    #[serde(default)]
    pub needs_confirmation: bool,
    /// ChIP-seq, CUT&RUN or CUT&Tag: the method, the antibody this analysis
    /// is about and what it is against.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chip: Option<ChipChoice>,
}

/// The methods of the ChIP-seq, CUT&RUN and CUT&Tag Guide
/// (`docs/design/chip-cut-plan.md`, section 1). ChIP-seq is built first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChipMethod {
    #[default]
    ChipSeq,
    CutRun,
    CutTag,
}

impl ChipMethod {
    pub const ALL: [Self; 3] = [Self::ChipSeq, Self::CutRun, Self::CutTag];

    pub const fn label(self) -> &'static str {
        match self {
            Self::ChipSeq => "ChIP-seq",
            Self::CutRun => "CUT&RUN",
            Self::CutTag => "CUT&Tag",
        }
    }

    /// Whether this Sandhill can analyse it: every method since phase 3
    /// (Juanjose, 2026-12-09, Q1189; CUT&RUN and CUT&Tag showed as coming
    /// later before, Q1006).
    pub const fn built(self) -> bool {
        true
    }

    /// CUT&RUN or CUT&Tag: nf-core/cutandrun, IgG, paired-end reads only.
    pub const fn is_cut(self) -> bool {
        matches!(self, Self::CutRun | Self::CutTag)
    }

    /// A control's kind for this method: input DNA for ChIP-seq, IgG for
    /// CUT&RUN and CUT&Tag.
    pub const fn control_kind(self) -> ChipControlKind {
        match self {
            Self::ChipSeq => ChipControlKind::InputDna,
            Self::CutRun | Self::CutTag => ChipControlKind::Igg,
        }
    }
}

/// What the antibody is against (plan section 7): it sets sharp or wide
/// peaks, the reads that are enough and whether Motifs applies.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChipTarget {
    #[default]
    Factor,
    SharpMark,
    BroadMark,
}

impl ChipTarget {
    pub const ALL: [Self; 3] = [Self::Factor, Self::SharpMark, Self::BroadMark];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Factor => "Transcription factor",
            Self::SharpMark => "Histone mark, sharp",
            Self::BroadMark => "Histone mark, broad",
        }
    }

    /// MACS3's narrow peaks; a wide mark keeps nf-core's broad default.
    pub const fn narrow(self) -> bool {
        !matches!(self, Self::BroadMark)
    }

    /// Motifs only for transcription factors (Q981).
    pub const fn motifs(self) -> bool {
        matches!(self, Self::Factor)
    }

    pub const fn is_mark(self) -> bool {
        !matches!(self, Self::Factor)
    }

    /// What an antibody is against, guessed by ENCODE's lists: a name that
    /// isn't a histone mark is a transcription factor. An acetylation ENCODE
    /// doesn't list is sharp; another methylation, wide. Your reads and
    /// Experiment design guess alike.
    pub fn guess(antibody: &str) -> Self {
        let Some(mark) = chip_histone_mark(antibody) else {
            return Self::Factor;
        };
        let upper = mark.to_ascii_uppercase();
        if BROAD_MARKS.contains(&upper.as_str()) {
            Self::BroadMark
        } else if SHARP_MARKS.contains(&upper.as_str()) || upper.ends_with("AC") {
            Self::SharpMark
        } else {
            Self::BroadMark
        }
    }
}

/// ENCODE's histone marks with wide peaks; the rest of the ones it lists
/// are sharp (`docs/design/chip-cut-plan.md`, section 7). H3K9me3 is wide,
/// in repeats.
const BROAD_MARKS: &[&str] = &[
    "H3K27ME3", "H3K36ME3", "H3K4ME1", "H3K79ME2", "H3K79ME3", "H3K9ME1", "H3K9ME2", "H4K20ME1",
    "H3K9ME3",
];
const SHARP_MARKS: &[&str] = &[
    "H3K27AC", "H3K4ME2", "H3K4ME3", "H3K9AC", "H2A.Z", "H2AZ", "H2AFZ",
];

/// A histone mark's name in full (`H3K27me3`), from itself or from the
/// short form names often use (`K27me3`, `k4me3`); none for anything else.
pub fn chip_histone_mark(token: &str) -> Option<String> {
    let upper = token.trim().to_ascii_uppercase();
    if upper == "H2A.Z" || upper == "H2AZ" || upper == "H2AFZ" {
        return Some("H2A.Z".into());
    }
    let (histone, rest) = if let Some(rest) = upper.strip_prefix('K') {
        ("H3", rest)
    } else {
        let at = upper
            .find('K')
            .filter(|at| *at >= 2 && upper.starts_with('H'))?;
        let histone = &upper[..at];
        if !histone[1..]
            .chars()
            .all(|c| c.is_ascii_digit() || c == 'A' || c == 'B')
        {
            return None;
        }
        (histone, &upper[at + 1..])
    };
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let modification = &rest[digits..];
    let known = matches!(
        modification,
        "ME1" | "ME2" | "ME3" | "AC" | "UB" | "CR" | "BU" | "PR" | "SU"
    );
    if !known {
        return None;
    }
    Some(format!(
        "{histone}K{}{}",
        &rest[..digits],
        modification.to_ascii_lowercase()
    ))
}

/// A control sample's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChipControlKind {
    InputDna,
    Igg,
}

impl ChipControlKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::InputDna => "Input DNA",
            Self::Igg => "IgG",
        }
    }
}

/// The ChIP-seq, CUT&RUN or CUT&Tag choices of an analysis.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChipChoice {
    pub method: ChipMethod,
    /// The antibody this analysis is about (one in an analysis, Q978).
    #[serde(default)]
    pub antibody: String,
    pub target: ChipTarget,
    /// CUT&RUN and CUT&Tag: the spike-in each tube carries, none by
    /// default (Q976).
    #[serde(default, skip_serializing_if = "ChipSpikeIn::is_none")]
    pub spike_in: ChipSpikeIn,
}

/// A CUT&RUN or CUT&Tag study's spike-in (plan section 5, Q976): each
/// sample's own size by default; *E. coli* DNA only when chosen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChipSpikeIn {
    #[default]
    None,
    EColi,
}

impl ChipSpikeIn {
    pub const ALL: [Self; 2] = [Self::None, Self::EColi];

    pub const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::EColi => "E. coli DNA",
        }
    }
}

/// Your reads' guesses for ChIP-seq: each file's sample or control, its
/// group, antibody and control, the antibodies found, and the files left
/// unticked with their reason.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChipSuggestion {
    pub assignments: Vec<AtacAssignment>,
    /// Every antibody found, in the order first met.
    pub antibodies: Vec<String>,
    pub choice: ChipChoice,
    /// Samples to untick, each with the reason said in Your reads.
    pub unticked: Vec<(String, String)>,
    /// The first read's length of each sample, in bases.
    #[serde(default)]
    pub read_lengths: Vec<(String, u32)>,
    /// Nothing could be guessed from the names.
    #[serde(default)]
    pub nothing_guessed: bool,
    /// Samples whose files named `_1` and `_2` may be two samples rather
    /// than the two ends of the same reads, each with what differs
    /// (Q1109).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ends_differ: Vec<(String, String)>,
}

/// Which names nf-core sees and which names the person chose.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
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

/// The read length deepTools' table of effective genome sizes has for
/// these reads: the greatest it lists that isn't longer than the shortest
/// read. The review says which.
pub const fn deeptools_read_length(shortest: u32) -> u32 {
    match shortest {
        250.. => 250,
        200.. => 200,
        150.. => 150,
        100.. => 100,
        75.. => 75,
        _ => 50,
    }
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
    /// ChIP-seq's choices, as reviewed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chip: Option<ChipChoice>,
}

impl AtacReview {
    /// A wide mark whose every group has two or more replicates keeps only
    /// the peaks two replicates of a group share (nf-core's
    /// `min_reps_consensus: 2`; Juanjose, 2026-12-09, Q1167).
    pub fn replicated_peaks(&self) -> bool {
        self.chip.as_ref().is_some_and(|chip| !chip.target.narrow())
            && every_group_replicated(&self.samples)
    }
}

/// Every group of `samples` (controls aside) has two or more replicates.
pub fn every_group_replicated(samples: &[AtacSample]) -> bool {
    let mut groups: std::collections::BTreeMap<&str, std::collections::BTreeSet<u32>> =
        std::collections::BTreeMap::new();
    for sample in samples.iter().filter(|s| !s.assignment.is_control()) {
        groups
            .entry(sample.assignment.group.as_str())
            .or_default()
            .insert(sample.assignment.replicate);
    }
    !groups.is_empty() && groups.values().all(|replicates| replicates.len() >= 2)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtacKeptFile {
    /// Project-relative path. HTML reports can open in the Viewer.
    pub path: String,
    pub label: String,
    pub sample: Option<String>,
    pub group: Option<String>,
    pub bytes: u64,
    /// A ChIP-seq control's file: drawn grey under its group, never in a
    /// group's mean (plan section 11).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<ChipControlKind>,
    /// What the track's values are multiplied by to draw it at its own
    /// size: 2 for a CUT&RUN or CUT&Tag IgG nf-core halved (its
    /// `igg_scale_factor`, Juanjose, 2026-12-09, Q1188); none for 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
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
    /// An ATAC-seq run made without deepTools' gene-body matrix and its
    /// profile figure; its methods say so. False for runs from before
    /// 2026-12-12, which made them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gene_profile_skipped: bool,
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
    /// ChIP-seq (plan section 9): a control's row, and a sample's control.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<ChipControlKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub against: Option<String>,
    /// The first reads' length, in bases.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_length: Option<u32>,
    /// The share of reads that are not duplicates, Picard's on the merged
    /// library: a stand-in for ENCODE's NRF.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_duplicates: Option<f64>,
    /// The strand cross-correlation's NSC and RSC, and the fragment length
    /// with the highest correlation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nsc: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rsc: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fragment_length: Option<i32>,
    /// The cross-correlation by strand shift in bases.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cross_correlation: Vec<(i32, f64)>,
    /// The fingerprint: the share of bins against the share of reads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fingerprint: Vec<(f64, f64)>,
    /// CUT&RUN and CUT&Tag (plan section 9): the share of fragments
    /// Picard marked as duplicates, the share under 120 bases, and, with a
    /// spike-in, the read pairs aligned to its genome and their share of
    /// all the library's pairs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duplicates: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub under_120: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spike_in_reads: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spike_in_share: Option<f64>,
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
    /// The four figures base R drew into `results/figures` for the report;
    /// the app draws its own on screen.
    #[serde(default)]
    pub figures: Vec<GuidedFigure>,
    /// Why a figure wasn't drawn, one line each.
    #[serde(default)]
    pub figure_notes: Vec<String>,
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
