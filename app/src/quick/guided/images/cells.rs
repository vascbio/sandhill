//! Phase 2's state in a window's Guide, "Cells and markers" (Juanjose,
//! 2026-12-01, questions 501 to 517; drawn in
//! `docs/design/ui/immunofluorescence/phase2-screens-page.html`): what
//! each of Channels' Measure, Find the cells, Check the cells, Positive
//! cells, Compare groups and the Report holds between the record's reads.

use std::collections::BTreeMap;

use nsh_core::prelude::*;
use sandhill_proto::bench_samples::{BenchSample, comparison_now};
use sandhill_proto::{
    CellCompartment, CellFinder, CellPreparation, CellThresholdMethod, CompareWith, DoublePositive,
    FindCellSettings, GuidedImaging, ImageComparison, ImageFoundCells, ImageGroupTest,
    ImageMeasureAdjustment, ImagingCellToolsReview,
};

use super::facts::{CellProgress, ComparisonPlan, MarkerLine, SampleShare, ToolsProgress};

/// One Channels row's Measure (questions 501 and 502).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    /// What the marker's name guesses, marked Guess until changed or
    /// continued.
    Guess,
    /// Chosen: measured in that compartment, or `None` not measured.
    Chosen(Option<CellCompartment>),
}

impl Measure {
    /// The compartment measured for a marker named `name`, and whether it
    /// is a guess.
    pub fn resolved(self, name: &str) -> (Option<CellCompartment>, bool) {
        match self {
            Measure::Guess => (Some(CellCompartment::guess(name)), true),
            Measure::Chosen(c) => (c, false),
        }
    }
}

/// What a finished add-on job goes on to (Add and Find the Cells, Try on a
/// Few Fields, or nothing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterTools {
    Find,
    Trial,
    Nothing,
}

/// Find the cells' Change…, before Apply.
#[derive(Clone, Debug, PartialEq)]
pub struct FindDraft {
    pub finder: CellFinder,
    pub diameter: Signal<String>,
    pub smallest: Signal<String>,
    pub growth: Signal<String>,
    /// Whole cells from a cell-edge channel (cultures), else each nucleus
    /// grown outwards.
    pub whole_cells: bool,
    /// Use the Processor Only.
    pub cpu_only: bool,
}

/// Count a Few by Hand, while clicking (question 509: Sandhill's outlines
/// hidden until it ends).
#[derive(Clone, Debug, PartialEq)]
pub struct HandCount {
    /// The patch clicked now (0 to 2).
    pub patch: usize,
    /// Each patch's clicks, in full-resolution pixels.
    pub marks: Vec<Vec<[f64; 2]>>,
}

/// What Check the cells shows open under its rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckDetail {
    /// The bleed-through pairs, sample by sample.
    Bleed,
    /// Every fix, newest first.
    Fixes,
}

/// A line while it is set: its value and how it was set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineDraft {
    pub value: f64,
    pub method: CellThresholdMethod,
}

/// Phase 2's part of a window's immunofluorescence Guide.
#[derive(Clone, Debug, PartialEq)]
pub struct CellsGuide {
    pub dab_rule: Option<[Signal<String>; 4]>,
    pub dab_bands: Option<[Signal<String>; 2]>,
    // ---- Channels' Measure (questions 501 and 502) ----
    /// Each Channels row's Measure, read from the record (its saved
    /// choices, or Guess before any).
    pub measure: Option<Vec<Measure>>,
    /// The Measure choices to send once Channels' save has a new revision.
    pub measure_pending: bool,

    // ---- Find the cells ----
    /// The add-on's review for a finder (InstanSeg, or Cellpose on request).
    pub review: Option<(CellFinder, Result<ImagingCellToolsReview, String>)>,
    pub reviewing: bool,
    /// The settings Find the Cells sends: the last run's, or Change…'s
    /// Apply.
    pub settings: FindCellSettings,
    /// Change…'s Apply was used (the record's settings no longer replace
    /// them).
    pub settings_set: bool,
    /// Change…, open.
    pub change: Option<FindDraft>,
    /// Cellpose's review shown in the step (question 505).
    pub cellpose: bool,
    /// The find job's rows (`image_cell_progress`).
    pub progress: Option<CellProgress>,
    /// The add-on job's state (`image_tools_progress`).
    pub tools: Option<ToolsProgress>,
    pub after_tools: Option<AfterTools>,
    /// The trial's classical outlines shown.
    pub show_classical: bool,
    /// Find the cells again?, asked in the footer's row (question 508).
    pub find_again: bool,
    /// Download on This Mac and Send, once started.
    pub send: Option<super::bundle_send::BundleSend>,
    /// The found cells' table and nucleus sizes (`read_image_found_cells`),
    /// and the Find and Check facts they were read for.
    pub found: Option<Result<ImageFoundCells, String>>,
    pub found_for: Option<u64>,

