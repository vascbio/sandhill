//! Tables of measurements by group in Explore a Table: statistics and
//! graphs, phase 1 (`docs/design/stats-graphs-plan.md`; the drawings
//! `docs/design/ui/stats-graphs/table`, `results`, `choose`,
//! `graph-options`, `new-table` and phase 1's `p1-*`). A table typed or
//! pasted in New Table… lives in the session's `tables/`; What we know
//! holds its design; Compare Groups runs `stats.R` in the session's R,
//! again by itself half a second after a number changes (Q1071).
//!
//! - `grid`: the table as typed, its undo list and its marks;
//! - `moved`: which row and column is which after a paste;
//! - `kept`: what is left out, between the table and What we know;
//! - `guess`: what one row is and the control, guessed and marked;
//! - `named`: what is chosen by a group's name, after the group;
//! - `colours`: which names a figure colours, and its palettes;
//! - `spec`: the card kept in step with the grid, whether Compare Groups
//!   waits, and its request;
//! - `live`: the revisions, so an older result never replaces a newer one;
//! - `words`: every sentence shown;
//! - `view`: the pages, pure functions of plain data and an actions
//!   bundle, and the grid;
//! - `session`: the workbench's side (files, runs, the card).

pub mod colours;
pub mod counts;
pub mod grid;
pub mod guess;
pub mod kept;
pub mod layouts;
pub mod live;
pub mod made_up;
pub mod moved;
pub mod named;
pub mod page;
mod session;
pub mod several;
pub mod spec;
pub mod survival;
pub mod two_way;
pub mod view;
mod whole;
pub mod words;
pub mod written;
pub mod xy;

/// What a typed table's run says while it goes on.
pub fn running_words(facts: &sandhill_proto::MeasureFacts) -> &'static str {
    if facts.xy.is_some() {
        "Fitting…"
    } else if facts.survival.is_some() {
        "Comparing the curves…"
    } else if facts.counts.is_some() {
        "Testing the counts…"
    } else {
        "Comparing the groups…"
    }
}

#[cfg(test)]
mod explored_tests;
#[cfg(test)]
mod gaps_tests;
#[cfg(test)]
mod kept_tests;
#[cfg(test)]
mod layouts_tests;
#[cfg(test)]
mod named_tests;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use nsh_core::prelude::*;
use sandhill_proto::{
    CompareAs, CompareSpec, CompareWith, GroupFigureOptions, GroupResult, GroupTest, LeftOutBlock,
    MeasureFacts, QuickResult,
};
use serde::Deserialize;

use grid::{Grid, Pos};
use live::Live;
use named::Followed;

/// How many groups and empty rows New Table… starts with.
pub const NEW_GROUPS: usize = 3;
pub const NEW_ROWS: usize = 5;
/// The folder typed tables are kept in, inside the session.
pub const TABLES: &str = "tables";
/// How long after the last change the result is worked out again (Q1071).
pub const LIVE_DELAY_MS: u64 = 500;

/// One group as the test saw it (`facts.groups`): how many values, their
/// mean and SD (on the doubling scale when compared as ratios).
#[derive(Debug, Clone, PartialEq, Deserialize, Default)]
pub struct GroupStats {
    #[serde(default)]
    pub group: String,
    #[serde(default, deserialize_with = "count")]
    pub n: usize,
    #[serde(default)]
    pub mean: Option<f64>,
    #[serde(default)]
    pub sd: Option<f64>,
}

fn count<'de, D: serde::Deserializer<'de>>(d: D) -> Result<usize, D::Error> {
    let v = Option::<f64>::deserialize(d)?;
    Ok(v.map_or(0, |v| v.max(0.0) as usize))
}

/// A Compare Groups result as the page shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// The table's revision it was worked out from.
    pub revision: u64,
    /// What was asked.
    pub spec: CompareSpec,
    /// What we know and the table as they were when it was asked: what the
    /// result is said of, whatever has changed since.
    pub read: Arc<(MeasureFacts, Grid)>,
    pub result: GroupResult,
    pub sentence: String,
    pub groups: Vec<GroupStats>,
    pub left_out_blocks: Vec<LeftOutBlock>,
    /// The figure (`results/figures/…png`), when drawn.
    pub figure: Option<String>,
}

