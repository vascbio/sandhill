//! The immunofluorescence Guide. Phase 1, "Images in and checked"
//! (Juanjose, 2026-12-01, questions 476 and 480 to 494;
//! `docs/design/immunostaining-plan.md`, sections 2, 3, 7 and 8; drawn in
//! `docs/design/ui/immunofluorescence/screens-page.html`): Your images,
//! Channels, Your samples and Image quality. Phase 2, "Cells and markers"
//! (questions 501 to 517; drawn in `phase2-screens-page.html`): Channels'
//! Measure, Find the cells, Check the cells, Positive cells, Compare
//! groups and the Report. All worked by the background program on the
//! device that holds the images (`docs/protocol.md`, Immunofluorescence
//! images, and Cells and markers). Phase 3,
//! "Areas and vessels" (questions 532 to 548; drawn in
//! `phase3-screens-page.html`): Measure's area ticks, Image quality's
//! corrections and regions, Positive areas, QuPath in and out, large
//! images, and Compare groups and the Report grown with them.
//!
//! - `words`: every line, made from the record's numbers;
//! - `review`: sandhill-imaging's review before it is made, shown in Your
//!   images and in a microscope file's tab;
//! - `view`: the steps' pages and footers, drawn from plain values;
//! - `run`: the workbench's side: reading the record, the review, the
//!   jobs (make, read, check), and every save with the latest revision;
//! - `cells`, `facts` and `cells_run`: phase 2's state, what its steps keep
//!   in the record, and its calls;
//! - `areas`, `area_facts` and `areas_run`: phase 3's.

pub(crate) mod addons_run;
pub(crate) mod area_facts;
pub(crate) mod areas;
pub(crate) mod areas_run;
pub(crate) mod bundle_send;
pub(crate) mod cells;
pub(crate) mod cells_run;
pub(crate) mod cells_words;
pub(crate) mod facts;
pub(crate) mod guide;
pub(crate) mod review;
pub(crate) mod run;
pub(crate) mod squares_run;
pub(crate) mod view;
pub(crate) mod view_hook;
pub(crate) mod words;

#[cfg(test)]
mod tests;

use nsh_core::prelude::*;
use sandhill_proto::{
    FieldChoice, GuidedAnalysis, GuidedImaging, GuidedStepId, ImageChannelUse, ImageField,
    ImageProjection, ImageRole, ImageSampleUnit, ImagingReview, SystemStats,
};

pub fn is_images(analysis: &GuidedAnalysis) -> bool {
    analysis.kind.imaging()
}

/// A step skipped on purpose: the cell steps of an analysis without cells
/// (Measure counts no cells, and areas or vessels are measured), with the
/// rail's line for it.
pub fn skipped(analysis: &GuidedAnalysis, id: GuidedStepId) -> Option<&'static str> {
    if analysis.kind == sandhill_proto::GuidedKind::Brightfield && id == GuidedStepId::PositiveAreas
    {
        return Some("Nuclei only");
    }
    if !matches!(
        id,
        GuidedStepId::FindCells | GuidedStepId::CheckCells | GuidedStepId::PositiveCells
    ) {
        return None;
    }
    let cells = facts::channels(analysis).positive_cells?;
    let areas = area_facts::area_markers(analysis)?;
    let vessels = areas.iter().filter(|m| m.vessels).count();
    (cells.is_empty() && !areas.is_empty()).then_some(match vessels {
        _ if id != GuidedStepId::FindCells => "Skipped",
        0 => "Skipped: areas only",
        n if n == areas.len() => "Skipped: vessels only",
        _ => "Skipped: no cells",
    })
}

/// Which background job runs for this analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    /// Making or repairing sandhill-imaging.
    Tools,
    /// Reading the files (Your images).
    Read,
    /// Checking every field (Image quality).
    Quality,
    /// Trying the finders on a few fields (Try on a Few Fields).
    Trial,
    /// Finding the cells in every field.
    Find,
    /// Comparing the groups in R.
    Compare,
    /// Writing the report and the pictures for the paper.
    Report,
    /// Image quality's corrections: flat-field and bleed-through.
    Calibrate,
    /// Measuring areas and vessels in every field.
    Areas,
    /// Finding the tissue before any line (Positive areas' first page).
    Tissue,
}

impl Work {
    /// The step an agent may have asked for, which this job runs whole: a
    /// trial or a correction isn't one.
    pub fn asked_step(self) -> Option<GuidedStepId> {
        matches!(self, Work::Quality | Work::Find | Work::Compare)
            .then(|| self.step())
            .flatten()
    }

