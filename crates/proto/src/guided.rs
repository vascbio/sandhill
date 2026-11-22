//! A guided analysis made by Start an Analysis (Juanjose, 2026-11-21;
//! `docs/design/guided-analysis-plan.md`, section 3): a project folder with
//! `data/` (copies of the inputs), `results/`, `report.qmd`, the Explore card
//! in `.sandhill/quick.json` and this record in `.sandhill/analysis.json`.
//! The app runs the steps through [`crate::QuickRequest`]s in the project's
//! R session and records them here; the daemon makes the folder and writes
//! the report from this record.

use serde::{Deserialize, Serialize};

use crate::QuickRequest;

/// `.sandhill/analysis.json`, relative to the project.
pub const GUIDED_RECORD: &str = ".sandhill/analysis.json";

/// What `.sandhill/analysis.json` holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuidedAnalysis {
    /// 1.
    pub version: u32,
    pub kind: GuidedKind,
    /// The name the user gave it, which is also the folder's.
    pub name: String,
    /// The inputs as copied into `data/`.
    pub inputs: Vec<GuidedInput>,
    /// Every step of the kind, in order.
    pub steps: Vec<GuidedStep>,
    /// The report Sandhill last wrote (`report.qmd`, else `report-N.qmd`)
    /// and its SHA-256, so a report the user changed is never written over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_sha256: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GuidedKind {
    /// Bulk RNA-seq from a count table.
    BulkRnaseq,
}

impl GuidedKind {
    /// The steps of this kind, in order.
    pub fn steps(self) -> &'static [GuidedStepId] {
        match self {
            Self::BulkRnaseq => &[
                GuidedStepId::Samples,
                GuidedStepId::Quality,
                GuidedStepId::Changed,
                GuidedStepId::Pathways,
                GuidedStepId::Report,
            ],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::BulkRnaseq => "Bulk RNA-seq",
        }
    }
}

