//! Phase 3's state in a window's Guide, "Areas and vessels" (Juanjose,
//! 2026-12-02, questions 532 to 548; drawn in
//! `docs/design/ui/immunofluorescence/phase3-screens-page.html`): what
//! Channels' Measure ticks for areas and vessels, Image quality's two
//! corrections and its regions, Positive areas' lines, QuPath's files and
//! the large-image asks hold between the record's reads.

use std::collections::BTreeMap;

use sandhill_proto::{AreaRole, CellThresholdMethod, ImageAreaSettings};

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

/// Each marker row's guess: a vessel marker is measured as area and
/// vessels, covered by the first coverage marker; a coverage marker as
/// area. `markers` are (Channels row, name) for the rows used as markers.
pub fn guesses(markers: &[(usize, String)]) -> BTreeMap<usize, AreaChoice> {
    let cover = markers
        .iter()
        .find(|(_, n)| AreaRole::guess(n) == AreaRole::Coverage)
        .map(|(i, _)| *i as u32);
    markers
        .iter()
        .map(|(i, n)| {
            let choice = match AreaRole::guess(n) {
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
    pub original_checked: bool,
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
    /// The field the image view showed last, for This field.
    pub this_field: Option<String>,
    /// Into: the folder in the project the files go to.
    pub into: Option<nsh_core::prelude::Signal<String>>,
    /// What Save would write, as the daemon counts it (none until asked).
    pub plan: Option<QuPathPlan>,
    /// The plan asked for last: an older answer is dropped.
    pub plan_asked: u64,
    /// Where the last save wrote, as the daemon says.
    pub written_into: Option<String>,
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
    /// The field the image view showed last.
    This,
}

/// Where Save for QuPath writes, unless Into says otherwise.
pub const QUPATH_INTO: &str = "results/qupath/";

/// What Save for QuPath would write, as the daemon counts it
/// (`plan_image_qupath_export`): the files, and the objects in them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QuPathPlan {
    /// The files' names, when the daemon names them.
    pub files: Vec<String>,
    pub geojson_files: u64,
    pub cells: Option<u64>,
    pub regions: Option<u64>,
    pub exclusions: Option<u64>,
    pub vessels: Option<u64>,
}

impl QuPathPlan {
    pub fn read(v: &serde_json::Value) -> Self {
        let files = v["fields"]
            .as_object()
            .map(|m| {
                m.values()
                    .filter_map(|f| f["geojson"].as_str())
                    .map(|p| p.rsplit('/').next().unwrap_or(p).to_string())
                    .collect()
            })
            .unwrap_or_default();
        QuPathPlan {
            files,
            geojson_files: v["geojson_files"].as_u64().unwrap_or_default(),
            cells: v["cells"].as_u64(),
            regions: v["regions"].as_u64(),
            exclusions: v["exclusions"].as_u64(),
            vessels: v["vessels"].as_u64(),
        }
    }
}

/// The fields Save for QuPath writes: every field still in, those a
/// quality check flagged, or the one the image view showed last.
pub fn qupath_fields(
    imaging: &sandhill_proto::GuidedImaging,
    scope: QuPathScope,
    this: Option<&str>,
) -> Vec<String> {
    let flagged: std::collections::BTreeSet<&str> = imaging
        .quality
        .as_ref()
        .map(|q| {
            q.checks
                .iter()
                .filter(|c| c.status == sandhill_proto::ImageCheckStatus::Warning)
                .flat_map(|c| c.fields.iter().map(String::as_str))
                .collect()
        })
        .unwrap_or_default();
    imaging
        .fields
        .iter()
        .filter(|f| f.exclusion.is_none())
        .filter(|f| match scope {
            QuPathScope::All => true,
            QuPathScope::Flagged => flagged.contains(f.id.as_str()),
            QuPathScope::This => this == Some(f.id.as_str()),
        })
        .map(|f| f.id.clone())
        .collect()
}

/// Into as typed, without its last slash; the usual folder when empty.
pub fn qupath_into(typed: &str) -> String {
    let t = typed.trim().trim_end_matches('/');
    if t.is_empty() {
        QUPATH_INTO.trim_end_matches('/').to_string()
    } else {
        t.to_string()
    }
}

/// Count by Hand for vessels: the five squares in turn, each vessel
/// clicked in the marker's channel alone; Sandhill's vessels stay hidden
/// until all five are sent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VesselHand {
    pub channel: u32,
    /// The square shown, of the five.
    pub square: usize,
    /// The marks in each square, in source pixels.
    pub marks: Vec<Vec<[f64; 2]>>,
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
    /// The control's pixels for the bleed-through card's scatter, once read.
    pub bleed_scatter: Option<super::area_facts::BleedScatter>,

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
    /// The record's revision the tissue pass was last asked at (asked
    /// once a revision).
    pub tissue_asked: Option<u64>,
    /// The Report's vessel outlines, once chosen: a vessel marker or none.
    pub report_vessels: Option<Option<u32>>,
    /// Count by Hand for vessels, while counting.
    pub vessel_hand: Option<VesselHand>,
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
            tissue_asked: None,
            report_vessels: None,
            vessel_hand: None,
            bleed_scatter: None,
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
        // The thymus file's names carry their dye (question 533's drawing).
        let dyed = guesses(&[(1, "CD31 AF532".into()), (2, "aSMA AF555".into())]);
        assert!(dyed[&1].vessels && dyed[&1].coverage == Some(2));
    }
}
