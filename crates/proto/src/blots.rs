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

/// An antibody, for the methods: "catalog, lot and RRID numbers".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlotAntibody {
    pub protein: String,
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
}

impl BlotLaneHolds {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sample => "Sample",
            Self::Marker => "Marker",
            Self::Empty => "Empty",
            Self::NotUsed => "Not used",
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
    /// The trial faint mark (Q1046): under three times the noise, or under
    /// a tenth of the same band in its strongest lane.
    pub faint: bool,
    #[serde(default)]
    pub below_noise: bool,
    #[serde(default)]
    pub below_tenth: bool,
    #[serde(default)]
    pub fixed: bool,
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
