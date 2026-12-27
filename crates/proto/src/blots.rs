//! Western blot (`docs/design/western-qpcr-plan.md`, sections 3 to 5;
//! phase 3): the imager's pictures read and checked, the lanes and what
//! each holds, and the bands' numbers after their background. The
//! person's changes are kept apart from what Sandhill found, as RT-qPCR's
//! are, and every coordinate is in the original picture's pixels.

use serde::{Deserialize, Serialize};

use crate::{GuidedCheck, ImageSamples};

/// One row for each picture: file, SHA-256, membrane, what it shows,
/// sizes, depth, the brightest pixel and the saturated pixels.
pub const BLOTS_PICTURES: &str = "results/blots/pictures.tsv";
/// One row for each lane of each membrane: its edges and what it holds.
pub const BLOTS_LANES: &str = "results/blots/lanes.tsv";
/// One row for each lane and band: volume, raw sum, background, pixels,
/// size, saturated pixels, faint, fixed by hand.
pub const BLOTS_BANDS: &str = "results/blots/bands.tsv";
/// Your samples' table.
pub const BLOTS_SAMPLE_GROUPS: &str = "results/blots/sample-groups.tsv";
/// Normalise: one row for each lane and protein, its band, its loading
/// control and the two divided.
pub const BLOTS_NORMALISED: &str = "results/blots/normalised.tsv";
/// Normalise: one row for each lane, its loading control's numbers, for
/// the step's two figures.
pub const BLOTS_LOADING: &str = "results/blots/loading.tsv";
/// Normalise's linear range (phase 5, Q1162): each antibody's signal in
/// each step of the dilution series, and the range it follows.
pub const BLOTS_LINEAR: &str = "results/blots/linear-range.tsv";
/// The log–log fit a run of series steps must reach to count as linear.
pub const BLOT_LINEAR_R2: f64 = 0.98;
/// The log–log slope a run of series steps must have to follow the load
/// in proportion (Q1203): 1 is in proportion (Janes 2015, y = bx), and
/// 0.8 to 1.25 is as far either side of it on the log scale, a twofold
/// difference in load read as 1.74- to 2.38-fold.
pub const BLOT_LINEAR_SLOPE: (f64, f64) = (0.8, 1.25);
/// One value for each sample and protein (log2), what Compare groups
/// tests; lanes of one sample are averaged first.
pub const BLOTS_SAMPLES: &str = "results/blots/samples.tsv";
/// Compare groups' fold changes.
pub const BLOTS_COMPARE: &str = "results/blots/compare.tsv";
/// The blot for a figure: `blot-figure.png`, `.pdf` and `.tif`.
pub const BLOTS_FIGURE_DIR: &str = "results/figures/blot";
/// The uncropped blots: one PDF and the list of original files.
pub const BLOTS_UNCROPPED_DIR: &str = "results/figures/uncropped";
/// Each lane's profile and background, for the Bands step's chart.
pub const BLOTS_PROFILES: &str = ".sandhill/blots/profiles.json";

/// What a picture shows (section 3).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BlotRole {
    #[default]
    Interest,
    /// One housekeeping protein (GAPDH, β-actin, tubulin…).
    LoadingProtein,
    /// A stain of everything on the membrane.
    LoadingTotal,
    /// The white-light picture of the ladder.
    Marker,
    NotUsed,
}

impl BlotRole {
    pub fn label(self) -> &'static str {
        match self {
            Self::Interest => "Protein of interest",
            Self::LoadingProtein => "Loading control, one protein",
            Self::LoadingTotal => "Loading control, total protein",
            Self::Marker => "Marker picture",
            Self::NotUsed => "Not used",
        }
    }
}

/// A picture found in the folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlotCandidate {
    /// Its full path where it is kept.
    pub source: String,
    /// Its path inside the folder chosen.
    pub relative: String,
    pub bytes: u64,
}

/// A file set aside, with why, in plain words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlotAside {
    pub file: String,
    pub reason: String,
    /// A display copy that can still be measured when it is the only
    /// picture of its blot ("This is the only picture I have").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub display_copy: bool,
}

