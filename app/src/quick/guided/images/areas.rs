//! Phase 3's state in a window's Guide, "Areas and vessels" (Juanjose,
//! 2026-12-02, questions 532 to 548; drawn in
//! `docs/design/ui/immunofluorescence/phase3-screens-page.html`): what
//! Channels' Measure ticks for areas and vessels, Image quality's two
//! corrections and its regions, Positive areas' lines, QuPath's files and
//! the large-image asks hold between the record's reads.

use std::collections::BTreeMap;

use sandhill_proto::{CellThresholdMethod, ImageAreaSettings};

use super::area_facts::{AreaLine, AreaTables};
use super::cells::LineDraft;

/// What a marker is measured as in areas and vessels (question 532): the
/// share of tissue above its line, each positive piece a vessel, and the
/// marker whose ring covers the vessels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AreaChoice {
    pub area: bool,
    pub vessels: bool,
    /// The coverage marker's Channels row (only with `vessels`).
    pub coverage: Option<u32>,
}

impl AreaChoice {
    pub fn any(self) -> bool {
        self.area || self.vessels
    }
}

/// One Channels row's areas and vessels: guessed from the marker's name
/// (question 533) until changed or continued, or chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaPick {
    Guess,
    Chosen(AreaChoice),
}

/// What the name says a marker is for (question 533). A local list until
/// the shared guess lands beside `CellCompartment::guess` (the Codex
/// thread's work).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaRole {
    /// CD31, CD34, vWF, podocalyxin, lectin.
    Vessels,
    /// αSMA, desmin, NG2, PDGFRβ.
    Coverage,
    Other,
}

/// A marker's name as compared: lower case, Greek letters spelled as
/// Latin ones, only letters and digits.
fn key(name: &str) -> String {
    name.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'α' => 'a',
            'β' => 'b',
            c => c,
        })
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

pub fn role_of(name: &str) -> AreaRole {
    const VESSELS: &[&str] = &[
        "cd31",
        "pecam1",
        "pecam",
        "cd34",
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
    const COVERAGE: &[&str] = &[
        "asma", "sma", "acta2", "desmin", "des", "ng2", "cspg4", "pdgfrb",
    ];
    let k = key(name);
    if k.is_empty() {
        return AreaRole::Other;
    }
    if VESSELS.contains(&k.as_str()) {
        AreaRole::Vessels
    } else if COVERAGE.contains(&k.as_str()) {
        AreaRole::Coverage
    } else {
        AreaRole::Other
    }
}

/// Each marker row's guess: a vessel marker is measured as area and
/// vessels, covered by the first coverage marker; a coverage marker as
/// area. `markers` are (Channels row, name) for the rows used as markers.
pub fn guesses(markers: &[(usize, String)]) -> BTreeMap<usize, AreaChoice> {
    let cover = markers
        .iter()
        .find(|(_, n)| role_of(n) == AreaRole::Coverage)
        .map(|(i, _)| *i as u32);
    markers
        .iter()
        .map(|(i, n)| {
            let choice = match role_of(n) {
                AreaRole::Vessels => AreaChoice {
                    area: true,
                    vessels: true,
                    coverage: cover.filter(|c| *c as usize != *i),
                },
                AreaRole::Coverage => AreaChoice {
                    area: true,
                    vessels: false,
                    coverage: None,
                },
                AreaRole::Other => AreaChoice::default(),
            };
            (*i, choice)
        })
        .collect()
}

/// The daemon's guesses (`channels.facts.suggested_area_markers`) and the
/// Channels names they were made for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Suggested {
    pub names: Vec<String>,
    pub choices: BTreeMap<usize, AreaChoice>,
}

/// Correct All Fields the Same Way and Correct Bleed-Through, asked in
/// their cards (questions 534 to 536).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Correction {
    FlatField,
    Bleed,
}

