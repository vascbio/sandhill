//! The Western blot Guide. Phase 3, "Pictures, lanes and bands"
//! (Juanjose, 2026-12-08, Q1016 to Q1034, phase 0's answers Q1043 to
//! Q1051, Q1088; `docs/design/western-qpcr-plan.md`, sections 3 to 5,
//! drawn in `docs/design/ui/western-qpcr/` as `blots`, `lanes` and
//! `bands`): Your blots, Lanes, Your samples and Bands, worked by the
//! background program on the device that holds the pictures, with
//! sandhill-imaging's Python. Phase 4, "The answer" (Q1123): Normalise,
//! Compare groups (RT-qPCR's, in R) with the blot for a figure and the
//! uncropped blots, and the Report.
//!
//! - `run`: the workbench's side: the record read, each change sent with
//!   the latest revision, the pictures shown read through the device;
//! - `pages`: Your blots and Your samples;
//! - `blot`: the blot view (the picture, its lanes and boxes, dragged and
//!   clicked), Lanes and Bands with the lane's profile;
//! - `answer`, `answer_pages`: Normalise, Compare groups and the blot
//!   figure (phase 4);
//! - `guide`: the hooks into the Guide's frame (`quick::guided::view`).

pub(crate) mod answer;
pub(crate) mod answer_pages;
pub(crate) mod blot;
pub(crate) mod guide;
pub(crate) mod pages;
pub(crate) mod run;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use nsh_core::prelude::*;
use sandhill_proto::{
    BlotAsk, BlotBackground, BlotEdits, BlotFigure, BlotFigureOptions, BlotFix, BlotLaneHolds,
    BlotProfile, GuidedAnalysis, GuidedBlots, GuidedKind, GuidedStepId, ImageComparison,
    ImageSampleUnit,
};

pub use crate::quick::guided::qpcr::SampleRow;

/// Gel `membrane`'s planned lanes that hold something (phase 5): the
/// loading order Experiment design wrote.
pub fn plan_lanes(blots: &GuidedBlots, membrane: u32) -> Vec<sandhill_proto::PlannedLane> {
    let mut lanes: Vec<sandhill_proto::PlannedLane> = blots
        .planned
        .iter()
        .filter(|l| l.gel == membrane && l.holds != sandhill_proto::PlannedHolds::Empty)
        .cloned()
        .collect();
    lanes.sort_by_key(|l| l.lane);
    lanes
}

pub fn is_blots(analysis: &GuidedAnalysis) -> bool {
    analysis.kind == GuidedKind::WesternBlot
}

/// The blot figure's Options… while its dialog is open (Q1378): kept
/// apart from the Guide's state, so a choice made in it never draws the
/// page again.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct BlotOptions {
    /// Which opening this is: a picture for an earlier one is dropped.
    pub opened: u64,
    pub chosen: BlotFigureOptions,
    /// The choices the picture shown has: the kept figure's until Preview.
    pub drawn: BlotFigureOptions,
    /// Preview's picture, read.
    pub preview: Option<String>,
    pub drawing: bool,
    pub keeping: bool,
    /// What went wrong, said in the dialog.
    pub note: Option<String>,
}

impl BlotOptions {
    /// What the head says of the drawing.
    pub fn status(&self) -> &'static str {
        if self.keeping {
            "Keeping…"
        } else if self.drawing {
            "Drawing…"
        } else if self.chosen != self.drawn {
            crate::quick::view::options_dialog::CHANGED
        } else {
            ""
        }
    }
}

/// The blot figure as the pictures shown keep it: its file, with what it
/// shows, so a figure cut again is read again.
pub fn figure_key(f: &BlotFigure) -> String {
    let ranges: Vec<String> = f
        .strips
        .iter()
        .map(|s| format!("{}:{}:{}:{}", s.protein, s.top, s.low, s.high))
        .collect();
    let mut hash: u64 = 1469598103934665603;
    for b in ranges
        .join("|")
        .bytes()
        .chain(format!("{:?}", f.splits).bytes())
    {
        hash = (hash ^ u64::from(b)).wrapping_mul(1099511628211);
    }
    format!("{}?{hash:x}", f.png)
}

