//! The Signal tab's calls: the signal of bigWig tracks over a window of
//! one chromosome, summarised by the daemon beside the files
//! (`docs/design/genome-browser-plan.md`, section 3).

use serde::{Deserialize, Serialize};

/// The most columns [`crate::Call::SignalRead`] summarises a window into.
pub const SIGNAL_MAX_COLUMNS: u32 = 8192;
/// The most tracks one [`crate::Call::SignalRead`] reads.
pub const SIGNAL_MAX_TRACKS: usize = 64;

/// The answer to [`crate::Call::SignalRead`]: each track's signal over
/// `start..end` of `chromosome` (0-based, end excluded), in `columns`
/// columns. Column `i` covers `start + i * (end - start) / columns` up to
/// the next column's start, in whole bases, so the columns cover the
/// window with no gap or overlap. `columns` is the number asked for, or
/// the window's width when that is smaller.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SignalColumns {
    pub chromosome: String,
    pub start: u32,
    pub end: u32,
    pub columns: u32,
    pub tracks: Vec<SignalTrack>,
}

/// One track's columns, in the order the tracks were asked for.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SignalTrack {
    pub path: String,
    /// The file's size and date when it was read; a change means the
    /// columns kept for it are out of date.
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub mtime_ms: i64,
    /// The detail read: 0 for the file's base-by-base data, otherwise the
    /// bases summarised by each record of the summary level used.
    #[serde(default)]
    pub level: u32,
    /// The mean signal over the bases with data in each column, as
    /// little-endian 32-bit floats in base64; NaN where a column has none.
    #[serde(default)]
    pub mean: String,
    /// The highest value in each column, the same way.
    #[serde(default)]
    pub max: String,
    /// Why the track couldn't be read (its file is gone, or isn't a
    /// bigWig); the other tracks are still answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// `values` as little-endian 32-bit floats in base64, as
/// [`SignalTrack::mean`] and [`SignalTrack::max`] carry them.
pub fn encode_signal(values: &[f32]) -> String {
    use base64::Engine;
    let mut bytes = Vec::with_capacity(values.len() * 4);
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The numbers of [`SignalTrack::mean`] or [`SignalTrack::max`].
pub fn decode_signal(text: &str) -> Result<Vec<f32>, base64::DecodeError> {
    let bytes = crate::decode_base64(text)?;
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|four| f32::from_le_bytes(*four))
        .collect())
}

/// The Signal's gene file's folder, in the reference release folder
/// beside Nearby genes' gene table, made once per release
/// (`docs/design/genome-browser-plan.md`, section 4).
pub const SIGNAL_GENE_DIR: &str = "signal-genes";
/// The most genes [`crate::Call::SignalGenes`] answers for one window.
pub const SIGNAL_MAX_GENES: usize = 3000;
/// The most regions [`crate::Call::SignalRegions`] answers for one window,
/// after neighbours closer than a column are joined.
pub const SIGNAL_MAX_REGIONS: usize = 5000;
/// The most genes [`crate::Call::SignalFindGene`] suggests.
pub const SIGNAL_MAX_FOUND: usize = 12;

/// The answer to [`crate::Call::SignalDescribe`]: what the Signal tab of
/// an ATAC-seq analysis draws.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SignalDescription {
    /// Every track the run kept, sample and group tracks, as paths on the
    /// daemon's machine.
    pub tracks: Vec<SignalTrackInfo>,
    /// The chromosomes the tracks know, with their lengths, in the order
    /// of the first track's header.
    pub chromosomes: Vec<SignalChromosome>,
    /// The consensus regions' BED file (the open regions), when there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regions: Option<String>,
    /// The gene file's state.
    pub genes: SignalGeneFile,
    /// The genome's name, "GRCh38".
    pub genome: String,
    /// Samples left out in Read quality: their tracks stay, drawn faint.
    #[serde(default)]
    pub left_out: Vec<String>,
    /// The run went on without group tracks: a group's row is the mean of
    /// its samples' tracks.
    #[serde(default)]
    pub groups_skipped: bool,
}

/// One bigWig track of the run.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignalTrackInfo {
    pub path: String,
    pub group: String,
    /// The sample, for a sample's track; none for a group's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample: Option<String>,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignalChromosome {
    pub name: String,
    pub length: u32,
}

/// The gene file the Genes row reads.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignalGeneFile {
    /// What it is made from, "GENCODE 50".
    pub annotation: String,
    /// Made and kept; otherwise the first [`crate::Call::SignalGenes`]
    /// makes it (about ten seconds for human).
    pub ready: bool,
    /// Why there can be none (the run's annotation isn't on record).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The answer to [`crate::Call::SignalGenes`].
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignalGenes {
    pub genes: Vec<SignalGene>,
    /// More genes overlap the window than were answered.
    #[serde(default)]
    pub more: bool,
}