/// What Find Blots found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlotFound {
    pub pictures: Vec<BlotCandidate>,
    pub aside: Vec<BlotAside>,
}

/// A picture as Your blots shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlotPicture {
    /// Its file under `data/`, with `#page` for a page after the first.
    pub id: String,
    pub file: String,
    #[serde(default)]
    pub page: u32,
    pub sha256: String,
    pub width: u32,
    pub height: u32,
    pub stored_bits: u32,
    /// The bits the camera filled: 12 of 16 when nothing passes 4,095.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub real_bits: Option<u32>,
    #[serde(default)]
    pub float: bool,
    /// `grey`, `grey stored as colour` or `colour`.
    pub colour: String,
    #[serde(default)]
    pub alpha: bool,
    pub compression: String,
    #[serde(default)]
    pub software: String,
    pub brightest: f64,
    /// The value at which a pixel ran out of range: 65,535, 4,095, 255,
    /// LI-COR's 65,504, or 0 for a dark-band 8-bit copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    pub saturated: u64,
    /// Bands darker than the ground (film, colour stains).
    #[serde(default)]
    pub dark_bands: bool,
    /// Why this is a picture saved for display, when it is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_copy: Option<String>,
    /// Seconds, read from the file's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposure: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protein: Option<String>,
    /// Still Sandhill's guess from the name.
    #[serde(default)]
    pub guessed: bool,
    pub role: BlotRole,
    pub membrane: u32,
    /// For looking only: dark bands on light, and as the imager saved it,
    /// relative to the project, with the scale from the original's pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_saved: Option<String>,
    #[serde(default = "one")]
    pub display_scale: f64,
}

fn one() -> f64 {
    1.0
}

/// The person's change to a picture.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BlotPictureEdit {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protein: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<BlotRole>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub membrane: Option<u32>,
}

/// A band's place, whatever protein it is called (Juanjose, 2026-12-26).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlotPlace {
    pub picture: String,
    pub band: u32,
}

/// An antibody, for the methods: "catalog, lot and RRID numbers".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlotAntibody {
    pub protein: String,
    /// The pictures that show it: it stays theirs through another name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<String>,
    #[serde(default)]
    pub maker: String,
    #[serde(default)]
    pub catalogue: String,
    #[serde(default)]
    pub lot: String,
    #[serde(default)]
    pub rrid: String,
    #[serde(default)]
    pub dilution: String,
}

/// Your blots' answers, sent whole with every change.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BlotEdits {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<BlotPictureEdit>,
    /// "This is the only picture I have": the display copies are measured,
    /// with a warning that stays.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub only_picture: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub antibodies: Vec<BlotAntibody>,
}

/// What a lane holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BlotLaneHolds {
    #[default]
    Sample,
    Marker,
    Empty,
    NotUsed,
    /// A step of the dilution series (phase 5): measured for the linear
    /// range, never compared.
    Series,
}

impl BlotLaneHolds {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sample => "Sample",
            Self::Marker => "Marker",
            Self::Empty => "Empty",
            Self::NotUsed => "Not used",
            Self::Series => "Series",
        }
    }
}

/// A lane: its edges at the picture's top row (they lean with `slant`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BlotLane {
    pub left: f64,
    pub right: f64,
    pub holds: BlotLaneHolds,
    #[serde(default)]
    pub sample: String,
    /// µg of protein loaded, from the loading order (phase 5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_ug: Option<f64>,
}

/// A membrane's lanes, shared by every picture of it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BlotMembrane {
    pub membrane: u32,
    /// The pictures the lanes were found on.
    pub found_on: Vec<String>,
    pub lanes: Vec<BlotLane>,
    /// Columns the lanes move per row down the picture.
    #[serde(default)]
    pub slant: f64,
    /// Straighten…: degrees the pictures are turned before anything.
    #[serde(default)]
    pub turn: f64,
    /// Lanes found by Sandhill before any change by hand.
    pub found: u32,
    /// The lanes were placed by "How many lanes?" or moved by hand.
    #[serde(default)]
    pub by_hand: bool,
    /// The marker's bands (rows), when a lane looks like one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marker_rows: Vec<f64>,
    /// Its sizes in kDa, top to bottom.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marker_sizes: Vec<f64>,
    #[serde(default)]
    pub confirmed: bool,
}

