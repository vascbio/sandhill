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
    /// Gene Ontology over-representation of the changed genes.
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

/// Settings of [`QuickRequest::Enrich`]: Gene Ontology over-representation
/// of a differential expression results table with clusterProfiler's
/// `enrichGO`, all three ontologies, up and down genes tested apart, the
/// background being every gene tested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuickEnrichSettings {
    /// The gene ID column and what its IDs are.
    pub gene: String,
    pub ids: crate::GeneIds,
    /// `human` or `mouse`.
    pub organism: String,
    pub fc: String,
    pub padj: String,
    #[serde(default)]
    pub cutoffs: crate::QuickCutoffs,
    /// R variables (and `results/<name>.csv`) for the terms of the genes
    /// higher and lower.
    pub up: String,
    pub down: String,
    /// Relative to the project until resolved by the daemon: `results`.
    pub directory: String,
}