impl Outcome {
    /// A reply of `QuickRequest::CompareGroups`.
    pub fn from_reply(
        spec: CompareSpec,
        read: (MeasureFacts, Grid),
        revision: u64,
        reply: &QuickResult,
    ) -> anyhow::Result<Self> {
        let facts = &reply.facts;
        let result: GroupResult = serde_json::from_value(facts.clone())?;
        let groups = serde_json::from_value(facts["groups"].clone()).unwrap_or_default();
        let left_out_blocks =
            serde_json::from_value(facts["left_out_blocks"].clone()).unwrap_or_default();
        Ok(Outcome {
            revision,
            spec,
            read: Arc::new(read),
            sentence: reply.sentence.clone().unwrap_or_default(),
            result,
            groups,
            left_out_blocks,
            figure: reply.figures.first().map(|f| f.file.clone()),
        })
    }

    /// How wide and high the figure is, in inches: as asked, and higher where
    /// it grew to two rows of measures.
    pub fn figure_size(&self) -> Option<(f64, f64)> {
        let f = self.spec.figure.as_ref()?;
        Some((f.width, self.result.drawn_high.unwrap_or(f.height)))
    }

    /// The figure's own shape, where it isn't the usual frame's: wider (a
    /// panel for each of several measures), or two rows of them.
    pub fn figure_shape(&self) -> Option<f32> {
        let (width, height) = self.figure_size()?;
        let ratio = (width / height) as f32;
        (ratio > 1.6 || self.result.drawn_high.is_some()).then_some(ratio)
    }
}

/// Change…'s choices before Use This Test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChooseDraft {
    pub compare: CompareWith,
    pub compare_as: CompareAs,
    pub test: Option<GroupTest>,
    /// The chosen pairs, as `[a, b]`: b compared with a.
    pub pairs: Vec<[String; 2]>,
    /// The chosen pairs' adjustment; none: Holm's.
    pub correction: Option<String>,
    /// Two things varied: what is compared (Q1151).
    pub inside: Option<sandhill_proto::Inside>,
    /// X and Y (phase 3): the curve and its choices.
    pub xy: Option<XyDraft>,
    /// Time to an event (phase 4): the test, the hazard ratio, three
    /// groups or more.
    pub survival: Option<SurvivalDraft>,
    /// Counts (phase 4): the test, three rows or more, the order.
    pub counts: Option<CountsDraft>,
}

/// Change… for time to an event (`p4-survival-choose`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SurvivalDraft {
    pub test: sandhill_proto::SurvivalTest,
    pub hazard: sandhill_proto::HazardMethod,
    /// Three groups or more: all at once only (not then each pair).
    pub all: bool,
}

/// Change… for counts: the test (none: Fisher's or chi-square as the
/// table needs), three rows or more, and whether the rows are in an order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CountsDraft {
    pub test: Option<sandhill_proto::CountsTest>,
    /// Three rows or more: across the table only (not then each pair).
    pub all: bool,
    pub ordered: bool,
}

/// Change… for an X and Y table (`p3-curve-choose`): the curve (none: the
/// one suggested), how the experiments are put together, the ends fixed
/// or fitted (a typed value kept as typed), what is compared, a line's
/// correlation, a standard curve's dilution and weights.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct XyDraft {
    pub curve: Option<sandhill_proto::CurveModel>,
    /// `each` or `one`.
    pub combine: String,
    /// Empty: fitted; else the value the bottom (top) is fixed at.
    pub bottom: String,
    pub top: String,
    /// `ic50`, `all` or `none`.
    pub compare: String,
    /// `pearson` or `spearman`.
    pub correlation: String,
    /// A standard curve's samples' dilution, as typed.
    pub dilution: String,
    /// How much a standard curve's wells weigh.
    pub weights: sandhill_proto::CurveWeights,
}

/// Options… as changed so far, the options before (Cancel), and the
/// options the figure shown was drawn with (Preview's).
#[derive(Debug, Clone, PartialEq)]
pub struct OptionsDraft {
    pub options: GroupFigureOptions,
    pub before: GroupFigureOptions,
    pub drawn: GroupFigureOptions,
}