/// An input, copied into `data/` when the analysis was made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedInput {
    pub role: GuidedInputRole,
    /// Relative to the project: `data/<file name>`.
    pub file: String,
    /// The SHA-256 of the copy.
    pub sha256: String,
    /// Where it was copied from.
    pub source: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GuidedInputRole {
    Counts,
    SampleSheet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GuidedStepId {
    /// Which samples belong to which group, and batches.
    Samples,
    /// Library sizes, PCA and sample correlation, with their checks.
    Quality,
    /// Find changed genes (Explore's Find Changed Genes).
    Changed,
    /// Enriched gene sets of the changed genes (Explore's Find Enriched
    /// Pathways): over-representation or GSEA.
    Pathways,
    /// `report.qmd`, and `report.html` when rendered.
    Report,
}

impl GuidedStepId {
    pub fn label(self) -> &'static str {
        match self {
            Self::Samples => "Your samples",
            Self::Quality => "Quality check",
            Self::Changed => "Find changed genes",
            Self::Pathways => "Pathways",
            Self::Report => "Report",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GuidedStatus {
    #[default]
    NotRun,
    Done,
    /// Done, with a warning the user should look at.
    Warning,
    /// A step before it changed since it ran.
    OutOfDate,
}

/// One step as last run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuidedStep {
    pub id: GuidedStepId,
    #[serde(default)]
    pub status: GuidedStatus,
    /// The template requests the step ran, in order: the report runs them
    /// again to draw its figures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requests: Vec<QuickRequest>,
    /// Files the step wrote, relative to the project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<GuidedCheck>,
    /// What the step found, in a plain sentence made from its numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sentence: Option<String>,
    /// How it was done, for the report's methods (method, design, versions).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub methods: Option<String>,
    /// Samples left out at this step, with the user's reason.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<GuidedLeftOut>,
}

impl GuidedStep {
    pub fn new(id: GuidedStepId) -> Self {
        Self {
            id,
            status: GuidedStatus::NotRun,
            requests: Vec::new(),
            outputs: Vec::new(),
            checks: Vec::new(),
            sentence: None,
            methods: None,
            left_out: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedLeftOut {
    pub sample: String,
    pub reason: String,
}

/// A check a step made: what it found, in plain words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedCheck {
    pub outcome: GuidedOutcome,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GuidedOutcome {
    Pass,
    Warning,
    Fail,
}

/// What [`crate::Call::GuidedReport`] wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedReportWritten {
    /// Relative to the project: `report.qmd`, or `report-2.qmd` when the
    /// user had changed `report.qmd`.
    pub file: String,
    /// `report.html` (beside `file`) when rendered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rendered: Option<String>,
}

/// Settings of [`QuickRequest::Enrich`]: enrichment of a differential
/// expression results table with PubOmixR's `runEnrichment` (Juanjose,
/// 2026-11-21; `docs/design/pubomixr-plan.md`). Over-representation tests
/// the genes higher and lower apart against every gene tested; GSEA ranks
/// every tested gene by sign(log2 fold change) × -log10(p-value).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuickEnrichSettings {
    /// The gene ID column and what its IDs are; the template maps Ensembl
    /// and Entrez IDs to symbols, which PubOmixR needs.
    pub gene: String,
    pub ids: crate::GeneIds,
    /// `human` or `mouse`.
    pub organism: String,
    pub fc: String,
    pub padj: String,
    /// The raw p-values: GSEA ranks by them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pvalue: Option<String>,
    /// Which genes count as changed, for over-representation: adjusted p
    /// below `padj` and |log2 fold change| greater than `lfc`.
    #[serde(default)]
    pub cutoffs: crate::QuickCutoffs,
    #[serde(default)]
    pub choices: QuickEnrichChoices,
    /// What the results compare, for plot titles and sentences.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparison: Option<crate::QuickComparison>,
    /// The R variable holding `runEnrichment`'s result, also saved as
    /// `results/<object>.rds`; the Enrichment and Gsea plots draw from it.
    pub object: String,
    /// R variables (and `results/<name>.csv`): over-representation's terms
    /// of the genes higher, then lower; GSEA's one table of gene sets.
    pub tables: Vec<String>,
    /// Relative to the project until resolved by the daemon: `results`.
    pub directory: String,
}

/// How enrichment runs; Find Enriched Pathways' choices, kept on the card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuickEnrichChoices {
    #[serde(default)]
    pub method: QuickEnrichMethod,
    #[serde(default)]
    pub sets: QuickGeneSets,
    /// With [`QuickGeneSets::Gmt`]: the user's GMT file of gene symbols.
    /// A file outside the project is copied into `data/` when the request
    /// runs, and recorded by its path there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gmt: Option<String>,
    /// Terms or gene sets pass with an adjusted p below this.
    #[serde(default = "default_term_padj")]
    pub term_padj: f64,
    /// Gene sets of this many genes, inclusive.
    #[serde(default = "default_min_size")]
    pub min_size: u32,
    #[serde(default = "default_max_size")]
    pub max_size: u32,
    /// Merge similar GO terms (`clusterProfiler::simplify`); only
    /// over-representation with clusterProfiler on GO.
    #[serde(default)]
    pub simplify: bool,
}

fn default_term_padj() -> f64 {
    0.05
}

fn default_min_size() -> u32 {
    10
}

fn default_max_size() -> u32 {
    500
}

impl Default for QuickEnrichChoices {
    fn default() -> Self {
        Self {
            method: QuickEnrichMethod::default(),
            sets: QuickGeneSets::default(),
            gmt: None,
            term_padj: default_term_padj(),
            min_size: default_min_size(),
            max_size: default_max_size(),
            simplify: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickEnrichMethod {
    /// Over-representation with clusterProfiler, offline for GO.
    #[default]
    ClusterProfiler,
    /// Over-representation with g:Profiler: the gene lists go to the
    /// g:Profiler website.
    GProfiler,
    /// Gene set enrichment analysis with fgsea, seeded.
    Fgsea,
}

impl QuickEnrichMethod {
    pub const fn is_gsea(self) -> bool {
        matches!(self, Self::Fgsea)
    }
}

/// The gene sets tested.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickGeneSets {
    /// GO biological process (Juanjose, 2026-11-21: the default).
    #[default]
    GoBp,
    GoCc,
    GoMf,
    /// KEGG pathways.
    Kegg,
    Reactome,
    WikiPathways,
    Transfac,
    /// [`QuickEnrichChoices::gmt`].
    Gmt,
}

impl QuickGeneSets {
    pub const ALL: [Self; 8] = [
        Self::GoBp,
        Self::GoCc,
        Self::GoMf,
        Self::Kegg,
        Self::Reactome,
        Self::WikiPathways,
        Self::Transfac,
        Self::Gmt,
    ];

    pub const fn is_go(self) -> bool {
        matches!(self, Self::GoBp | Self::GoCc | Self::GoMf)
    }
}