    // ---- Check the cells ----
    pub hand: Option<HandCount>,
    /// Count a Few by Hand's clicks once finished, sent with Confirm.
    pub hand_done: Option<Vec<Vec<[f64; 2]>>>,
    /// What is open under the rows.
    pub check_detail: Option<CheckDetail>,
    /// Undo… on one fix in the list, asked in its row: its field and its
    /// place among the field's fixes.
    pub undo_asked: Option<(String, usize)>,

    // ---- Positive cells ----
    pub lines: Option<Result<Vec<MarkerLine>, String>>,
    pub loading_lines: bool,
    pub drafts: BTreeMap<u32, LineDraft>,
    /// Group names hidden while lines are set (on at first).
    pub groups_hidden: bool,
    /// The marker whose line is shown (its place among the lines).
    pub shown: usize,
    pub double: Option<DoublePositive>,
    /// Change… on the saved lines: set them again.
    pub editing_lines: bool,
    /// Each sample's shares read from the daemon, for lines saved before
    /// the record kept them.
    pub shares: Option<Result<Vec<SampleShare>, String>>,

    // ---- Compare groups ----
    pub plan: Option<Result<ComparisonPlan, String>>,
    /// The measures ticked, in the plan's order.
    pub measures: Option<Vec<String>>,
    pub test_anyway: Vec<String>,
    /// Two named regions compared within the same samples; none yet means
    /// every pair the samples share (question 541).
    pub region_pairs: Option<Vec<[String; 2]>>,
    /// Regions every group has, the groups compared inside them too.
    pub within_regions: Vec<String>,
    /// Test Anyway…, asked in the measure's row.
    pub anyway_asked: Option<String>,
    pub test: ImageGroupTest,
    /// Change…'s choices on the engine (`p2-image-choose`).
    pub engine: EngineChoice,
    /// Change…'s draft while it is open: nothing changes until Use This
    /// Test.
    pub draft: Option<ImageDraft>,
    /// Options… for every SuperPlot; its draft is the dialog's own
    /// (`ImageOptions`, Q1378).
    pub figure: Option<sandhill_proto::GroupFigureOptions>,
    pub compare_change: bool,
    /// Holm's adjustment across the measures, or none.
    pub adjustment: ImageMeasureAdjustment,
    /// What a sample needs before it is warned about: fields and cells.
    pub min_fields: u32,
    pub min_cells: u32,
    /// Change…'s two boxes for them while it is open.
    pub floors: Option<(Signal<String>, Signal<String>)>,
    /// The settings above came from the last comparison or the plan.
    pub compare_read: bool,

    // ---- Report ----
    /// Choose Other Fields…: the fields picked so far.
    pub choose: Option<Vec<String>>,
}

/// Compare groups' choices on the engine (phase 2, `p2-image-choose`):
/// which comparisons, differences or ratios, and a test from Explore's
/// list (none: the design's own).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EngineChoice {
    pub compare: sandhill_proto::CompareWith,
    /// The chosen pairs, each later group with an earlier one.
    pub pairs: Vec<[String; 2]>,
    pub compare_as: sandhill_proto::CompareAs,
    pub test: Option<sandhill_proto::GroupTest>,
    /// The chosen pairs' adjustment picked with the test (none: Holm's).
    pub correction: Option<String>,
}

impl EngineChoice {
    /// The pairs whose groups can both be compared.
    pub fn pairs_there(&self, imaging: &GuidedImaging) -> Vec<[String; 2]> {
        let groups = imaging.groups();
        let there = |pair: &&[String; 2]| pair.iter().all(|g| groups.contains(&g.as_str()));
        self.pairs.iter().filter(there).cloned().collect()
    }