/// A channel's own flat-field pictures (question 535): an evenly
/// fluorescent slide, and a dark picture taken with the light off.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlatPictures {
    pub bright: Option<String>,
    pub dark: Option<String>,
}

/// The large file's pyramid, asked first (question 545).
#[derive(Clone, Debug, PartialEq)]
pub enum Pyramid {
    Asked,
    NotNow,
}

/// Bring from QuPath…: the files picked, what `plan_image_qupath_import`
/// found in each, and what QuPath's classes become.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QuPathIn {
    pub files: Vec<QuPathFile>,
    /// A measurement table picked, if any.
    pub table: Option<String>,
    /// Every annotation brought in as an excluded region.
    pub exclude: bool,
    /// What a class becomes, where changed from the daemon's default: a
    /// region's name, "Excluded", or "" (left out of the regions).
    pub classes: BTreeMap<String, String>,
    /// The fields brought in so far, and the last error.
    pub done: Vec<String>,
    pub error: Option<String>,
    pub busy: bool,
    /// The previews are being read.
    pub previewing: bool,
    /// QuPath's cells applied to the fields brought in (question 543).
    pub applied: Vec<String>,
}

/// One GeoJSON file picked (absolute, on the analysis's device): the field
/// its name matches here, and the daemon's preview.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QuPathFile {
    pub path: String,
    pub field: Option<String>,
    pub preview: Option<Result<QuPathPreview, String>>,
}

/// What a QuPath file holds, before anything is saved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QuPathPreview {
    pub field: String,
    pub regions: usize,
    pub cells: u64,
    pub joined: u64,
    /// Each class's annotations and cells.
    pub classes: BTreeMap<String, (u64, u64)>,
}

impl QuPathPreview {
    pub fn read(v: &serde_json::Value) -> Self {
        let n = |v: &serde_json::Value| v.as_u64().unwrap_or(0);
        QuPathPreview {
            field: v["field"].as_str().unwrap_or_default().to_string(),
            regions: v["regions"].as_array().map_or(0, Vec::len),
            cells: n(&v["cells"]),
            joined: n(&v["joined"]),
            classes: v["classes"]
                .as_object()
                .map(|m| {
                    m.iter()
                        .map(|(k, c)| (k.clone(), (n(&c["annotations"]), n(&c["cells"]))))
                        .collect()
                })
                .unwrap_or_default(),
        }
    }
}

/// What a QuPath class becomes by default, as the daemon maps it: Tumor
/// as Tumour, Stroma, and Ignore… classes excluded.
pub fn class_default(class: &str) -> String {
    let lower = class.to_lowercase();
    match lower.as_str() {
        "tumor" | "tumour" => "Tumour".into(),
        "stroma" => "Stroma".into(),
        "excluded" => "Excluded".into(),
        _ if lower.starts_with("ignore") => "Excluded".into(),
        _ => class.to_string(),
    }
}

/// Save for QuPath…: what to write and the fields written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QuPathOut {
    pub scope: QuPathScope,
    pub include: sandhill_proto::ImageQuPathExport,
    /// Fields written, the combined table and its cells.
    pub written: Vec<String>,
    pub cells_table: Option<String>,
    pub cells: Option<u64>,
    pub error: Option<String>,
    pub busy: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QuPathScope {
    #[default]
    All,
    Flagged,
}

/// Phase 3's part of a window's immunofluorescence Guide.
#[derive(Clone, Debug, PartialEq)]
pub struct AreasGuide {
    // ---- Channels' Measure (questions 532 and 533) ----
    /// Each Channels row's areas and vessels, read from the record (its
    /// saved choices, or Guess before any).
    pub picks: Option<Vec<AreaPick>>,
    /// The daemon's guesses, by row.
    pub suggested: Option<Suggested>,