/// The header's chips: the tables written so far (drawn in `lanes` and
/// `bands`), never the pictures, which Your blots lists.
pub fn header_chips(analysis: &GuidedAnalysis) -> Option<Vec<(&'static str, String)>> {
    let blots = analysis.blots.as_deref()?;
    let mut chips = Vec::new();
    if !blots.membranes.is_empty() {
        chips.push(("table", "lanes.tsv".to_string()));
    }
    if !blots.bands.is_empty() {
        chips.push(("table", "bands.tsv".to_string()));
    }
    if blots.normalise.is_some() {
        chips.push(("table", "normalised.tsv".to_string()));
    }
    let compared = analysis
        .steps
        .iter()
        .any(|s| s.id == GuidedStepId::CompareGroups && crate::quick::guided::finished(s.status));
    if compared {
        chips.push(("table", "compare.tsv".to_string()));
    }
    Some(chips)
}

/// A lane as it is being changed on the membrane shown.
#[derive(Clone, Debug, PartialEq)]
pub struct LaneRow {
    pub left: f64,
    pub right: f64,
    pub holds: BlotLaneHolds,
    pub sample: Signal<String>,
    /// µg loaded, from the loading order (phase 5).
    pub load_ug: Option<f64>,
}

/// An antibody's row in Add the Antibodies….
#[derive(Clone, Debug, PartialEq)]
pub struct AntibodyRow {
    pub protein: String,
    pub maker: Signal<String>,
    pub catalogue: Signal<String>,
    pub lot: Signal<String>,
    pub rrid: Signal<String>,
    pub dilution: Signal<String>,
}

/// An edge being dragged on the blot view or the profile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drag {
    /// A lane's edge (its right edge when `right`), moved by this many
    /// of the picture's pixels so far.
    Lane { lane: usize, right: bool, by: f64 },
    /// A band's box edge on the profile (its bottom when `bottom`), moved
    /// by this many rows so far.
    Box { band: u32, bottom: bool, by: f64 },
}

thread_local! {
    static LIVE: std::cell::OnceCell<Signal<Option<Drag>>> = const { std::cell::OnceCell::new() };
}

/// The edge being dragged, followed by the drawings alone: the page isn't
/// drawn again while it moves (which would end the drag), only once it is
/// let go and saved.
pub fn live() -> Signal<Option<Drag>> {
    LIVE.with(|l| *l.get_or_init(|| Owner::detached().run(|| signal(None))))
}

/// A lane's edges with a dragged edge moved.
pub fn dragged(lanes: &[(f64, f64)], drag: Option<Drag>) -> Vec<(f64, f64)> {
    lanes
        .iter()
        .enumerate()
        .map(|(i, &(l, r))| match drag {
            Some(Drag::Lane { lane, right, by }) if lane == i => {
                if right {
                    (l, (r + by).max(l + 2.0))
                } else {
                    ((l + by).min(r - 2.0), r)
                }
            }
            _ => (l, r),
        })
        .collect()
}

/// A question open under the blot view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asking {
    /// How Many Lanes?… with the count typed.
    HowMany,
    /// Straighten… with the degrees typed.
    Straighten,
    /// Paste the Loading Order….
    Paste,
    /// Change the Sizes… of the marker.
    Sizes,
}