/// A band asked for: clicked in one lane of one picture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlotAsk {
    pub picture: String,
    pub band: u32,
    pub lane: u32,
    pub row: f64,
    /// The whole band (Q1141): in every lane the box runs out to where the
    /// band falls back to a tenth of its height above the background, not
    /// from the dip above its peak to the dip below.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
}

/// A band's box moved by hand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlotFix {
    pub picture: String,
    pub band: u32,
    pub lane: u32,
    pub top: f64,
    pub bottom: f64,
}

/// Where a band's background is taken from (question 7).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BlotBackground {
    /// A ball rolled along under the lane's profile.
    #[default]
    UnderProfile,
    /// The median of a thin border above and below each box.
    AroundBox,
}

impl BlotBackground {
    pub fn label(self) -> &'static str {
        match self {
            Self::UnderProfile => "Under the lane’s profile",
            Self::AroundBox => "Around each box",
        }
    }
}

/// A band in one lane of one picture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlotBand {
    pub picture: String,
    pub band: u32,
    pub lane: u32,
    pub top: f64,
    pub bottom: f64,
    pub peak: f64,
    /// Its light above the background, added up over the box.
    pub volume: f64,
    pub raw: f64,
    pub background: f64,
    pub pixels: u64,
    pub saturated: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kda: Option<f64>,
    /// The faint mark (Q1046, settled by Q1140): under three times the
    /// noise, or under a tenth of the same band in its strongest lane.
    pub faint: bool,
    #[serde(default)]
    pub below_noise: bool,
    #[serde(default)]
    pub below_tenth: bool,
    #[serde(default)]
    pub fixed: bool,
    /// A second peak beside the box, above or below it on the picture,
    /// joined to it by a dip that stays above a tenth of the band's height:
    /// The whole band would take both (Q1141).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub joined_above: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub joined_below: bool,
}

/// A lane's total protein.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlotTotal {
    pub picture: String,
    pub lane: u32,
    pub volume: f64,
}

/// A lane's profile for the chart: every `step` rows from the top.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BlotProfile {
    pub profile: Vec<f64>,
    pub background: Vec<f64>,
    pub step: u32,
    pub radius: f64,
}

/// The Western blot record in `.sandhill/analysis.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GuidedBlots {
    pub revision: u64,
    /// The pictures linked in `data/`.
    pub sources: Vec<BlotCandidate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aside: Vec<BlotAside>,
    pub pictures: Vec<BlotPicture>,
    #[serde(default)]
    pub edits: BlotEdits,
    /// Your blots' checks in plain words, warnings first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub picture_checks: Vec<GuidedCheck>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub membranes: Vec<BlotMembrane>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lane_checks: Vec<GuidedCheck>,
    #[serde(default)]
    pub samples: ImageSamples,
    /// Your samples as last saved, with the lanes of each: what was said
    /// follows its lanes when a name is corrected. None while only Lanes'
    /// Confirm has filled the step in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub saved_samples: Vec<crate::bench_samples::BenchSample>,
    /// The groups' colours as picked, and of which samples.
    #[serde(
        default,
        skip_serializing_if = "crate::bench_samples::BenchColours::is_empty"
    )]
    pub coloured: crate::bench_samples::BenchColours,
    /// The samples Compare groups last compared: what its chosen pairs are
    /// groups of.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compared: Vec<crate::bench_samples::BenchSample>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asks: Vec<BlotAsk>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fixes: Vec<BlotFix>,
    #[serde(default)]
    pub background: BlotBackground,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bands: Vec<BlotBand>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub totals: Vec<BlotTotal>,
    /// The ball's radius in rows (twice the tallest box).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub band_checks: Vec<GuidedCheck>,
    /// Normalise (phase 4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normalise: Option<BlotNormalise>,
    /// The blot for a figure and the uncropped blots (phase 4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figure: Option<BlotFigure>,
    /// The loading order Experiment design wrote (phase 5): Lanes names
    /// each lane from it, and Your samples takes the groups.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub planned: Vec<crate::PlannedLane>,
}