    /// The daemon's job titles (`crates/daemon/src/quick/images/mod.rs`).
    pub fn title(self) -> &'static str {
        match self {
            Work::Tools => "Make or repair sandhill-imaging",
            Work::Read => "Read microscope images",
            Work::Quality => "Check microscope images",
            Work::Trial => "Try finding cells on a few fields",
            Work::Find => "Find cells in microscope images",
            Work::Compare => "Compare groups in microscope images",
            Work::Report => "Write the immunofluorescence report",
            Work::Calibrate => "Calibrate microscope images",
            Work::Areas => sandhill_proto::MEASURE_AREAS_JOB,
            Work::Tissue => "Prepare tissue preview",
        }
    }

    /// The step whose page runs it, for the step list's spinner; none for
    /// making the tools, which every step waits for.
    pub fn step(self) -> Option<GuidedStepId> {
        Some(match self {
            Work::Tools => return None,
            Work::Read => GuidedStepId::Images,
            Work::Quality | Work::Calibrate => GuidedStepId::ImageQuality,
            Work::Trial | Work::Find => GuidedStepId::FindCells,
            Work::Compare => GuidedStepId::CompareGroups,
            Work::Report => GuidedStepId::Report,
            Work::Areas | Work::Tissue => GuidedStepId::PositiveAreas,
        })
    }

    pub fn from_title(title: &str) -> Option<Work> {
        [
            Work::Tools,
            Work::Read,
            Work::Quality,
            Work::Trial,
            Work::Find,
            Work::Compare,
            Work::Report,
            Work::Calibrate,
            Work::Areas,
            Work::Tissue,
        ]
        .into_iter()
        .find(|w| w.title() == title)
    }
}

/// A job followed in the Guide.
#[derive(Clone, Debug, PartialEq)]
pub struct Running {
    pub work: Work,
    pub job: crate::welcome::install_job::Job,
    /// When it started, in milliseconds since the epoch.
    pub started_ms: i64,
    /// Stop asks in the footer's row.
    pub stop_asked: bool,
    /// Stop was pressed.
    pub stopped: bool,
}

/// One sample's row in Your images: its fields, the name they go by, and
/// its role.
#[derive(Clone, Debug, PartialEq)]
pub struct SampleRow {
    /// The name the record has for these fields now.
    pub was: String,
    pub role: ImageRole,
    /// The fields in this row, in the record's order.
    pub fields: Vec<String>,
    pub name: Signal<String>,
    pub role_now: Signal<ImageRole>,
}

/// Your images' choices before they are saved.
#[derive(Clone, Debug, PartialEq)]
pub struct ImagesDraft {
    pub rows: Vec<SampleRow>,
    pub field_choice: FieldChoice,
    pub projection: ImageProjection,
    /// The pixel size typed in, when the files carry none.
    pub pixel: Signal<String>,
    /// It is used for every image, also where a file has one.
    pub pixel_for_all: Signal<bool>,
    /// The table shows each field rather than each sample.
    pub each_field: bool,
}

/// One channel's row in Channels.
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelRow {
    pub marker: Signal<String>,
    pub use_as: ImageChannelUse,
    pub colour: Option<String>,
}

/// Your samples' choices before they are saved.
#[derive(Clone, Debug, PartialEq)]
pub struct SamplesDraft {
    pub unit: Option<ImageSampleUnit>,
    /// The factors' names, in their columns' order.
    pub factors: Vec<Signal<String>>,
    /// Each sample: its name, kept, and a value per factor column.
    pub rows: Vec<(String, bool, Vec<Signal<String>>)>,
    pub group: Option<usize>,
    pub pairs: Option<usize>,
    pub from_sheet: Option<String>,
    /// The factor cell typed into after its menu's New Value… (sample row,
    /// factor column); the others are dropdowns.
    pub typing: Option<(usize, usize)>,
}

/// What Image quality shows under its rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detail {
    Settings,
    Focus,
    Autofluorescence,
}

/// An on-request add-on's card: its review once read, with the NVIDIA
/// cards found (`nvidia` in the reply) beside it.
#[derive(Clone, Debug, PartialEq)]
pub struct AddonCard {
    pub addon: sandhill_proto::ImagingAddon,
    pub review: Option<Result<(sandhill_proto::ImagingCellToolsReview, serde_json::Value), String>>,
}