/// The Guide's own state for a Western blot analysis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlotsGuide {
    /// Whose state this is: a new analysis starts again.
    pub project: Option<String>,
    /// The record's Western blot part, as last read.
    pub blots: Option<GuidedBlots>,
    /// Your blots' answers, sent whole with every change.
    pub edits: BlotEdits,
    /// What each picture shows, as typed, by picture.
    pub proteins: Vec<(String, Signal<String>)>,
    /// The pictures shown, read through the device: their file in the
    /// project, and the picture once read (`None` while it is read or
    /// when it can't be).
    pub shown: BTreeMap<String, Option<String>>,
    /// "As the imager saved them" in place of dark bands on light.
    pub as_saved: bool,
    /// The membrane and the picture shown in Lanes and Bands.
    pub membrane: u32,
    pub picture: Option<String>,
    /// The lanes of the membrane shown, as being changed.
    pub lanes: Vec<LaneRow>,
    /// "Remove Lane 3?" asked in the lane's column.
    pub removing: Option<usize>,
    /// A question open under the blot view, with its field.
    pub asking: Option<(Asking, Signal<String>)>,
    /// Add the Antibodies…, open.
    pub antibodies: Option<Vec<AntibodyRow>>,
    pub unit: Option<ImageSampleUnit>,
    pub samples: Vec<SampleRow>,
    /// Bands: the bands asked for, the boxes moved by hand, the
    /// background, as last sent.
    pub asks: Vec<BlotAsk>,
    pub fixes: Vec<BlotFix>,
    pub background: BlotBackground,
    /// Add a Band: the next click on the picture asks for another band.
    pub adding: bool,
    /// The lane whose profile is shown, on the picture shown.
    pub lane: Option<u32>,
    pub profile: Option<(String, u32, BlotProfile)>,
    /// The blot view drawn large.
    pub large: bool,
    /// The blot view's width, as laid out.
    pub width: f32,
    /// Normalise's table shows this protein.
    pub table_protein: Option<String>,
    /// Normalise's Change…, open.
    pub normalise_change: bool,
    /// Compare groups' Change…, as being chosen.
    pub changing: Option<ImageComparison>,
    /// It compares with another control group now: Normalise's figures
    /// follow it.
    pub redraw: bool,
    /// sandhill-imaging isn't on the device: its review is offered.
    pub needs_tools: bool,
    /// The pictures are being read.
    pub reading: bool,
    /// A change is on its way to the device.
    pub sending: bool,
    pub error: Option<String>,
}

impl BlotsGuide {
    pub fn revision(&self) -> Option<u64> {
        self.blots.as_ref().map(|b| b.revision)
    }

    /// Whether a name typed for a lane of the membrane shown isn't saved
    /// yet.
    pub fn names_typed(&self) -> bool {
        let membranes = self.blots.iter().flat_map(|b| &b.membranes);
        let shown = membranes.filter(|m| m.membrane == self.membrane);
        let mut lanes = shown.flat_map(|m| self.lanes.iter().zip(&m.lanes));
        lanes.any(|(typed, saved)| {
            let name = typed.sample.get_untracked();
            typed.holds == BlotLaneHolds::Sample && name.trim() != saved.sample.trim()
        })
    }

    /// The typed protein field of `picture`.
    pub fn protein(&self, picture: &str) -> Option<Signal<String>> {
        self.proteins
            .iter()
            .find(|(p, _)| p == picture)
            .map(|(_, s)| *s)
    }
}

// ---- Geometry: the picture's pixels and the points drawn --------------------

/// Where a lane's edge sits on row `y`: the lanes lean with the gel, as
/// the measurer's `lane_columns` has them (`assets/quick/blots/blots.py`).
pub fn edge_at(edge: f64, slant: f64, y: f64) -> f64 {
    edge + slant * y
}

/// The lane under a point of the picture (its pixels), or the nearest one.
pub fn lane_at(lanes: &[(f64, f64)], slant: f64, x: f64, y: f64) -> Option<usize> {
    let inside = lanes
        .iter()
        .position(|&(l, r)| edge_at(l, slant, y) <= x && x <= edge_at(r, slant, y));
    inside.or_else(|| {
        lanes
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                let da = (edge_at((a.0 + a.1) / 2.0, slant, y) - x).abs();
                let db = (edge_at((b.0 + b.1) / 2.0, slant, y) - x).abs();
                da.total_cmp(&db)
            })
            .map(|(i, _)| i)
    })
}