/// What each band is divided by (question 8).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BlotDivide {
    /// A stain of everything in the lane.
    #[default]
    Total,
    /// One housekeeping protein, by its name.
    Protein(String),
    /// Nothing: each band as measured.
    Nothing,
}

impl BlotDivide {
    /// "total protein", "GAPDH", "nothing".
    pub fn label(&self) -> String {
        match self {
            Self::Total => "total protein".into(),
            Self::Protein(p) => p.clone(),
            Self::Nothing => "nothing".into(),
        }
    }
}

/// How Normalise's table shows each protein.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BlotShow {
    /// The reference group's samples average 1.
    #[default]
    FoldOfReference,
    /// Band ÷ loading control, as it is.
    AsMeasured,
}

/// One lane and protein after Normalise.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BlotNormalised {
    pub membrane: u32,
    pub lane: u32,
    pub sample: String,
    pub group: String,
    pub protein: String,
    pub picture: String,
    pub band: u32,
    pub volume: f64,
    /// What it was divided by: total protein, a housekeeping protein, or
    /// its own total for a modified protein (phospho-AKT ÷ AKT).
    pub divided_by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loading: Option<f64>,
    /// Band ÷ loading control; none when either is missing or not above
    /// its background.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<f64>,
    /// The ratio as a fold of the reference group's samples.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fold: Option<f64>,
    #[serde(default)]
    pub saturated: bool,
    #[serde(default)]
    pub faint: bool,
}

/// One lane's loading control, for Normalise's figures.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BlotLaneLoading {
    pub membrane: u32,
    pub lane: u32,
    pub sample: String,
    pub group: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<f64>,
    /// Its share of the membrane's average lane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_share: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub housekeeping: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub housekeeping_share: Option<f64>,
    #[serde(default)]
    pub housekeeping_saturated: bool,
    /// It stops rising where total protein still does.
    #[serde(default)]
    pub flattened: bool,
}

/// Normalise's answer (section 6).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BlotNormalise {
    pub divide: BlotDivide,
    /// The bands of the protein it divides by: the choice is theirs,
    /// whatever they are called.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub divide_on: Vec<BlotPlace>,
    /// Sandhill's choice and why, in plain words.
    pub suggested: BlotDivide,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub show: BlotShow,
    /// The loading controls measured: total protein first, then the
    /// housekeeping proteins.
    #[serde(default)]
    pub offered: Vec<BlotDivide>,
    /// The group every other is measured against.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// The samples it was chosen among, with their lanes: it follows its
    /// own through another name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub samples: Vec<crate::bench_samples::BenchSample>,
    /// The proteins compared, in the table's order.
    #[serde(default)]
    pub proteins: Vec<String>,
    pub rows: Vec<BlotNormalised>,
    pub lanes: Vec<BlotLaneLoading>,
    /// What Compare groups takes out between blots: `experiment` (Your
    /// samples) or `membrane`, when there is more than one blot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocks: Option<String>,
    /// More than one membrane holds samples.
    #[serde(default)]
    pub several: bool,
    /// Each antibody's linear range from the dilution series (phase 5).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linear: Vec<BlotLinear>,
    pub checks: Vec<GuidedCheck>,
}

/// One antibody's signal along the dilution series, and the run of loads
/// over which it follows the amount loaded (Q1162).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BlotLinear {
    /// The protein, or "Total protein" for the stain.
    pub protein: String,
    pub picture: String,
    pub membrane: u32,
    /// Each series lane: (lane, µg loaded, signal); a lane with no band
    /// above its background has no signal.
    pub points: Vec<(u32, f64, Option<f64>)>,
    /// The range in µg, when 3 or more steps follow the amount.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high: Option<f64>,
    /// The log–log fit over the range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r2: Option<f64>,
    /// The log–log slope over the range: 1 is in proportion (Q1203).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slope: Option<f64>,
    /// The samples' load on the membrane, µg.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub samples_ug: Option<f64>,
}