/// A gene with its one transcript, places 0-based with the end excluded.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignalGene {
    pub name: String,
    pub id: String,
    /// GENCODE's `gene_type`: `protein_coding`, `lncRNA`…
    pub kind: String,
    pub start: u32,
    pub end: u32,
    /// `+`, `-` or `.`.
    pub strand: String,
    /// The transcript's exons, in order along the genome.
    pub exons: Vec<(u32, u32)>,
    /// Its coding part, start and stop codons included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coding: Option<(u32, u32)>,
}

/// A gene [`crate::Call::SignalFindGene`] found.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignalFound {
    pub name: String,
    pub id: String,
    pub chromosome: String,
    pub start: u32,
    pub end: u32,
    pub strand: String,
}

/// The answer to [`crate::Call::SignalRegions`]: the regions overlapping
/// the window, neighbours closer than a column joined into one.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignalRegions {
    pub regions: Vec<(u32, u32)>,
    /// How many of the file's regions overlap the window.
    pub total: u32,
}

/// The most rows [`crate::Call::SignalChanged`] answers at once.
pub const SIGNAL_MAX_ROWS: u32 = 1000;

/// Which changed regions the Signal's list shows (section 5).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum SignalChangeFilter {
    #[default]
    All,
    /// More signal in the comparison's first group.
    Opened,
    /// Less.
    Closed,
}

/// The order of the Signal's list (question GB4, Q943).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum SignalChangeOrder {
    /// The biggest change first, by the size of the log2 fold change.
    #[default]
    Biggest,
    /// The most certain first, by the adjusted p-value.
    Certain,
}

/// One changed region of Find changed regions' table.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SignalChange {
    /// The region's id as the table has it, `chr19:50850403-50851090`.
    pub id: String,
    pub chromosome: String,
    /// 0-based, the end excluded.
    pub start: u32,
    pub end: u32,
    /// The log2 fold change: above zero opened, below closed.
    pub fold: f64,
    /// The adjusted p-value; 0 where it is below what a number can hold.
    pub padj: f64,
    /// Nearby genes' nearest gene, when the table carries it.
    #[serde(default)]
    pub gene: String,
    /// Where the region falls, as Nearby genes says it ("Promoter",
    /// "First intron", "Between genes").
    #[serde(default)]
    pub place: String,
    /// From the nearest gene's start, in bases (negative before it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance: Option<i64>,
}

/// The answer to [`crate::Call::SignalChanged`]: a page of the changed
/// regions in the order and filter asked for.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SignalChangedPage {
    /// Find changed regions has run and its table was read; when false
    /// the rest is empty.
    pub ran: bool,
    /// The comparison's table, as the Guide names it, and its file.
    #[serde(default)]
    pub table: String,
    #[serde(default)]
    pub file: String,
    /// The comparison: `higher` against `lower` ("R1881" against
    /// "Vehicle"); opened means more signal in `higher`.
    #[serde(default)]
    pub higher: String,
    #[serde(default)]
    pub lower: String,
    /// The cutoffs the step used: adjusted p below `padj`, and the size of
    /// the log2 fold change above `lfc`.
    #[serde(default)]
    pub padj: f64,
    #[serde(default)]
    pub lfc: f64,
    /// The changed regions in each direction, whatever the filter.
    #[serde(default)]
    pub opened: u32,
    #[serde(default)]
    pub closed: u32,
    /// The rows in the filter.
    #[serde(default)]
    pub total: u32,
    /// The place of `rows[0]` in the filter's order.
    #[serde(default)]
    pub offset: u32,
    #[serde(default)]
    pub rows: Vec<SignalChange>,
    /// Where the region asked for with `find` is in this order and
    /// filter, when it is in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub found: Option<u32>,
    /// The table's size and date: a change means the step ran again.
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub mtime_ms: i64,
}

/// A changed region drawn in the Changed regions row, neighbours of the
/// same direction closer than a column joined.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignalChangedBar {
    pub start: u32,
    pub end: u32,
    pub opened: bool,
}

/// The answer to [`crate::Call::SignalChangedIn`].
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignalChangedRegions {
    /// Find changed regions has run.
    pub ran: bool,
    pub regions: Vec<SignalChangedBar>,
    /// How many changed regions overlap the window.
    pub total: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// Every float, NaN included, comes back as the same bits.
        #[test]
        fn signal_numbers_round_trip(bits in proptest::collection::vec(any::<u32>(), 0..300)) {
            let values: Vec<f32> = bits.iter().map(|b| f32::from_bits(*b)).collect();
            let back = decode_signal(&encode_signal(&values)).unwrap();
            prop_assert_eq!(
                back.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                bits
            );
        }
    }
}
