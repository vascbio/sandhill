//! Study metadata and progress for starting a bulk analysis from NCBI GEO.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The column added by loading counts together with their GEO annotation.
pub const GEO_SYMBOL_COLUMN: &str = "gene_symbol";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoStudy {
    pub accession: String,
    pub url: String,
    pub title: String,
    pub organism: String,
    pub summary: String,
    /// For a ready study, only the samples present in the GEO counts.
    pub samples: Vec<GeoSample>,
    pub labels: Vec<String>,
    pub suggested_group: Option<String>,
    pub availability: GeoAvailability,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoSample {
    pub gsm: String,
    pub title: String,
    pub characteristics: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum GeoAvailability {
    Ready { genome: String },
    NoCounts,
    SuperSeries { parts: Vec<String> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GeoStage {
    LookingUp,
    Counts,
    Matrix,
    Annotation,
    Creating,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoProgress {
    pub stage: GeoStage,
    pub done: u64,
    /// The size of the current download, when GEO supplies it.
    pub total: Option<u64>,
}
