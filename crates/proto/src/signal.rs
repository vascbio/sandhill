//! The Signal tab's calls: the signal of bigWig tracks over a window of
//! one chromosome, summarised by the daemon beside the files
//! (`docs/design/done/genome-browser-plan.md`, section 3).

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
/// (`docs/design/done/genome-browser-plan.md`, section 4).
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
    /// A ChIP-seq control's track: grey under the group it serves, on the
    /// same scale, never in the group's mean (`docs/design/chip-cut-plan.md`,
    /// section 11).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<crate::ChipControlKind>,
    /// What the track's values are multiplied by to draw it at its own
    /// size: 2 for a CUT&RUN or CUT&Tag IgG nf-core halved (its
    /// `igg_scale_factor`, Juanjose, 2026-12-09, Q1188); none for 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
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
    /// ChIP-seq's peaks, said gained and lost rather than opened and
    /// closed (`RegionWords`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chip: bool,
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

/// Where the changed regions' BED files are written for Copy the Tracks
/// to This Mac (phase 4 of `docs/design/done/genome-browser-plan.md`,
/// section 7), in the analysis: made again from Find changed regions'
/// table each time Copy the Tracks is pressed, never by its review.
pub const SIGNAL_BROWSER_DIR: &str = "results/browser";
/// The opened and closed regions' BED files there.
pub const SIGNAL_OPENED_BED: &str = "changed-regions-opened.bed";
pub const SIGNAL_CLOSED_BED: &str = "changed-regions-closed.bed";
/// The open regions' name in the copied folder.
pub const SIGNAL_OPEN_BED: &str = "open-regions.bed";
/// The IGV session the copied folder holds, written on the Mac.
pub const SIGNAL_IGV_SESSION: &str = "igv_session.xml";

/// The answer to [`crate::Call::SignalCopy`]: what Copy the Tracks to
/// This Mac copies, each file with its size now.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignalCopy {
    /// The analysis's name, for the folder made on the Mac.
    pub name: String,
    /// The tracks (each group's, then its samples'), the open regions and,
    /// once Find changed regions has run, the opened and closed regions.
    pub files: Vec<SignalCopyFile>,
    /// The comparison, once Find changed regions has run: opened means
    /// more signal in `higher` than in `lower`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub higher: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lower: Option<String>,
    /// The reference's genome, "GRCh38".
    pub genome: String,
    /// ChIP-seq's peaks, said gained and lost.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chip: bool,
}

/// One file Copy the Tracks copies.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignalCopyFile {
    /// On the daemon's machine.
    pub path: String,
    /// Its name in the copied folder.
    pub name: String,
    pub bytes: u64,
    pub kind: SignalCopyKind,
    /// A track's group, and its sample for a sample's track.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample: Option<String>,
    /// The regions a BED file holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regions: Option<u64>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SignalCopyKind {
    /// A bigWig track.
    #[default]
    Track,
    /// The consensus regions.
    OpenRegions,
    /// The changed regions with more signal in the comparison's first
    /// group, and with less.
    Opened,
    Closed,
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

/// A Signal figure's own settings, in `QuickSettings.signal` (phase 3 of
/// `docs/design/done/genome-browser-plan.md`, section 6): R reads the run's
/// bigWig tracks with rtracklayer and draws them as the tab does, on one
/// scale, in the same columns.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct QuickSignal {
    /// What a figure saved from the tab is of: the gene in view, "KLK3",
    /// or the place, "chr19:50,840,001-50,884,000". The figure is "Signal
    /// at KLK3" ([`signal_label`]). Empty for the step's own picture.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The stretch a figure saved from the tab shows, as it showed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<SignalPlace>,
    /// Every track of the run, the groups' and the samples', as the
    /// analysis's record has them: relative to the project until the
    /// daemon resolves them.
    #[serde(default)]
    pub tracks: Vec<QuickSignalTrack>,
    /// Samples left out in Read quality: drawn faint with Every sample,
    /// left out of a group's mean and of the scale.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
    /// The genes in the stretch with the transcript drawn for each, as the
    /// tab drew them, so the figure needs no gene file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub genes: Vec<SignalGene>,
    /// What the genes come from, "GENCODE 50".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub annotation: String,
    /// The genome, "GRCh38".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub genome: String,
    /// The step's own picture: how many of the most changed regions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regions: Option<u32>,
    /// For checks only: R gives each row's columns back in its facts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub columns_in_facts: bool,
}

/// The stretch a Signal figure shows: `start..end` of `chromosome`
/// (0-based, the end excluded), read in columns of `detail` bases from
/// the chromosome's start, as the tab read it ([`signal_detail`]).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignalPlace {
    pub chromosome: String,
    pub start: u32,
    pub end: u32,
    pub detail: u32,
}

/// One bigWig track of the run, for a Signal figure.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuickSignalTrack {
    pub group: String,
    /// The sample, for a sample's track; none for the group's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample: Option<String>,
    pub path: String,
    /// ChIP-seq: a control's track, grey under its group and never in the
    /// group's mean (`docs/design/chip-cut-plan.md`, section 11).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<crate::ChipControlKind>,
    /// What the track's values are multiplied by to draw it at its own
    /// size: 2 for a CUT&RUN or CUT&Tag IgG nf-core halved (its
    /// `igg_scale_factor`, Juanjose, 2026-12-09, Q1188); none for 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
}