/// One window's immunofluorescence Guide (`Guide::images`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImagesGuide {
    /// The analysis these are about.
    pub project: Option<String>,
    /// The latest record's imaging part: from `guided_read`, or a save's
    /// answer.
    pub imaging: Option<GuidedImaging>,
    /// sandhill-imaging's review on the analysis's device.
    pub review: Option<Result<ImagingReview, String>>,
    pub reviewing: bool,
    pub show_command: bool,
    pub show_all: bool,
    /// "I'm allowed to run this here", on a cluster's login node.
    pub allow_node: bool,
    /// The device's processor, graphics chip and free space.
    pub stats: Option<SystemStats>,
    pub running: Option<Running>,
    /// A job that ended badly: its title and the end of its log.
    pub failed: Option<(Work, String)>,
    pub sending: bool,
    /// Reads of the record asked after a save or a job, not landed yet.
    /// Until they land, `imaging` holds the revision that save or job
    /// replaced, which the daemon refuses ("The image analysis changed").
    pub reading: u32,
    pub error: Option<String>,
    pub draft: Option<ImagesDraft>,
    pub channels: Option<Vec<ChannelRow>>,
    /// Channels' not-used rows all shown, not folded under "and N more".
    pub channels_all: bool,
    pub samples: Option<SamplesDraft>,
    /// Bytes in the display copies, once asked.
    pub display_bytes: Option<u64>,
    pub delete_asked: bool,
    /// An add-on's review card, NVIDIA or Bio-Formats (questions 546, 547).
    pub addon: Option<AddonCard>,
    /// The add-on whose job runs, for what follows it.
    pub after_addon: Option<sandhill_proto::ImagingAddon>,
    /// Image quality's detail under its rows.
    pub detail: Option<Detail>,
    /// Leave Out a Field…, asked in its row: the field and the reason.
    pub leave_out: Option<(String, Signal<String>)>,
    /// Image quality's switches before they are saved.
    pub settings_confirmed: Option<bool>,
    pub exclude_autofluorescence: Option<bool>,
    /// A step's job ended, and why it didn't end well: said to the agent
    /// that asked for it once the record is read again.
    pub ended: Option<(GuidedStepId, Option<String>)>,
    /// Change the Endings…, open in Your images: the endings typed, in
    /// channel order, separated by commas.
    pub endings: Option<Signal<String>>,
    /// Phase 2: cells and markers.
    pub cells: cells::CellsGuide,
    /// Phase 3: areas and vessels.
    pub areas: areas::AreasGuide,
}

impl ImagesGuide {
    pub fn imaging(&self) -> Option<&GuidedImaging> {
        self.imaging.as_ref()
    }

    pub fn running(&self, work: Work) -> bool {
        self.running.as_ref().is_some_and(|r| r.work == work)
    }

    /// A save or a job's start is on its way, or the record is being read
    /// again after one: nothing that carries the revision is sent, and the
    /// pages' buttons wait, until the revision held here is the latest.
    pub fn waiting(&self) -> bool {
        self.sending || self.reading > 0
    }

    /// The revision to send with a save or a run: none while `waiting`.
    pub fn send_revision(&self) -> Option<u64> {
        let imaging = self.imaging.as_ref()?;
        (!self.waiting()).then_some(imaging.revision)
    }

    /// A read asked with `images_reload` landed, failed or was dropped.
    pub fn read_landed(&mut self) {
        self.reading = self.reading.saturating_sub(1);
    }
}

/// The fields that count: read, not set aside, not left out.
pub fn usable(imaging: &GuidedImaging) -> impl Iterator<Item = &ImageField> {
    imaging.fields.iter().filter(|f| f.exclusion.is_none())
}

/// The sample rows of Your images: the record's fields grouped by sample,
/// samples first, then controls, each in the record's order.
pub fn sample_groups(imaging: &GuidedImaging) -> Vec<(String, ImageRole, Vec<&ImageField>)> {
    let mut groups: Vec<(String, ImageRole, Vec<&ImageField>)> = Vec::new();
    for field in &imaging.fields {
        match groups
            .iter_mut()
            .find(|(s, r, _)| *s == field.sample && *r == field.role)
        {
            Some((_, _, fields)) => fields.push(field),
            None => groups.push((field.sample.clone(), field.role, vec![field])),
        }
    }
    groups.sort_by_key(|(_, role, _)| *role != ImageRole::Sample);
    groups
}

/// The Guide header's chips: the images folder (not one per file), and
/// fields.tsv once it is written (question 478: never an image).
pub fn header_chips(analysis: &GuidedAnalysis) -> Option<Vec<(&'static str, String)>> {
    let imaging = analysis.imaging.as_deref()?;
    let mut chips = vec![("folder", words::folder_chip(imaging))];
    if let Some(table) = imaging
        .table
        .as_ref()
        .filter(|_| !imaging.fields.is_empty())
    {
        chips.push(("table", words::file_name(&table.file).to_string()));
    }
    Some(chips)
}