/// Points drawn for each of the picture's pixels, across and down. Across:
/// as wide as `room`, and wide enough that the closest two lanes' columns
/// each hold a name (`least` points for `pitch` pixels), never more than
/// the picture's own pixels; the view scrolls across when the lanes need
/// the room. Down: the same, but no taller than `tallest`, so a tall
/// picture is drawn squeezed down its length, as the drawings show it.
pub fn scale_for(
    width: u32,
    height: u32,
    room: f32,
    tallest: f32,
    pitch: f64,
    least: f32,
) -> (f32, f32) {
    let (w, h) = (width.max(1) as f32, height.max(1) as f32);
    let lanes = if pitch > 0.0 {
        least / pitch as f32
    } else {
        0.0
    };
    let across = (room / w).max(lanes).min(1.0);
    (across, across.min(tallest / h))
}

/// The closest two lanes' middles, in pixels; one lane's own width.
pub fn pitch(lanes: &[(f64, f64)]) -> f64 {
    let middles: Vec<f64> = lanes.iter().map(|(l, r)| (l + r) / 2.0).collect();
    let closest = middles
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(f64::INFINITY, f64::min);
    if closest.is_finite() {
        closest
    } else {
        lanes.first().map_or(0.0, |(l, r)| r - l)
    }
}

// ---- Words ---------------------------------------------------------------------

/// A whole number with thousands marked: "1,486".
pub fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("−{out}") } else { out }
}

/// A band's volume as the table shows it, in thousands, rounded half
/// away from zero: 1,486,402 is "1,486".
pub fn in_thousands(volume: f64) -> String {
    thousands((volume / 1000.0).round() as i64)
}

/// A pasted loading order: one name for each lane, from a spreadsheet's
/// row or column or a notebook's list. Empty cells are kept, so a gap
/// stays a gap.
pub fn loading_order(text: &str) -> Vec<String> {
    let text = text.trim_matches(['\n', '\r']);
    let cells: Vec<String> = if text.contains('\n') {
        text.lines()
            .map(|l| l.split('\t').next().unwrap_or("").trim().to_string())
            .collect()
    } else if text.contains('\t') {
        text.split('\t').map(|c| c.trim().to_string()).collect()
    } else if text.contains(',') {
        text.split(',').map(|c| c.trim().to_string()).collect()
    } else {
        text.split_whitespace().map(str::to_string).collect()
    };
    cells
}

/// Marker sizes as typed: "250, 150, 100 75 50" in kDa, largest first.
pub fn sizes(text: &str) -> Result<Vec<f64>, String> {
    let mut out = Vec::new();
    for part in text
        .split([',', ' ', '\t', '\n', ';'])
        .filter(|p| !p.is_empty())
    {
        let value: f64 = part
            .trim_end_matches("kDa")
            .trim()
            .parse()
            .map_err(|_| format!("“{part}” isn’t a size in kDa."))?;
        if value <= 0.0 {
            return Err("Each size is more than 0 kDa.".into());
        }
        out.push(value);
    }
    if out.len() < 2 {
        return Err("Type at least two sizes, from the top.".into());
    }
    if !out.windows(2).all(|w| w[0] > w[1]) {
        return Err("Type the sizes from the top of the gel: largest first.".into());
    }
    Ok(out)
}

/// "250, 150, 100, 75, 50, 37, 25, 20 and 15".
pub fn sizes_words(sizes: &[f64]) -> String {
    let words: Vec<String> = sizes
        .iter()
        .map(|s| {
            if s.fract() == 0.0 {
                format!("{s:.0}")
            } else {
                format!("{s}")
            }
        })
        .collect();
    match words.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}
