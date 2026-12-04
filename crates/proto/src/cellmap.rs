//! A session's cell map and its downloads.

use serde::{Deserialize, Serialize};

/// The error returned by the quiet cell map calls while a session is busy.
pub const CELLMAP_BUSY: &str = "the session is busy running code; try again once it is idle";
pub const CELLMAP_MAX_CELLS: u64 = 10_000_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapTarget {
    /// The Variables path to the owning object.
    pub path: Vec<String>,
    /// The row's embedding, if it represents one. Otherwise choose a default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CellMapObject {
    AnnData,
    Seurat,
    SingleCellExperiment,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapDescription {
    pub kind: CellMapObject,
    pub cells: u64,
    /// When true, embeddings and columns are omitted from the scan.
    pub too_large: bool,
    pub embeddings: Vec<CellMapEmbedding>,
    pub columns: Vec<CellMapColumn>,
    pub has_genes: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapEmbedding {
    pub name: String,
    pub components: u32,
    pub fingerprint: CellMapFingerprint,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapFingerprint {
    pub cells: u64,
    pub shape: [u64; 2],
    /// Opaque hash of a small, deterministic sample of positions.
    pub sample_hash: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CellMapColumnKind {
    Category,
    Number,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapColumn {
    pub name: String,
    pub kind: CellMapColumnKind,
    /// Number of categories (including unused levels), or of finite numeric entries.
    pub values: u64,
    /// The object's palette in category code order, when supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CellMapSource {
    Column { name: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapPoints {
    pub cells: u64,
    pub missing: u64,
    /// Interleaved little-endian f32 pairs, with two NaNs for a missing position.
    pub transfer: CellMapTransfer,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapValues {
    pub cells: u64,
    pub kind: CellMapColumnKind,
    /// Little-endian f64 values (NaN for missing), or little-endian i32
    /// category codes (-1 for missing) followed by a UTF-8 JSON array of labels.
    pub transfer: CellMapTransfer,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapNames {
    pub cells: u64,
    /// A UTF-8 JSON array of barcodes (null if absent).
    pub transfer: CellMapTransfer,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapTransfer {
    pub id: String,
    /// The number of decoded bytes. A zero-sized transfer needs no reads.
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapChunk {
    pub offset: u64,
    /// Up to [`crate::MAX_READ_BYTES`] decoded bytes, base64 encoded.
    pub data: String,
}