/// How many of the most changed regions the step's own picture shows.
pub const SIGNAL_TOP_REGIONS: u32 = 6;

/// A Signal figure saved from the tab: "Signal at KLK3".
pub fn signal_label(name: &str) -> String {
    format!("Signal at {name}")
}

/// The step's own picture's name.
pub const SIGNAL_TOP_LABEL: &str = "Signal at the most changed regions";

/// The one scale's top: the highest value in view rounded up to 1, 1.5,
/// 2, 2.5, 3, 4, 5, 6 or 8 times a power of ten; 1 when nothing is in
/// view. The tab and the figures R draws use the same (`signal_top` in
/// `quick.R`), so a figure's heights are the tab's.
pub fn signal_scale_top(highest: f64) -> f64 {
    if !(highest.is_finite()) || highest <= 0.0 {
        return 1.0;
    }
    let power = 10f64.powf(highest.log10().floor());
    for times in [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0] {
        // Twelve significant digits, so 4 × 0.1 is 0.4.
        let top: f64 = format!("{:.12e}", power * times)
            .parse()
            .unwrap_or(power * times);
        if top >= highest * (1.0 - 1e-9) {
            return top;
        }
    }
    power * 10.0
}

/// The columns' width for a view `bases_per_point` wide: the largest
/// power of two bases a column no coarser than a point, so the screen
/// never shows fewer columns than points. Columns start at multiples of
/// it from the chromosome's start.
pub fn signal_detail(bases_per_point: f64) -> u32 {
    if !(bases_per_point.is_finite()) || bases_per_point <= 1.0 {
        return 1;
    }
    let power = bases_per_point.log2().floor().clamp(0.0, 30.0) as u32;
    1u32 << power
}

/// Going to a changed region shows it in the middle, twenty times its
/// width (section 5)...
pub const SIGNAL_REGION_ROOM: f64 = 20.0;
/// ...never less than this many bases, as going to a gene.
pub const SIGNAL_LEAST_VIEW: f64 = 10_000.0;

/// The view around a changed region `start..end` of a chromosome of
/// `length` bases, as `(start, width)`: the region in the middle, twenty
/// times its width, never less than [`SIGNAL_LEAST_VIEW`], kept inside
/// the chromosome. The tab goes there, and the step's own picture draws
/// each region so.
pub fn signal_region_view(start: u32, end: u32, length: f64) -> (f64, f64) {
    let region = f64::from(end.saturating_sub(start)).max(1.0);
    let length = length.max(1.0);
    let width = (region * SIGNAL_REGION_ROOM)
        .max(SIGNAL_LEAST_VIEW)
        .min(length);
    let middle = f64::from(start) + region / 2.0;
    let start = (middle - width / 2.0).clamp(0.0, length - width);
    (start, width)
}

/// The tracks of an ATAC-seq analysis's run, as a Signal figure records
/// them (relative to the project), and the samples left out in Read
/// quality; none before Find the peaks.
pub fn signal_tracks(analysis: &crate::GuidedAnalysis) -> (Vec<QuickSignalTrack>, Vec<String>) {
    let tracks = analysis
        .reads
        .as_ref()
        .and_then(|reads| reads.pipeline.as_deref())
        .and_then(|pipeline| pipeline.atac.as_ref())
        .map(|atac| {
            atac.outputs
                .tracks
                .iter()
                .filter_map(|track| {
                    Some(QuickSignalTrack {
                        group: track.group.clone()?,
                        sample: track.sample.clone(),
                        path: track.path.clone(),
                        control: track.control,
                        scale: track.scale,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let left_out = analysis
        .steps
        .iter()
        .filter(|step| step.id == crate::GuidedStepId::FindPeaks)
        .flat_map(|step| &step.left_out)
        .map(|left| left.sample.clone())
        .collect();
    (tracks, left_out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn the_scale_rounds_up_to_a_plain_number() {
        assert_eq!(signal_scale_top(9.2), 10.0);
        assert_eq!(signal_scale_top(10.0), 10.0);
        assert_eq!(signal_scale_top(11.0), 15.0);
        assert_eq!(signal_scale_top(0.37), 0.4);
        assert_eq!(signal_scale_top(0.0), 1.0);
        assert_eq!(signal_scale_top(f64::NAN), 1.0);
        assert_eq!(signal_detail(32.35), 32);
        assert_eq!(signal_detail(0.5), 1);
    }

    #[test]
    fn a_region_is_shown_in_the_middle_twenty_times_its_width() {
        // KLK3's enhancer, 688 bases: 13,760 bases, the region centred.
        let (start, width) = signal_region_view(50_850_402, 50_851_090, 58_617_616.0);
        assert_eq!(width, 13_760.0);
        assert_eq!(start + width / 2.0, 50_850_402.0 + 688.0 / 2.0);
        // A small region: never less than 10 kb; near the start: inside.
        assert_eq!(signal_region_view(100, 300, 1e6), (0.0, 10_000.0));
        assert_eq!(signal_region_view(100, 300, 5_000.0), (0.0, 5_000.0));
    }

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
