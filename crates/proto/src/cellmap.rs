//! A session's cell map and its downloads.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The error returned by the quiet cell map calls while a session is busy.
pub const CELLMAP_BUSY: &str = "the session is busy running code; try again once it is idle";
pub const CELLMAP_MAX_CELLS: u64 = 10_000_000;
/// The error for a column, a gene or a matrix that the object doesn't have.
pub const CELLMAP_ABSENT: &str = "the object doesn't have it";
/// The error for a read the session didn't finish in time.
pub const CELLMAP_SLOW: &str = "the session took more than five minutes to read it";
/// The error for picked cells whose object has other cells, positions or
/// names than the map read.
pub const CELLMAP_CHANGED: &str = "the object's cells have changed since the map read them";
/// The error for a figure whose object has other values than the map read.
pub const CELLMAP_RECOLOURED: &str = "the object's values have changed since the map read them";
/// The error for a name that the session or the object uses already.
pub const CELLMAP_NAME_USED: &str = "the name is already used";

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
    /// Where expression values can be read, the one the object's own tool
    /// plots from first.
    #[serde(default)]
    pub matrices: Vec<CellMapMatrixInfo>,
}

/// A place in the object that holds expression values, genes by cells.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CellMapMatrix {
    /// An AnnData's `raw.X`.
    Raw,
    /// An AnnData's `X`.
    X,
    /// An AnnData's `layers[name]`.
    Layer { name: String },
    /// A layer of a Seurat assay. One split by sample (`data.1`, `data.2`)
    /// is one layer here, under the name they share (`data`).
    SeuratLayer { assay: String, layer: String },
    /// A SingleCellExperiment's `assay(x, name)`.
    Assay { name: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapMatrixInfo {
    pub matrix: CellMapMatrix,
    pub genes: u64,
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
    Column {
        name: String,
    },
    /// A gene's values in `matrix`.
    Gene {
        /// Its name exactly as the matrix has it.
        name: String,
        /// Which of the genes of that name, from 1 in the matrix's order.
        /// Without it, a name that several genes share is refused.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nth: Option<u32>,
        matrix: CellMapMatrix,
    },
}

/// Two components of an embedding.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapPlace {
    pub embedding: String,
    /// From 1.
    pub components: [u32; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapPoints {
    pub cells: u64,
    pub missing: u64,
    /// A hash of the positions sent, equal only for the same bytes.
    #[serde(default)]
    pub hash: String,
    /// The hash of the other positions asked about, read in the same
    /// moment, when the object still has them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beside: Option<String>,
    /// Interleaved little-endian f32 pairs, with two NaNs for a missing position.
    pub transfer: CellMapTransfer,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapValues {
    pub cells: u64,
    pub kind: CellMapColumnKind,
    /// A hash of the values sent, equal only for the same bytes.
    #[serde(default)]
    pub hash: String,
    /// The hash of the positions asked about, read in the same moment as
    /// the values: [`CellMapPoints::hash`] when the object still has them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub positions: Option<String>,
    /// Little-endian f64 values (NaN for missing), or little-endian i32
    /// category codes (-1 for missing) followed by a UTF-8 JSON array of labels.
    pub transfer: CellMapTransfer,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapNames {
    pub cells: u64,
    /// A hash of the names sent, equal only for the same bytes.
    #[serde(default)]
    pub hash: String,
    /// The hash of the positions asked for with them, as they were beside
    /// the names: [`CellMapPoints::hash`] when the object still has them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub positions: Option<String>,
    /// What code about picked cells needs to know, given with positions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<CellMapInSession>,
    /// A UTF-8 JSON array of barcodes (null if absent).
    pub transfer: CellMapTransfer,
}

/// An object as code in its session writes it, and the names in use there.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapInSession {
    /// `adata`, `samples$pbmc`.
    pub code: String,
    /// An AnnData that reads its values from its file (backed mode).
    #[serde(default)]
    pub on_disk: bool,
    /// The embedding asked about is a sparse matrix (an AnnData's).
    #[serde(default)]
    pub sparse: bool,
    /// The folder the session is in, which paths in code start from.
    #[serde(default)]
    pub folder: String,
    /// The session's variables, and the names code must not take: the
    /// language's own and the object's.
    pub variables: Vec<String>,
    pub reserved: Vec<String>,
    /// The columns of `obs`, `meta.data` or `colData`, and the names a
    /// column can't have (a Seurat object's assays and reductions).
    pub columns: Vec<String>,
    #[serde(default)]
    pub reserved_columns: Vec<String>,
    /// The packages that draw figures it has, with their versions; for a
    /// Seurat object SeuratObject's too.
    #[serde(default)]
    pub packages: BTreeMap<String, String>,
    /// Each assay's key in a Seurat object: `RNA`'s is `rna_`.
    #[serde(default)]
    pub keys: BTreeMap<String, String>,
}

/// Code about a map's cells, to run if the object still has them.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapSend {
    pub code: String,
    /// The variable the code makes, or the object's `column`; empty when
    /// it makes none.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub column: bool,
    /// Whether it may take the place of one there is.
    #[serde(default)]
    pub replace: bool,
    /// The file the code reads the cells from, when they are many.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<CellMapPickFile>,
    /// The values the code draws, which the object must still have too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<CellMapValuesSeen>,
}

/// Values as a map read them.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapValuesSeen {
    pub source: CellMapSource,
    pub hash: String,
}

/// A new file listing picked cells, one a line.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapPickFile {
    pub path: String,
    /// One bit a cell in the object's order, the lowest bit of each byte
    /// first, in base64.
    pub cells: String,
    pub lines: CellMapPickLines,
}

/// What a line of a file of picked cells has.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CellMapPickLines {
    /// The cell's name.
    Names,
    /// Its number, as the session's language counts, a tab and its name.
    NumbersAndNames,
    /// Its number alone.
    Numbers,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapGenes {
    pub genes: u64,
    /// A hash of the names sent, equal only for the same bytes.
    #[serde(default)]
    pub hash: String,
    /// UTF-8 JSON, a [`CellMapGeneNames`].
    pub transfer: CellMapTransfer,
}

/// The genes of a matrix, in its order.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellMapGeneNames {
    pub names: Vec<Option<String>>,
    /// Their symbols, when the names are Ensembl IDs and the object also
    /// has a column of symbols.
    #[serde(default)]
    pub symbols: Option<Vec<Option<String>>>,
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