impl OptionsDraft {
    /// Opened on the options the figure has now.
    pub fn new(now: GroupFigureOptions) -> Self {
        OptionsDraft {
            options: now.clone(),
            before: now.clone(),
            drawn: now,
        }
    }
}

/// Why there is no result.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Failed {
    pub said: String,
    /// R's own words, under the pointer.
    pub r_words: String,
    /// What was asked, when it can't be worked out for these values
    /// (Juanjose, 2026-12-27): Change… opens on it.
    pub asked: Option<Box<CompareSpec>>,
}

impl From<String> for Failed {
    fn from(said: String) -> Self {
        Self {
            said,
            ..Self::default()
        }
    }
}

impl Failed {
    /// What happened, and the rest: what was not calculated, and what one
    /// can do.
    pub fn parts(&self) -> (&str, &str) {
        self.said.split_once(". ").unwrap_or((&self.said, ""))
    }
}

/// What takes the result's place: Change… or Script and Methods…, each
/// in the step's place as the Guides open them. Options… is a dialog over
/// the window (`view::options`, Q1378), its draft in
/// [`MeasureUi::options`].
// One draft for each table shown: Change…'s (X and Y's choices are typed
// text) may be larger than the others without cost.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Panel {
    #[default]
    None,
    Choose(ChooseDraft),
    Methods,
}

/// Which page shows: what the body is built from, so it is built again
/// only when this changes (not as a number is typed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// New table: nothing typed yet.
    New,
    /// Your numbers: what waits, or the first result not back yet.
    Numbers,
    /// Compare groups: the result beside the table.
    Result,
    Choose,
    Methods,
}

/// A typed table's screen state, kept in signals so that typing, moving
/// and results change only what shows them (the grid keeps its text box
/// and the keyboard while a result comes back).
#[derive(Clone, Copy)]
pub struct MeasureUi {
    pub grid: Signal<Grid>,
    /// How far the grid is scrolled, for a page made again.
    pub kept: crate::look::wide::Kept,
    /// What the waiting text box holds: empty until something is typed.
    pub typed: Signal<String>,
    /// Part of a cell is being changed (after a double-click): the arrows
    /// move the caret, not the cell.
    pub part: Signal<bool>,
    /// Made again when the box's text is taken back or kept.
    pub box_made: Signal<u64>,
    /// The box in the picked cell now.
    pub cell_box: ElementRef,
    /// The keyboard is in the grid.
    pub keyboard: Signal<bool>,
    /// A box made next takes the keyboard.
    pub wants_focus: Signal<bool>,
    pub outcome: Signal<Option<Outcome>>,
    /// The figure's picture, as a `data:` URL.
    pub figure: Signal<Option<String>>,
    pub live: Signal<Live>,
    /// A Compare Groups run asked for is out.
    pub running: Signal<bool>,
    pub error: Signal<Option<Failed>>,
    pub panel: Signal<Panel>,
    /// Leave Out… asked for this cell; its reason.
    pub leaving: Signal<Option<Pos>>,
    pub reason: Signal<String>,
    /// What Save to Project wrote, for the footer.
    pub saved: Signal<Option<String>>,
    /// The card's Values form.
    pub values_name: Signal<String>,
    pub unit: Signal<String>,
    /// Options…'s typed fields.
    pub axis_name: Signal<String>,
    pub title: Signal<String>,
    pub text_size: Signal<String>,
    /// The axis's ends as typed; empty: automatic.
    pub axis_from: Signal<String>,
    pub axis_to: Signal<String>,
    /// The grid bar's name is being changed, to what, and why not yet.
    pub renaming: Signal<bool>,
    pub new_name: Signal<String>,
    pub name_problem: Signal<Option<String>>,
    /// Bumped when Options… opens or is reset, so the groups' name fields
    /// are made again from the options.
    pub names_made: Signal<u64>,
    /// Bumped by each change, so that only the last waits out the delay.
    pub settle: Signal<u64>,
    /// An input method is composing in the box (Chinese, Japanese):
    /// the box shows it and the grid's keys wait for it.
    pub composing: Signal<bool>,
    /// The cell pressed while it does: picked once the text composed has
    /// ended in the one before.
    pub pressed: Signal<Option<Pos>>,
    /// The grid as What we know last followed it, and which group is which.
    pub synced: Signal<Followed>,
    /// A table without values as it was in the layouts picked before.
    pub starts: Signal<Vec<(layouts::Layout, Grid)>>,
    /// Options…'s draft while its dialog is open: apart from `panel`, so a
    /// change made in it never draws the page again (Q1378).
    pub options: Signal<Option<OptionsDraft>>,
    /// X and Y's Change…: the value an end is fixed at, and a standard
    /// curve's dilution, as typed.
    pub fix_value: Signal<String>,
    pub dilution: Signal<String>,
}