    // ---- Image quality: corrections and regions ----
    /// A correction's card, open.
    pub card: Option<Correction>,
    /// The flat-field from the lab's own pictures (Change…, question 535).
    pub own_flat: bool,
    /// The lab's own bright and dark pictures, by Channels row.
    pub flat_refs: BTreeMap<u32, FlatPictures>,
    /// Each single-stained control's stained Channels row, as chosen.
    pub stains: BTreeMap<String, u32>,
    /// Undo the Correction, asked in its row.
    pub undo_ask: Option<Correction>,

    // ---- Positive areas ----
    /// The lines read by `plan_image_areas` (blinded while hidden).
    pub lines: Option<Result<Vec<AreaLine>, String>>,
    pub loading: bool,
    /// The marker whose line is shown.
    pub shown: usize,
    /// Lines set by eye, by Channels row.
    pub drafts: BTreeMap<u32, LineDraft>,
    pub groups_hidden: bool,
    /// The lines' page shown again after they were saved (Change…).
    pub editing: bool,
    /// The settings sent (Change…'s Apply).
    pub settings: ImageAreaSettings,
    pub change: bool,
    /// The saved tables, read for the results (the revision they are for).
    pub tables: Option<(u64, Result<AreaTables, String>)>,
    /// The tissue shown on every field.
    pub show_tissue: bool,
    /// The measure's block progress (`read_image_area_progress`).
    pub progress: Option<serde_json::Value>,

    // ---- QuPath ----
    pub qupath_in: Option<QuPathIn>,
    pub qupath_out: Option<QuPathOut>,

    // ---- Large images ----
    pub pyramid: Option<Pyramid>,
}

impl Default for AreasGuide {
    fn default() -> Self {
        AreasGuide {
            picks: None,
            suggested: None,
            card: None,
            own_flat: false,
            flat_refs: BTreeMap::new(),
            stains: BTreeMap::new(),
            undo_ask: None,
            lines: None,
            loading: false,
            shown: 0,
            drafts: BTreeMap::new(),
            groups_hidden: true,
            editing: false,
            settings: ImageAreaSettings::default(),
            change: false,
            tables: None,
            show_tissue: false,
            progress: None,
            qupath_in: None,
            qupath_out: None,
            pyramid: None,
        }
    }
}

impl AreasGuide {
    /// A line set by eye, or none.
    pub fn draft(&self, channel: u32) -> Option<LineDraft> {
        self.drafts.get(&channel).copied()
    }

    /// The method a saved or suggested line goes by.
    pub fn method_of(&self, line: &AreaLine) -> Option<(f64, CellThresholdMethod)> {
        match self.drafts.get(&line.channel) {
            Some(d) => Some((d.value, d.method)),
            None => line.suggestion.map(|v| (v, line.method)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vessel_and_coverage_markers_are_guessed_from_their_names() {
        for name in ["CD31", "cd-31", "PECAM-1", "vWF", "Podocalyxin", "Lectin"] {
            assert_eq!(role_of(name), AreaRole::Vessels, "{name}");
        }
        for name in ["αSMA", "aSMA", "SMA", "Desmin", "NG2", "PDGFRβ", "PDGFRb"] {
            assert_eq!(role_of(name), AreaRole::Coverage, "{name}");
        }
        for name in ["Ki67", "CD8", "DAPI", ""] {
            assert_eq!(role_of(name), AreaRole::Other, "{name}");
        }
    }

    #[test]
    fn a_vessel_marker_is_covered_by_the_coverage_marker() {
        let g = guesses(&[(1, "CD31".into()), (2, "αSMA".into()), (3, "Ki67".into())]);
        assert_eq!(
            g[&1],
            AreaChoice {
                area: true,
                vessels: true,
                coverage: Some(2)
            }
        );
        assert_eq!(
            g[&2],
            AreaChoice {
                area: true,
                vessels: false,
                coverage: None
            }
        );
        assert!(!g[&3].any());
        let alone = guesses(&[(1, "CD34".into())]);
        assert_eq!(alone[&1].coverage, None);
    }
}