/// The blot for a figure's choices (section 8; Options…).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BlotFigureOptions {
    /// The membrane cut from, when there are several: the first by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub membrane: Option<u32>,
    /// The lanes shown, in their order; empty: every sample lane as on the
    /// gel. A lane left out or moved draws a dividing line that stays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<u32>,
    /// The proteins' strips from the top; empty: proteins of interest,
    /// then the loading control.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proteins: Vec<String>,
    /// A taller cut that takes in a marker band above and below.
    #[serde(default)]
    pub markers: bool,
}

/// One strip of the blot for a figure: where it was cut and its one
/// linear display range, for the methods.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BlotStrip {
    pub protein: String,
    pub picture: String,
    pub top: f64,
    pub bottom: f64,
    pub low: f64,
    pub high: f64,
}

/// What the blot for a figure and the uncropped blots wrote.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BlotFigure {
    #[serde(default)]
    pub options: BlotFigureOptions,
    pub membrane: u32,
    /// `results/figures/blot/blot-figure.png` and its PDF and TIFF.
    pub png: String,
    pub pdf: String,
    pub tiff: String,
    pub strips: Vec<BlotStrip>,
    /// The band of each of the options' proteins, in their order: none for
    /// total protein.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proteins_on: Vec<Option<BlotPlace>>,
    /// A dividing line stands before each of these positions in the
    /// figure (lanes that didn't sit side by side on the gel).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub splits: Vec<u32>,
    /// One PDF with every whole picture, its lanes and the cuts boxed.
    pub uncropped: String,
    /// The original files with their SHA-256.
    pub originals: String,
}