    /// What runs of it: the pairs that are there, and each group with the
    /// control when none is, as the page says.
    pub fn as_run(&self, imaging: &GuidedImaging) -> Self {
        let mut runs = self.clone();
        runs.pairs = match self.compare {
            CompareWith::Pairs => self.pairs_there(imaging),
            CompareWith::Control | CompareWith::EveryPair => Vec::new(),
        };
        if self.compare == CompareWith::Pairs && runs.pairs.is_empty() {
            runs.compare = CompareWith::Control;
            runs.correction = None;
        }
        runs
    }
}

/// `comparison`, chosen of `then`, with its groups by their names now, and
/// each pair the later group with the earlier one.
pub fn chosen_now(
    then: &[BenchSample],
    imaging: &GuidedImaging,
    comparison: ImageComparison,
) -> ImageComparison {
    let mut chosen = comparison_now(then, &imaging.bench_samples(), comparison);
    let groups = imaging.groups();
    let at = |group: &String| groups.iter().position(|g| g == group);
    for pair in &mut chosen.pairs {
        if at(&pair[1]).is_some_and(|b| at(&pair[0]).is_some_and(|a| b < a)) {
            pair.swap(0, 1);
        }
    }
    chosen
}

impl CellsGuide {
    /// The samples were `then` until this record: what is chosen on the page
    /// goes on with the groups' names now.
    pub fn follow_groups(&mut self, then: &[BenchSample], imaging: &GuidedImaging) {
        let draft = self.draft.as_mut().map(|draft| &mut draft.engine);
        for engine in [Some(&mut self.engine), draft].into_iter().flatten() {
            let of = ImageComparison {
                pairs: std::mem::take(&mut engine.pairs),
                ..ImageComparison::default()
            };
            engine.pairs = chosen_now(then, imaging, of).pairs;
        }
        let of = ImageComparison {
            figure: self.figure.take(),
            ..ImageComparison::default()
        };
        self.figure = chosen_now(then, imaging, of).figure;
    }
}

/// Change…'s draft: the engine's choices, every field (the mixed model)
/// and the adjustment across measures.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImageDraft {
    pub engine: EngineChoice,
    pub every_field: bool,
    pub adjustment: ImageMeasureAdjustment,
}

impl Default for CellsGuide {
    fn default() -> Self {
        CellsGuide {
            dab_rule: None,
            dab_bands: None,
            measure: None,
            measure_pending: false,
            review: None,
            reviewing: false,
            settings: FindCellSettings::default(),
            settings_set: false,
            change: None,
            cellpose: false,
            progress: None,
            tools: None,
            after_tools: None,
            show_classical: false,
            find_again: false,
            send: None,
            found: None,
            found_for: None,
            hand: None,
            hand_done: None,
            check_detail: None,
            undo_asked: None,
            lines: None,
            loading_lines: false,
            drafts: BTreeMap::new(),
            groups_hidden: true,
            shown: 0,
            double: None,
            editing_lines: false,
            shares: None,
            plan: None,
            measures: None,
            test_anyway: Vec::new(),
            region_pairs: None,
            within_regions: Vec::new(),
            anyway_asked: None,
            test: ImageGroupTest::Automatic,
            engine: EngineChoice::default(),
            draft: None,
            figure: None,
            compare_change: false,
            adjustment: ImageMeasureAdjustment::Holm,
            min_fields: 2,
            min_cells: 100,
            floors: None,
            compare_read: false,
            choose: None,
        }
    }
}

impl CellsGuide {
    /// The review for `finder`, once read.
    pub fn review_for(
        &self,
        finder: CellFinder,
    ) -> Option<&Result<ImagingCellToolsReview, String>> {
        self.review
            .as_ref()
            .filter(|(f, _)| *f == finder)
            .map(|(_, r)| r)
    }

    /// The add-on for `finder` is there.
    pub fn ready(&self, finder: CellFinder) -> bool {
        matches!(self.review_for(finder), Some(Ok(r))
                if r.imaging.tools.plan.state == sandhill_proto::ReadsToolsState::Ready)
    }
}

