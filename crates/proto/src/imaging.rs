//! The immunofluorescence image Guide.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{PageUrl, QuickInstalling, ReadsToolsReview};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImagingReview {
    #[serde(flatten)]
    pub tools: ReadsToolsReview,
    pub licences: BTreeMap<String, String>,
    pub measurement: Option<ImagingMeasurement>,
    pub scheduler: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImagingMeasurement {
    pub download_bytes: u64,
    pub installed_bytes: u64,
    pub seconds: f64,
    pub estimated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImagingCellToolsReview {
    #[serde(flatten)]
    pub imaging: ImagingReview,
    pub models: Vec<ImageModelReview>,
    #[serde(default)]
    pub bundle_target: Option<ImageToolsBundleTarget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImagingAddon {
    BioFormats,
    Nvidia,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImageToolsPlatform {
    #[serde(rename = "osx-arm64")]
    MacArm64,
    #[serde(rename = "linux-64")]
    Linux64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageToolsBundleTarget {
    pub platform: ImageToolsPlatform,
    pub finder: CellFinder,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageToolsDownload {
    #[serde(flatten)]
    pub installing: QuickInstalling,
    pub path: String,
    pub checksum_file: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageToolsUpload {
    pub path: String,
    pub received: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageModelReview {
    pub name: String,
    pub version: String,
    pub licence: String,
    pub url: String,
    pub bytes: u64,
    pub sha256: String,
    pub weights_sha256: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellFinder {
    #[default]
    #[serde(rename = "instanseg")]
    InstanSeg,
    Classical,
    Cellpose,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellDevice {
    #[default]
    Default,
    Cpu,
    Nvidia,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellPreparation {
    #[default]
    Tissue,
    Culture,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CellBackground {
    #[default]
    PerField,
    RollingBall {
        radius_um: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FindCellSettings {
    /// Marker, batch, eligibility rule and control examples, frozen before grading.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dab_rule: Option<[String; 4]>,
    pub finder: CellFinder,
    pub device: CellDevice,
    pub preparation: CellPreparation,
    pub background: CellBackground,
    pub nucleus_diameter_um: Option<f64>,
    pub min_nucleus_um2: f64,
    pub growth_um: f64,
}

impl Default for FindCellSettings {
    fn default() -> Self {
        Self {
            dab_rule: None,
            finder: CellFinder::InstanSeg,
            device: CellDevice::Default,
            preparation: CellPreparation::Tissue,
            background: CellBackground::PerField,
            nucleus_diameter_um: None,
            min_nucleus_um2: 10.0,
            growth_um: 5.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellCompartment {
    Nucleus,
    #[default]
    WholeCell,
}

impl CellCompartment {
    /// The compartment a marker's name suggests (Juanjose, 2026-12-01,
    /// question 502): the nucleus for a short list of markers that sit
    /// there, else the whole cell. Names are compared by their ASCII
    /// letters and digits, lower case, so "Ki-67" reads "ki67" and γH2AX
    /// reads "h2ax". The daemon's suggestions and the Channels screen's
    /// Guess both come from here.
    pub fn guess(marker: &str) -> CellCompartment {
        let name: String = without_dye(marker)
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect();
        if NUCLEAR.contains(&name.as_str()) || name.starts_with("phosphohistoneh3") {
            CellCompartment::Nucleus
        } else {
            CellCompartment::WholeCell
        }
    }
}

/// Markers that sit in the nucleus: Ki67, PCNA, phospho-histone H3, EdU,
/// BrdU, p53, γH2AX, 53BP1 and common transcription factors.
const NUCLEAR: &[&str] = &[
    "ki67",
    "mki67",
    "pcna",
    "phh3",
    "ph3",
    "histoneh3",
    "phosphohistoneh3",
    "h3s10p",
    "edu",
    "brdu",
    "p53",
    "tp53",
    "p21",
    "h2ax",
    "gh2ax",
    "gammah2ax",
    "53bp1",
    "laminb1",
    "foxp3",
    "foxa1",
    "foxa2",
    "gata3",
    "gata4",
    "gata6",
    "sox2",
    "sox9",
    "sox10",
    "sox17",
    "olig2",
    "pax6",
    "pax7",
    "pax8",
    "myod",
    "myod1",
    "myog",
    "oct4",
    "pou5f1",
    "nanog",
    "tcf1",
    "tcf7",
    "runx2",
    "erg",
    "fli1",
    "nkx21",
    "ttf1",
    "cdx2",
    "hnf4a",
    "er",
    "eralpha",
    "esr1",
    "pr",
    "pgr",
    "ar",
    "wt1",
    "neun",
    "tbr1",
    "tbr2",
    "eomes",
    "tbet",
    "tbx21",
    "prox1",
    "stat3",
];

/// What a marker's name says it is for in areas and vessels (Juanjose,
/// 2026-12-02, question 533). The daemon's suggestions and the Channels
/// screen's Guess both come from here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaRole {
    /// CD31, CD34, vWF, podocalyxin, lectin.
    Vessels,
    /// αSMA, desmin, NG2, PDGFRβ.
    Coverage,
    Other,
}

impl AreaRole {
    /// Names are compared without a dye after them ("CD31 AF532"), lower
    /// case, Greek letters spelled as Latin ones, only letters and digits:
    /// "αSMA", "aSMA" and "a-SMA" all read "asma".
    pub fn guess(marker: &str) -> AreaRole {
        let name: String = without_dye(marker)
            .chars()
            .flat_map(char::to_lowercase)
            .map(|c| match c {
                'α' => 'a',
                'β' => 'b',
                c => c,
            })
            .filter(char::is_ascii_alphanumeric)
            .collect();
        if VESSEL_MARKERS.contains(&name.as_str()) {
            AreaRole::Vessels
        } else if COVERAGE_MARKERS.contains(&name.as_str()) {
            AreaRole::Coverage
        } else {
            AreaRole::Other
        }
    }
}

const VESSEL_MARKERS: &[&str] = &[
    "cd31",
    "pecam1",
    "pecam",
    "cd34",
    "endomucin",
    "emcn",
    "vecadherin",
    "cdh5",
    "cd144",
    "vwf",
    "vonwillebrandfactor",
    "podocalyxin",
    "podxl",
    "lectin",
    "uea1",
    "ulexlectin",
    "tomatolectin",
    "isolectinb4",
    "ib4",
];

const COVERAGE_MARKERS: &[&str] = &[
    "asma", "sma", "alphasma", "acta2", "desmin", "des", "ng2", "cspg4", "pdgfrb",
];

/// A channel's name with the dye written after its marker taken off, for
/// guessing and for the marker name Channels starts from: "CD31 AF532"
/// reads "CD31", "Keratin 5 Alexa Fluor 488" reads "Keratin 5" and
/// "FOXP3_eF570" reads "FOXP3". The thymus file's channels are named this
/// way (question 533's drawing). A name that is only a dye stays whole.
pub fn without_dye(name: &str) -> &str {
    let name = name.trim();
    let separator = |c: char| c.is_whitespace() || matches!(c, '_' | '-');
    let mut rest = name;
    while let Some((cut, sep)) = rest.char_indices().rev().find(|(_, c)| separator(*c)) {
        let head = rest[..cut].trim_end_matches(separator);
        if head.is_empty() || !is_dye(&rest[cut + sep.len_utf8()..]) {
            break;
        }
        rest = head;
    }
    if is_dye(rest) { name } else { rest }
}

/// A word naming a dye: AF532, Alexa (Fluor) 488, eF570, Cy3, FITC, or a
/// bare emission wavelength such as 488.
fn is_dye(word: &str) -> bool {
    let word: String = word
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let digits = word.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    let letters = &word[..word.len() - digits.len()];
    if !digits.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    match (letters, digits.len()) {
        ("", 3) => digits
            .parse::<u32>()
            .is_ok_and(|nm| (350..=850).contains(&nm)),
        (
            "a" | "af" | "alexa" | "alexafluor" | "ef" | "efluor" | "atto" | "dylight" | "dy"
            | "opal" | "cf" | "bv" | "jf" | "irdye",
            3..,
        ) => true,
        ("cy", 1..=2) => true,
        ("alexa" | "fluor" | "alexafluor" | "efluor" | "fitc" | "tritc" | "apc", 0) => true,
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellMarkerUse {
    /// Zero-based row in the confirmed Channels table.
    pub channel: u32,
    pub compartment: CellCompartment,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CellPatch {
    pub field: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CellCorrection {
    /// Explicit human grade. An empty target adds a point at full resolution.
    Grade {
        point: [f64; 2],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cell: Option<u32>,
        grade: u8,
    },
    Remove {
        cell: u32,
    },
    Merge {
        cells: [u32; 2],
    },
    Split {
        cell: u32,
        line: [[f64; 2]; 2],
    },
    Draw {
        outline: Vec<[f64; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nucleus: Option<Vec<[f64; 2]>>,
    },
    ExcludeRegion {
        outline: Vec<[f64; 2]>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HandCount {
    pub patch: CellPatch,
    pub marks: Vec<[f64; 2]>,
}

/// A 500 µm square placed at a source-image pixel coordinate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageVesselSquare {
    pub id: String,
    pub field: String,
    #[serde(default)]
    pub region: Option<String>,
    pub centre: [f64; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageVesselHandCount {
    pub square: String,
    pub marks: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellThresholdMethod {
    Control,
    Otsu,
    #[default]
    Manual,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CellThreshold {
    pub channel: u32,
    pub value: f64,
    pub method: CellThresholdMethod,
}

/// Measurements selected on a confirmed Channels row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageAreaMarker {
    pub channel: u32,
    #[serde(default)]
    pub vessels: bool,
    #[serde(default = "area_selected")]
    pub positive_area: bool,
    /// A separate marker's Channels row. Its threshold also measures positive area.
    pub coverage: Option<u32>,
}

fn area_selected() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageAreaSettings {
    pub whole_field: bool,
    pub smoothing_um: f64,
    /// The large smoothing that says where there is tissue, so that the dim
    /// tissue between nuclei counts, and how wide a dark gap in it may be.
    /// A record without them was measured by the rule before
    /// 2026-12-27 (`tissue_before` in the daemon; Juanjose, Q1853).
    pub tissue_smoothing_um: f64,
    pub tissue_gap_um: f64,
    pub min_positive_um2: f64,
    pub close_gap_um: f64,
    pub fill_hole_um2: f64,
    pub min_vessel_um2: f64,
    pub ring_um: f64,
    pub covered_fraction: f64,
}

impl Default for ImageAreaSettings {
    fn default() -> Self {
        Self {
            whole_field: false,
            smoothing_um: 1.0,
            tissue_smoothing_um: 10.0,
            tissue_gap_um: 50.0,
            min_positive_um2: 5.0,
            close_gap_um: 1.0,
            fill_hole_um2: 5.0,
            min_vessel_um2: 20.0,
            ring_um: 3.0,
            covered_fraction: 0.2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImagePolygon {
    /// Exterior first, then holes. Pairs are full-resolution [x, y] image coordinates.
    pub rings: Vec<Vec<[f64; 2]>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageRegion {
    pub id: String,
    pub field: String,
    pub name: String,
    #[serde(default)]
    pub exclude: bool,
    pub polygons: Vec<ImagePolygon>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageQuPathExport {
    pub cells: bool,
    pub regions: bool,
    pub exclusions: bool,
    pub vessels: bool,
    pub cells_as_annotations: bool,
}

impl Default for ImageQuPathExport {
    fn default() -> Self {
        Self {
            cells: true,
            regions: true,
            exclusions: true,
            vessels: false,
            cells_as_annotations: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageCalibration {
    pub flat_field: bool,
    pub unmix: bool,
    /// Field ID to the one stained marker's confirmed Channels row.
    pub single_stains: BTreeMap<String, u32>,
    /// Optional single-channel bright slide and dark reference by Channels row.
    pub flat_references: BTreeMap<String, ImageFlatReference>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageFlatReference {
    pub bright: String,
    pub dark: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageAreaLayer {
    Tissue,
    Positive,
    Vessels,
    Rings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoublePositive {
    pub channels: [u32; 2],
    #[serde(default)]
    pub denominator: DoublePositiveDenominator,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoublePositiveDenominator {
    #[default]
    First,
    Second,
    All,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageGroupTest {
    #[default]
    Automatic,
    Paired,
    Blocked,
    TwoWay,
    RankSum,
    MixedModel,
    /// A Western blot's fixed point (section 7 of the western-qpcr plan):
    /// each blot divided by its reference lanes, each group's log ratios
    /// tested against 0.
    Fixed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageMeasureAdjustment {
    #[default]
    Holm,
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageComparison {
    pub test: ImageGroupTest,
    pub reference: Option<String>,
    pub pairs: Vec<[String; 2]>,
    pub second_factor: Option<String>,
    pub pair_factor: Option<String>,
    /// Stable measure IDs returned by plan_image_comparison. Omission uses the defaults.
    pub measures: Option<Vec<String>>,
    pub test_anyway: Vec<String>,
    pub adjustment: ImageMeasureAdjustment,
    pub min_fields: u32,
    pub min_cells: u32,
    /// Named region pairs compared within the same biological sample.
    pub region_pairs: Vec<[String; 2]>,
    /// Regions present in every group, for optional between-group comparisons.
    pub within_regions: Vec<String>,
    /// Change…'s choices on the engine (phase 2, `p2-image-choose`): which
    /// comparisons (with `pairs` for chosen ones), the test picked from
    /// Explore's list (none: the design's own), the chosen pairs'
    /// adjustment, and differences or ratios.
    pub compare: crate::CompareWith,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine_test: Option<crate::GroupTest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub correction: Option<String>,
    pub compare_as: crate::CompareAs,
    /// Options… for every SuperPlot (phase 2): the engine's figure
    /// options; none: as drawn by default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub figure: Option<crate::GroupFigureOptions>,
}

impl ImageComparison {
    /// What this run compares otherwise than the run before it, for its
    /// line in the step's History. The figure's options aren't a choice of
    /// the comparison.
    pub fn rows_since(&self, before: &Self) -> Vec<crate::GuideChangeRow> {
        use crate::{CompareWith, GroupTest};
        let against = |c: &Self| {
            c.reference
                .clone()
                .unwrap_or_else(|| "The first group".into())
        };
        let test = |c: &Self| match (c.engine_test, c.test) {
            (Some(GroupTest::Anova), _) => "One-way ANOVA",
            (Some(GroupTest::WelchAnova), _) => "Welch’s ANOVA",
            (Some(GroupTest::Kruskal), _) => "Kruskal–Wallis",
            (Some(GroupTest::Friedman), _) => "Friedman’s test",
            (Some(GroupTest::Student), _) => "Student’s t-test",
            (Some(GroupTest::MannWhitney), _) => "Mann–Whitney",
            (Some(GroupTest::Wilcoxon), _) => "Wilcoxon’s signed-rank test",
            (Some(GroupTest::Mixed), _) | (None, ImageGroupTest::MixedModel) => "Mixed model",
            (None, ImageGroupTest::Automatic) => "Independent samples",
            (None, ImageGroupTest::Paired) => "Matched pairs",
            (None, ImageGroupTest::Blocked) => "Matched by experiment (blocks)",
            (None, ImageGroupTest::TwoWay) => "Two-way ANOVA",
            (None, ImageGroupTest::RankSum) => "Ranks",
            (None, ImageGroupTest::Fixed) => "Fixed point",
        };
        let which = |c: &Self| match c.compare {
            CompareWith::EveryPair => "Every pair of groups".to_string(),
            CompareWith::Control if c.pairs.is_empty() => "Each group against one".into(),
            CompareWith::Control | CompareWith::Pairs => c
                .pairs
                .iter()
                .map(|[a, b]| format!("{a} and {b}"))
                .collect::<Vec<_>>()
                .join(", "),
        };
        let across = |c: &Self| match c.adjustment {
            ImageMeasureAdjustment::Holm => "Holm’s adjustment",
            ImageMeasureAdjustment::None => "No adjustment",
        };
        [
            ("Against", against(before), against(self)),
            ("Test", test(before).into(), test(self).into()),
            ("Compare", which(before), which(self)),
            (
                "Across measures",
                across(before).into(),
                across(self).into(),
            ),
        ]
        .into_iter()
        .filter(|(_, from, to)| from != to)
        .map(|(label, from, to)| crate::GuideChangeRow {
            label: label.into(),
            from: Some(from),
            to,
        })
        .collect()
    }
}

impl Default for ImageComparison {
    fn default() -> Self {
        Self {
            test: ImageGroupTest::Automatic,
            reference: None,
            pairs: Vec::new(),
            second_factor: None,
            pair_factor: None,
            measures: None,
            test_anyway: Vec::new(),
            adjustment: ImageMeasureAdjustment::Holm,
            min_fields: 2,
            min_cells: 100,
            region_pairs: Vec::new(),
            within_regions: Vec::new(),
            compare: crate::CompareWith::Control,
            engine_test: None,
            correction: None,
            compare_as: crate::CompareAs::Differences,
            figure: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageFoundCells {
    pub cells_table: String,
    pub min_nucleus_um2: f64,
    pub nucleus_sizes: Vec<ImageNucleusSizes>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageNucleusSizes {
    pub field: String,
    pub edges_um2: Vec<f64>,
    pub counts: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageCellDetails {
    pub cell: u32,
    pub area_um2: f64,
    pub nucleus_area_um2: Option<f64>,
    pub mean: BTreeMap<u32, f64>,
    pub excluded: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageSampleShare {
    pub sample: String,
    pub measure: String,
    pub numerator: u64,
    pub denominator: u64,
    pub share: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageCandidate {
    /// Absolute source path on this daemon's device.
    pub source: String,
    pub relative: String,
    pub format: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GuidedImaging {
    pub revision: u64,
    pub sources: Vec<ImageCandidate>,
    pub fields: Vec<ImageField>,
    pub aside: Vec<ImageAside>,
    pub channel_map: Vec<ImageMarker>,
    pub samples: ImageSamples,
    pub settings: ImageSettings,
    pub ranges: Vec<ImageRange>,
    pub table: Option<ImageTable>,
    pub quality: Option<ImageQuality>,
    /// Your samples as last saved, with the images that held each: what
    /// was said of a sample is read back by these, whatever it is called.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub saved_samples: Vec<crate::bench_samples::BenchSample>,
    /// The samples Compare groups last compared: what its chosen pairs and
    /// its figures' names and colours are of.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compared: Vec<crate::bench_samples::BenchSample>,
    /// What was said of images that couldn't be read the last time, for
    /// when they are there again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub away: Vec<ImageSaid>,
}

/// What a person said of a field in Your images and Image quality, by
/// where it is ([`crate::bench_samples::image_places`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ImageSaid {
    pub images: std::collections::BTreeSet<String>,
    pub sample: String,
    pub role: ImageRole,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclusion: Option<String>,
}

pub const IMAGE_FIELDS: &str = "results/images/fields.tsv";
pub const IMAGE_SAMPLES: &str = "results/images/samples.tsv";
pub const IMAGE_TILE_SIZE: u32 = 256;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageTable {
    pub file: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageAside {
    pub file: String,
    pub field: Option<String>,
    pub reason: String,
    pub export: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageRole {
    #[default]
    Sample,
    NoPrimary,
    Isotype,
    SingleStained,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageField {
    pub id: String,
    pub name: String,
    pub sample: String,
    pub role: ImageRole,
    pub format: String,
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
    pub slices: u32,
    pub time_points: u32,
    pub pixel_x_um: Option<f64>,
    pub pixel_y_um: Option<f64>,
    /// Where those two were read; none in a record from before 2026-12-26.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_from: Option<PixelFrom>,
    pub z_step_um: Option<f64>,
    pub stage_x_um: Option<f64>,
    pub stage_y_um: Option<f64>,
    pub channels: Vec<ImageChannel>,
    /// One source per channel, in file order, even when files are joined.
    pub planes: Vec<ImagePlane>,
    pub serial_settings: BTreeMap<String, String>,
    pub display_only: bool,
    pub thumbnail: bool,
    pub warnings: Vec<String>,
    pub exclusion: Option<String>,
    pub sharpest: u32,
    /// Zero-based first slice; the count includes the first slice.
    pub sum_first: u32,
    pub sum_count: u32,
    pub ranges: Vec<ImageRange>,
}

/// Whose word a file's pixel size is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PixelFrom {
    /// The microscope's own file.
    Microscope,
    Ome,
    #[serde(rename = "imagej")]
    ImageJ,
    /// A plain TIFF's resolution, fine enough to be a microscope's.
    Resolution,
}

/// A microscope's pixel covers no more: above it, a plain TIFF's resolution
/// is a printer's or a screen's (dots per inch). `readers.py` has the same.
const PRINT_UM: f64 = 10.0;

impl ImageField {
    pub fn dab(&self) -> bool {
        self.planes
            .first()
            .is_some_and(|p| p.reader_version == "DAB-1")
    }
    /// Before 2026-12-26 Sandhill took a TIFF's print resolution for its
    /// pixel size. Only reading the file again can tell it from ImageJ's.
    pub fn pixel_doubtful(&self) -> bool {
        let sizes = [self.pixel_x_um, self.pixel_y_um];
        self.pixel_from.is_none()
            && matches!(self.format.as_str(), "tiff" | "ome-tiff")
            && sizes.into_iter().flatten().any(|um| um > PRINT_UM)
    }

    pub fn thickness_um(&self) -> Option<f64> {
        self.z_step_um
            .map(|z| z * f64::from(self.slices.saturating_sub(1)))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ImageChannel {
    pub name: Option<String>,
    pub dye: Option<String>,
    pub excitation_nm: Option<f64>,
    pub emission_nm: Option<f64>,
    pub colour: Option<String>,
    pub bit_depth: Option<u8>,
    pub stored_bits: u8,
    /// Values with original units when available. Missing values are absent.
    pub settings: BTreeMap<String, String>,
}

/// "#rrggbb" (or "#rgb", "#rrggbbaa") as red, green and blue.
pub fn hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let digits = hex.trim().strip_prefix('#')?;
    let value = |at: usize, long: usize| u8::from_str_radix(digits.get(at..at + long)?, 16).ok();
    match digits.len() {
        3 => Some([value(0, 1)? * 17, value(1, 1)? * 17, value(2, 1)? * 17]),
        6 | 8 => Some([value(0, 2)?, value(2, 2)?, value(4, 2)?]),
        _ => None,
    }
}

impl ImageChannel {
    /// The colour a channel is drawn in, on screen and in the saved
    /// pictures alike (Juanjose, 2026-12-26, Q1848): the one chosen in
    /// Channels, else its file's, else its light's, else one by its place
    /// among the picture's channels. Two are green and magenta, which
    /// colour-blind readers can tell apart, and one alone is white
    /// (`docs/design/immunostaining-plan.md`, section 8).
    pub fn drawn_colour(&self, chosen: Option<&str>, place: usize, count: usize) -> String {
        let given = [chosen, self.colour.as_deref()];
        let mut given = given.into_iter().flatten();
        if let Some(hex) = given.find(|hex| hex_rgb(hex).is_some()) {
            return hex.into();
        }
        // The same steps as `channel` in readers.py.
        let light = match self.emission_nm.or(self.excitation_nm) {
            Some(nm) if nm < 490.0 => Some("#596bff"),
            Some(nm) if nm < 565.0 => Some("#39df69"),
            Some(nm) if nm < 590.0 => Some("#ffd459"),
            Some(nm) if nm < 640.0 => Some("#ff5273"),
            Some(_) => Some("#db67f5"),
            None => None,
        };
        let by_place = || match count {
            1 => "#ffffff",
            2 => ["#39df69", "#db67f5"][place % 2],
            _ => ["#596bff", "#39df69", "#ff5273", "#ffd459", "#db67f5"][place % 5],
        };
        light.unwrap_or_else(by_place).into()
    }
}

/// The field whose channels name the others': the first sample field in
/// use that isn't a picture for display.
pub fn channel_template(fields: &[ImageField]) -> Option<&ImageField> {
    fields
        .iter()
        .find(|f| !f.display_only && f.role == ImageRole::Sample && f.exclusion.is_none())
        .or_else(|| fields.iter().find(|f| f.exclusion.is_none()))
}

impl GuidedImaging {
    /// The colour of a channel of the analysis, by its place in Channels.
    pub fn channel_colour(&self, place: usize) -> String {
        let marker = self.channel_map.get(place);
        self.colour_with(marker.and_then(|m| m.colour.as_deref()), place)
    }

    /// The same with the colour picked on the page, before it is saved.
    pub fn colour_with(&self, chosen: Option<&str>, place: usize) -> String {
        let channels = channel_template(&self.fields).map_or(&[][..], |f| &f.channels);
        let none = ImageChannel::default();
        let channel = channels.get(place).unwrap_or(&none);
        channel.drawn_colour(chosen, place, channels.len())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImagePlane {
    pub file: String,
    pub series: u32,
    pub channel: u32,
    pub reader_version: String,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<[i64; 2]>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ImageRange {
    pub low: f64,
    pub high: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageProjection {
    #[default]
    Projection,
    Sharpest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldChoice {
    #[default]
    NotRecorded,
    RandomOrFixed,
    ByNuclei,
    ByStaining,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ImageSettings {
    pub projection: ImageProjection,
    pub field_choice: FieldChoice,
    /// Typed in Your images, for the images whose files have none.
    pub manual_pixel_um: Option<[f64; 2]>,
    /// The typed one is used for every image, also in place of a file's.
    #[serde(default)]
    pub pixel_for_all: bool,
    pub settings_confirmed: bool,
    pub exclude_autofluorescence: bool,
    /// The person's own endings for channels kept in separate files
    /// (Change the Endings…), in channel order; empty for the usual ones.
    #[serde(default)]
    pub channel_endings: Vec<String>,
    /// Only pictures saved for display were available, and the person
    /// chose to go on with counts and areas, without brightness.
    #[serde(default)]
    pub without_brightness: bool,
}

impl ImageSettings {
    /// A field's pixel, x and y in µm: its file's, or the one typed for the
    /// images without one; the typed one alone when it is for every image.
    pub fn pixel_um(&self, field: &ImageField) -> [Option<f64>; 2] {
        let size = |um: &f64| um.is_finite() && *um > 0.0;
        let typed = [0, 1].map(|axis| self.manual_pixel_um.map(|um| um[axis]).filter(size));
        if self.pixel_for_all && typed.iter().all(Option::is_some) {
            return typed;
        }
        let file = [field.pixel_x_um, field.pixel_y_um]
            .map(|um| um.filter(size).filter(|_| !field.pixel_doubtful()));
        [file[0].or(typed[0]), file[1].or(typed[1])]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageAssignment {
    pub field: String,
    pub sample: String,
    pub role: ImageRole,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageMarker {
    pub marker: String,
    pub use_as: ImageChannelUse,
    pub colour: Option<String>,
    /// Each field's zero-based source channel index. Omit a field to match
    /// by the first compatible field's channel name or wavelength.
    #[serde(default)]
    pub source_channels: BTreeMap<String, u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageChannelUse {
    Nuclei,
    CellEdge,
    Marker,
    NotUsed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageSampleUnit {
    Animal,
    Person,
    IndependentExperiment,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ImageSamples {
    pub unit: Option<ImageSampleUnit>,
    pub group_factor: Option<String>,
    pub batch_factor: Option<String>,
    pub rows: Vec<ImageSample>,
    pub checks: Vec<String>,
    pub table: Option<ImageTable>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageSample {
    pub sample: String,
    pub fields: u32,
    pub usable_fields: u32,
    pub keep: bool,
    pub factors: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageQuality {
    pub fields_checked: u32,
    pub checks: Vec<ImageCheck>,
    pub settings_by_group: Vec<ImageSettingComparison>,
    pub needs_settings_confirmation: bool,
    pub suggest_exclude_autofluorescence: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageCheck {
    pub id: String,
    pub status: ImageCheckStatus,
    pub text: String,
    pub fields: Vec<String>,
    pub findings: Vec<ImageFinding>,
}

impl ImageCheck {
    /// The check's text for what Channels measures now: Image quality is
    /// saved before that may change, so what is about cells is added here,
    /// and taken off a record that still carries it (Juanjose, 2026-12-27).
    pub fn said(&self, cells: bool) -> String {
        let about_cells = match (self.id.as_str(), self.status) {
            ("autofluorescence", ImageCheckStatus::Note) => {
                " Leaving them out takes effect once cells are found."
            }
            ("bleed_through", ImageCheckStatus::Later) => {
                " Check the cells can flag correlated brightness without them."
            }
            _ => return self.text.clone(),
        };
        let text = self.text.strip_suffix(about_cells).unwrap_or(&self.text);
        format!("{text}{}", if cells { about_cells } else { "" })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageCheckStatus {
    Passed,
    Warning,
    Note,
    Later,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageFinding {
    pub field: String,
    pub channel: Option<u32>,
    pub value: Option<f64>,
    pub limit: Option<f64>,
    pub example_field: Option<String>,
    pub points: Vec<[u32; 2]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageSettingComparison {
    pub setting: String,
    pub channel: Option<u32>,
    pub values: BTreeMap<String, BTreeMap<String, u32>>,
    pub differs_by_group: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ImageSource {
    Analysis { project: String, field: String },
    File { path: String, series: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ImageLayer {
    Finding,
    Brightness,
    Slice { z: u32 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ImageOpen {
    PlainPicture,
    NeedsImaging,
    Unsupported {
        reason: String,
        export: String,
    },
    Ready {
        fields: Vec<ImageField>,
        ranges: Vec<ImageRange>,
        projection: ImageProjection,
        group: Option<String>,
        tile_size: u32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageTile {
    pub url: PageUrl,
    pub width: u32,
    pub height: u32,
    /// "u32le" or "f64le", row-major. No display stretch is applied.
    pub encoding: String,
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// APC (allophycocyanin) is a dye written after a marker too
    /// (f653e753); alone it stays whole, as the gene APC would.
    #[test]
    fn apc_after_a_marker_is_a_dye() {
        assert_eq!(without_dye("CD45 APC"), "CD45");
        assert_eq!(without_dye("CD3_APC"), "CD3");
        assert_eq!(without_dye("CD31-apc"), "CD31");
        assert_eq!(without_dye("APC"), "APC");
    }

    #[test]
    fn a_dye_after_the_marker_is_left_out() {
        for (name, marker) in [
            ("CD31 AF532", "CD31"),
            ("aSMA AF555", "aSMA"),
            ("FOXP3 eF570", "FOXP3"),
            ("CD8a_AF700", "CD8a"),
            ("Keratin 5 AF488", "Keratin 5"),
            ("Keratin 5 Alexa Fluor 488", "Keratin 5"),
            ("CD31 (Alexa 647)", "CD31"),
            ("Collagen IV-Cy3", "Collagen IV"),
            ("Vimentin 488", "Vimentin"),
            ("  CD31  ", "CD31"),
            ("Ki-67", "Ki-67"),
            ("PECAM-1", "PECAM-1"),
            ("PD-L1", "PD-L1"),
            ("Phospho-Histone H3 (Ser10)", "Phospho-Histone H3 (Ser10)"),
            ("AF488", "AF488"),
            ("Alexa Fluor 488", "Alexa Fluor 488"),
            ("Hoechst", "Hoechst"),
            ("", ""),
        ] {
            assert_eq!(without_dye(name), marker, "{name}");
        }
    }

    #[test]
    fn vessel_and_coverage_markers_are_guessed_from_their_names() {
        for name in [
            "CD31",
            "cd-31",
            "PECAM-1",
            "vWF",
            "Podocalyxin",
            "Lectin",
            "CD34",
            "CD31 AF532",
            "Endomucin AF488",
            "EMCN APC",
            "VE-cadherin eF570",
            "VEcadherin",
            "VE cadherin Alexa Fluor 647",
            "CDH5 AF555",
            "CD144 Cy3",
        ] {
            assert_eq!(AreaRole::guess(name), AreaRole::Vessels, "{name}");
        }
        for name in [
            "αSMA",
            "aSMA",
            "SMA",
            "Desmin",
            "NG2",
            "PDGFRβ",
            "PDGFRb",
            "aSMA AF555",
        ] {
            assert_eq!(AreaRole::guess(name), AreaRole::Coverage, "{name}");
        }
        for name in ["Ki67", "CD8", "DAPI", "CD3 AF594", ""] {
            assert_eq!(AreaRole::guess(name), AreaRole::Other, "{name}");
        }
    }

    #[test]
    fn marker_names_guess_their_compartment() {
        for nuclear in [
            "Ki67",
            "Ki-67",
            "PCNA",
            "γH2AX",
            "FOXP3",
            "ER",
            "NeuN",
            "Phospho-Histone H3 (Ser10)",
            "FOXP3 eF570",
        ] {
            assert_eq!(
                CellCompartment::guess(nuclear),
                CellCompartment::Nucleus,
                "{nuclear}"
            );
        }
        for whole in ["CD31", "Vimentin", "GFAP", "Erk", "Green", ""] {
            assert_eq!(
                CellCompartment::guess(whole),
                CellCompartment::WholeCell,
                "{whole}"
            );
        }
    }

    fn sized(format: &str, from: Option<PixelFrom>, um: Option<f64>) -> ImageField {
        serde_json::from_value(serde_json::json!({
            "id": "f1", "name": "P01", "sample": "P01", "role": "sample", "format": format,
            "bytes": 1, "width": 100, "height": 100, "slices": 1, "time_points": 1,
            "pixel_x_um": um, "pixel_y_um": um, "pixel_from": from, "z_step_um": null,
            "stage_x_um": null, "stage_y_um": null, "channels": [], "planes": [],
            "serial_settings": {}, "display_only": false, "thumbnail": false, "warnings": [],
            "exclusion": null, "sharpest": 0, "sum_first": 0, "sum_count": 1, "ranges": []
        }))
        .unwrap()
    }

    proptest! {
        /// The pixel size that counts: the typed one when it is for every
        /// image; else the file's, whatever it is when its source is known;
        /// never what an older Sandhill took from a print resolution.
        #[test]
        fn a_print_resolution_never_counts_and_a_microscopes_size_always_does(
            um in prop_oneof![0.01..10.0, 10.01..1000.0],
            from in prop::sample::select(vec![
                None, Some(PixelFrom::Microscope), Some(PixelFrom::Ome),
                Some(PixelFrom::ImageJ), Some(PixelFrom::Resolution),
            ]),
            format in prop::sample::select(vec!["tiff", "ome-tiff", "czi", "lif", "nd2"]),
            typed in prop::option::of(0.01..1000.0),
            pixel_for_all in any::<bool>(),
        ) {
            let field = sized(format, from, Some(um));
            let settings = ImageSettings {
                manual_pixel_um: typed.map(|um| [um, um]),
                pixel_for_all,
                ..Default::default()
            };
            let printed = from.is_none() && format.ends_with("tiff") && um > 10.0;
            prop_assert_eq!(field.pixel_doubtful(), printed);
            let counts = match typed {
                Some(typed) if pixel_for_all || printed => Some(typed),
                _ if printed => None,
                _ => Some(um),
            };
            prop_assert_eq!(settings.pixel_um(&field), [counts, counts]);
            let none = sized(format, None, None);
            prop_assert_eq!(settings.pixel_um(&none), [typed, typed]);
        }
    }

    /// One rule for the screen and the saved pictures (Q1848).
    #[test]
    fn a_channel_is_drawn_in_its_own_colour_then_its_lights_then_its_places() {
        let channel = |colour: Option<&str>, emission_nm| ImageChannel {
            colour: colour.map(str::to_owned),
            emission_nm,
            ..Default::default()
        };
        for (chosen, own, nm, place, count, drawn) in [
            (
                Some("#ff2bd6"),
                Some("#ff0000"),
                Some(461.0),
                0,
                3,
                "#ff2bd6",
            ),
            (None, Some("#ff0000"), Some(461.0), 0, 3, "#ff0000"),
            (Some("blue"), None, Some(461.0), 1, 3, "#596bff"),
            (None, None, Some(520.0), 0, 3, "#39df69"),
            (None, None, Some(668.0), 0, 3, "#db67f5"),
            (None, None, None, 0, 1, "#ffffff"),
            (None, None, None, 0, 2, "#39df69"),
            (None, None, None, 1, 2, "#db67f5"),
            (None, None, None, 0, 3, "#596bff"),
        ] {
            let is = channel(own, nm).drawn_colour(chosen, place, count);
            assert_eq!(is, drawn, "{chosen:?} {own:?} {nm:?} {place} of {count}");
        }
        assert_eq!(hex_rgb("#abc"), Some([0xaa, 0xbb, 0xcc]));
        assert_eq!(hex_rgb("#aabbccdd"), Some([0xaa, 0xbb, 0xcc]));
        assert_eq!(hex_rgb("red"), None);
        assert_eq!(hex_rgb("#µµµ"), None);
    }
}