/// The proteins a picture's "shows" names, top to bottom: "HSP90, PTEN"
/// names its two bands (phase 4, for pictures that hold two proteins).
pub fn blot_protein_names(text: &str) -> Vec<String> {
    text.split([',', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Each band asked on a picture with its name, in the band numbers' order:
/// the bands from the top take the picture's names in turn; with one name,
/// or past the names, a band is the picture's name and its number.
pub fn blot_band_names(blots: &GuidedBlots, picture: &str) -> Vec<(u32, String)> {
    let Some(p) = blots.pictures.iter().find(|p| p.id == picture) else {
        return Vec::new();
    };
    let shown = p.protein.clone().unwrap_or_else(|| {
        let file = p.file.rsplit('/').next().unwrap_or(&p.file);
        file.rsplit_once('.')
            .map_or(file, |(stem, _)| stem)
            .to_string()
    });
    let names = blot_protein_names(&shown);
    // The rows each band was asked at, else measured at.
    let mut rows: Vec<(u32, f64)> = Vec::new();
    for a in blots.asks.iter().filter(|a| a.picture == picture) {
        if !rows.iter().any(|(b, _)| *b == a.band) {
            rows.push((a.band, a.row));
        }
    }
    for b in blots.bands.iter().filter(|b| b.picture == picture) {
        if !rows.iter().any(|(x, _)| *x == b.band) {
            rows.push((b.band, b.peak));
        }
    }
    rows.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    let many = rows.len() > 1;
    let mut out: Vec<(u32, String)> = rows
        .iter()
        .enumerate()
        .map(|(i, (band, _))| {
            let name = if names.len() > 1 && i < names.len() {
                names[i].clone()
            } else if many {
                format!("{shown} {}", band + 1)
            } else {
                shown.clone()
            };
            (*band, name)
        })
        .collect();
    out.sort_by_key(|(band, _)| *band);
    out
}

/// A housekeeping protein by its name ("β-actin", "Hsp90", "GAPDH").
pub fn blot_housekeeping(name: &str) -> bool {
    let squeezed: String = name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_uppercase()
        .replace('Β', "B");
    ["GAPDH", "ACTIN", "TUBULIN", "HSP90", "VINCULIN", "LAMINB1"]
        .iter()
        .any(|h| squeezed.contains(h))
        || BLOT_HOUSEKEEPING.contains(&squeezed.as_str())
}

/// The housekeeping proteins named on blots, guessed from a picture's
/// name as a loading control of one protein.
pub const BLOT_HOUSEKEEPING: [&str; 12] = [
    "GAPDH",
    "ACTB",
    "ACTIN",
    "BACTIN",
    "BETAACTIN",
    "TUBULIN",
    "TUBA1A",
    "TUBB",
    "HSP90",
    "VINCULIN",
    "VCL",
    "LAMINB1",
];

/// Words in a picture's name for a total-protein stain.
pub const BLOT_TOTAL_STAINS: [&str; 7] = [
    "STAINFREE",
    "TOTALPROTEIN",
    "PONCEAU",
    "REVERT",
    "COOMASSIE",
    "TOTAL",
    "SYPRO",
];

/// Words in a picture's name for the marker's white-light picture.
pub const BLOT_MARKER_WORDS: [&str; 6] = [
    "MARKER",
    "LADDER",
    "WHITELIGHT",
    "COLORIMETRIC",
    "COLOURIMETRIC",
    "WHITE",
];

/// The common ladders' sizes in kDa, top to bottom, offered under Change
/// the Sizes….
pub const BLOT_LADDERS: [(&str, &[f64]); 3] = [
    (
        "Precision Plus Protein (Bio-Rad)",
        &[
            250.0, 150.0, 100.0, 75.0, 50.0, 37.0, 25.0, 20.0, 15.0, 10.0,
        ],
    ),
    (
        "PageRuler Plus (Thermo)",
        &[250.0, 130.0, 100.0, 70.0, 55.0, 35.0, 25.0, 15.0, 10.0],
    ),
    (
        "Chameleon Duo (LI-COR)",
        &[260.0, 125.0, 90.0, 70.0, 50.0, 38.0, 30.0, 25.0, 15.0, 8.0],
    ),
];

/// "How many lanes?": the usual well counts (section 4).
pub const BLOT_WELL_COUNTS: [u32; 6] = [10, 12, 15, 17, 20, 26];

/// The warning that stays on every number measured on a picture saved for
/// display (section 3).
pub const BLOT_DISPLAY_WARNING: &str = "Measured on a picture saved for display. Its brightness was changed, so these numbers are rough.";

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(id: &str, protein: &str) -> BlotPicture {
        BlotPicture {
            id: id.into(),
            file: id.into(),
            page: 0,
            sha256: String::new(),
            width: 10,
            height: 10,
            stored_bits: 16,
            real_bits: None,
            float: false,
            colour: "grey".into(),
            alpha: false,
            compression: String::new(),
            software: String::new(),
            brightest: 0.0,
            top: None,
            saturated: 0,
            dark_bands: false,
            display_copy: None,
            exposure: None,
            protein: Some(protein.into()),
            guessed: false,
            role: BlotRole::Interest,
            membrane: 1,
            display: None,
            display_saved: None,
            display_scale: 1.0,
        }
    }

    #[test]
    fn a_pictures_bands_take_its_names_from_the_top() {
        let ask = |band: u32, row: f64| BlotAsk {
            picture: "data/r1.tif".into(),
            band,
            lane: 2,
            row,
            whole: false,
        };
        let mut blots = GuidedBlots {
            pictures: vec![picture("data/r1.tif", "HSP90, PTEN")],
            // PTEN clicked first, lower down: names follow the rows.
            asks: vec![ask(0, 520.0), ask(1, 300.0)],
            ..GuidedBlots::default()
        };
        assert_eq!(
            blot_band_names(&blots, "data/r1.tif"),
            [(0, "PTEN".to_string()), (1, "HSP90".to_string())]
        );
        // One name and two bands: the name and each band's number.
        blots.pictures[0].protein = Some("c-Myc".into());
        assert_eq!(
            blot_band_names(&blots, "data/r1.tif"),
            [(0, "c-Myc 1".to_string()), (1, "c-Myc 2".to_string())]
        );
        assert_eq!(blot_protein_names(" HSP90 ; PTEN,, "), ["HSP90", "PTEN"]);
    }
}