impl FindDraft {
    pub fn from(settings: &FindCellSettings, signal_of: impl Fn(String) -> Signal<String>) -> Self {
        let num = |v: f64| {
            if v.fract() == 0.0 {
                format!("{v:.0}")
            } else {
                format!("{v}")
            }
        };
        FindDraft {
            finder: settings.finder,
            diameter: signal_of(settings.nucleus_diameter_um.map(num).unwrap_or_default()),
            smallest: signal_of(num(settings.min_nucleus_um2)),
            growth: signal_of(num(settings.growth_um)),
            whole_cells: settings.preparation == CellPreparation::Culture,
            cpu_only: settings.device == sandhill_proto::CellDevice::Cpu,
        }
    }

    /// The settings Apply gives, or why they can't be used.
    pub fn settings(&self, before: &FindCellSettings) -> Result<FindCellSettings, String> {
        let read = |s: &Signal<String>| s.get_untracked().trim().replace(',', ".");
        let diameter = read(&self.diameter);
        let nucleus_diameter_um = if diameter.is_empty() {
            None
        } else {
            match diameter.parse::<f64>() {
                Ok(v) if v > 0.0 && v <= 200.0 => Some(v),
                _ => return Err("Enter a nucleus diameter in µm, or leave it empty.".into()),
            }
        };
        let min_nucleus_um2 = match read(&self.smallest).parse::<f64>() {
            Ok(v) if (0.0..=1_000_000.0).contains(&v) => v,
            _ => return Err("Enter the smallest nucleus in µm².".into()),
        };
        let growth_um = match read(&self.growth).parse::<f64>() {
            Ok(v) if (0.0..=100.0).contains(&v) => v,
            _ => return Err("Enter how far each nucleus grows, in µm.".into()),
        };
        Ok(FindCellSettings {
            dab_rule: None,
            finder: self.finder,
            device: if self.cpu_only {
                sandhill_proto::CellDevice::Cpu
            } else {
                sandhill_proto::CellDevice::Default
            },
            preparation: if self.whole_cells {
                CellPreparation::Culture
            } else {
                before.preparation
            },
            background: before.background.clone(),
            nucleus_diameter_um,
            min_nucleus_um2,
            growth_um,
        })
    }
}

/// The SuperPlots' Options…'s boxes (phase 5).
#[derive(Clone, Debug, PartialEq)]
pub struct FigureWords {
    pub title: Signal<String>,
    pub axis: Signal<String>,
    /// Each group and the name typed for it.
    pub names: Vec<(String, Signal<String>)>,
}

impl FigureWords {
    /// `options` with the words typed: a name left empty keeps the
    /// group's own.
    pub fn with_words(
        &self,
        mut options: sandhill_proto::GroupFigureOptions,
    ) -> sandhill_proto::GroupFigureOptions {
        let typed = |s: &Signal<String>| Some(s.get().trim().to_string()).filter(|t| !t.is_empty());
        options.title = typed(&self.title);
        options.axis_name = typed(&self.axis);
        options.names = self
            .names
            .iter()
            .filter_map(|(g, s)| typed(s).filter(|t| t != g).map(|t| (g.clone(), t)))
            .collect();
        options
    }
}

/// The SuperPlots' Options… while its dialog is open (Q1378): apart from
/// the Guide's state, so a change made in it never draws the page again.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageOptions {
    /// Which opening this is: a picture for an earlier one is dropped.
    pub opened: u64,
    /// The choices, for every SuperPlot.
    pub draft: sandhill_proto::GroupFigureOptions,
    /// The choices the picture shown has, the words typed in: the kept
    /// ones until Preview.
    pub drawn: sandhill_proto::GroupFigureOptions,
    pub words: FigureWords,
    /// The SuperPlot whose Options… was pressed: its name and picture.
    pub label: String,
    pub file: String,
    /// The step's SuperPlots: with one, its title and axis are typed here.
    pub superplots: usize,
    /// Preview's picture of that SuperPlot, read.
    pub preview: Option<String>,
    pub drawing: bool,
    pub note: Option<String>,
}

impl ImageOptions {
    /// What the head says of the drawing (the words read, so it follows
    /// the typing).
    pub fn status(&self) -> &'static str {
        if self.drawing {
            "Drawing…"
        } else if self.words.with_words(self.draft.clone()) != self.drawn {
            crate::quick::view::options_dialog::CHANGED
        } else {
            ""
        }
    }
}