impl MeasureUi {
    /// A screen state for `grid`, owned by the current owner.
    pub fn new(grid: Grid) -> Self {
        let grid_copy = grid.clone();
        MeasureUi {
            grid: signal(grid),
            kept: crate::look::wide::Kept::default(),
            typed: signal(String::new()),
            part: signal(false),
            box_made: signal(0),
            cell_box: element_ref(),
            keyboard: signal(false),
            wants_focus: signal(false),
            outcome: signal(None),
            figure: signal(None),
            live: signal(Live::default()),
            running: signal(false),
            error: signal(None),
            panel: signal(Panel::None),
            leaving: signal(None),
            reason: signal(String::new()),
            saved: signal(None),
            values_name: signal(String::new()),
            unit: signal(String::new()),
            axis_name: signal(String::new()),
            title: signal(String::new()),
            text_size: signal(String::new()),
            axis_from: signal(String::new()),
            axis_to: signal(String::new()),
            fix_value: signal(String::new()),
            dilution: signal(String::new()),
            names_made: signal(0),
            renaming: signal(false),
            new_name: signal(String::new()),
            name_problem: signal(None),
            settle: signal(0),
            composing: signal(false),
            pressed: signal(None),
            synced: signal(Followed::new(grid_copy)),
            starts: signal(Vec::new()),
            options: signal(None),
        }
    }

    /// The box holds something typed (or part of a cell is open).
    pub fn typing(&self) -> bool {
        self.part.get() || self.composing.get() || self.typed.with(|t| !t.is_empty())
    }

    /// The grid as the result should see it: with what is being typed in
    /// the picked cell, before Return keeps it (Q1071).
    pub fn effective(&self) -> Grid {
        let mut grid = self.grid.get_untracked();
        let (part, typed) = (self.part.get_untracked(), self.typed.get_untracked());
        if part || !typed.is_empty() {
            let at = grid.active;
            grid.set(at, &typed);
        }
        grid
    }

    /// [`Self::effective`], and in `facts` the name half typed, as it will
    /// be once it is kept: its values left out, its colour and its place as
    /// the group compared with.
    pub fn effective_with(&self, facts: &mut sandhill_proto::MeasureFacts) -> Grid {
        let grid = self.effective();
        self.synced.get_untracked().follow_names(facts, &grid);
        grid
    }

    /// Keeps what the box holds in the picked cell: false when nothing
    /// changed. The box empties and waits again.
    pub fn keep(&self) -> bool {
        let (part, typed) = (self.part.get_untracked(), self.typed.get_untracked());
        let mut changed = false;
        if part || !typed.is_empty() {
            self.grid.update(|g| changed = g.enter(&typed));
        }
        self.clear_box();
        changed
    }

    /// Drops what was typed: the cell shows what it held, and the box waits
    /// again.
    pub fn clear_box(&self) {
        if self.part.get_untracked() {
            self.part.set(false);
        }
        if !self.typed.with_untracked(String::is_empty) {
            self.typed.set(String::new());
        }
        self.box_made.update(|n| *n += 1);
    }

    /// The end of the text being typed, in UTF-16 units.
    pub fn text_end(&self) -> u32 {
        self.typed.with_untracked(|t| t.encode_utf16().count()) as u32
    }
}
