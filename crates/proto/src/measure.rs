//! Tables of measurements by group, for statistics and graphs on bench
//! data in Explore a Table (`docs/design/stats-graphs-plan.md`, phase 1):
//! the facts What we know keeps for one, and the Compare Groups request
//! run by `assets/quick/stats.R` in the session's R.

use serde::{Deserialize, Serialize};

use crate::Known;

/// What one row of a measurements table is (question 1067): always asked,
/// its guess kept as `Suggested` until the person says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OneRowIs {
    /// A separate sample each time: the groups share nothing.
    Sample,
    /// One experiment (or person), with every group in it: matched rows.
    Experiment,
    /// Repeats of one sample (wells, fields): averaged first.
    Repeat,
    /// A well (or field) of an experiment, the rows' names saying which
    /// (phase 2's repeats inside samples): each experiment's wells
    /// averaged, then the experiments compared inside each.
    Well,
}

impl OneRowIs {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sample => "A separate sample each time",
            Self::Experiment => "One experiment, in every group",
            Self::Repeat => "Repeats of one sample",
            Self::Well => "A well; the names say which experiment",
        }
    }
}

/// Which comparisons a test makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompareWith {
    /// Each group with the control (Dunnett's).
    #[default]
    Control,
    /// Every pair (Tukey's).
    #[serde(rename = "every pair")]
    EveryPair,
    /// Chosen pairs, adjusted with Holm's.
    Pairs,
}

/// Differences as measured, or ratios (compared as doublings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompareAs {
    #[default]
    Differences,
    Ratios,
}

/// A test other than the design's default, chosen in Change….
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupTest {
    /// One-way ANOVA (or the block), whatever the design suggests.
    Anova,
    /// Welch's ANOVA, then Dunnett's T3 or Games–Howell.
    WelchAnova,
    /// Kruskal–Wallis, then Dunn's.
    Kruskal,
    /// Friedman's, then the rank sums within each experiment (Q1103).
    Friedman,
    /// Two groups: Student's t-test.
    Student,
    /// Two groups: Mann–Whitney.
    MannWhitney,
    /// Two matched groups: Wilcoxon's signed-rank.
    Wilcoxon,
    /// Every value, with each sample or experiment as a grouping (nlme's
    /// mixed model, Q1148; the Statistics kit).
    Mixed,
}

/// Two things varied (phase 2): what each repeat in a place is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatIs {
    /// A separate culture each time: nothing shared.
    Sample,
    /// One experiment holding every place: a block.
    Experiment,
    /// The same person or culture followed down the rows of its column.
    Subject,
    /// Repeats of one culture: averaged, and nothing to test.
    Repeat,
}

impl RepeatIs {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sample => "A separate culture each time",
            Self::Experiment => "One experiment, with every row and column",
            Self::Subject => "The same subject down its column",
            Self::Repeat => "Repeats of one culture",
        }
    }
}

/// Two things varied: what is compared (Q1151).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Inside {
    /// Inside each row, each column with the control (Dunnett's), then
    /// Holm's across the rows.
    #[default]
    Rows,
    /// Every place with every other (Tukey's).
    Cells,
    /// The columns over every row, without the interplay.
    Main,
}

/// What What we know holds for a table of two things varied.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct TwoWay {
    /// What the rows are (Cell line) and what the columns are (Treatment).
    #[serde(default)]
    pub row_name: String,
    #[serde(default)]
    pub column_name: String,
    /// The rows' names, in the table's order.
    #[serde(default)]
    pub rows: Vec<String>,
    /// Asked always; a guess is `Suggested` until the person says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_is: Option<Known<RepeatIs>>,
    #[serde(default)]
    pub inside: Inside,
}

/// A value left out of the test, with the person's reason (never by
/// Sandhill itself). It is the value at `at`; the names say which it is
/// to a reader.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LeftOut {
    /// The row's name as the table gives it (or its number). In a table
    /// of several measures, its line in the file, from 1.
    pub row: String,
    pub group: String,
    pub reason: String,
    /// In a table of several measures, the measure (the column).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measure: Option<String>,
    /// Where the value is in the table's file. None in what Sandhill
    /// wrote before 26 December 2026: names only, which may fit
    /// several values or none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<CellPlace>,
    /// Set once it left the table with its row or column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gone: Option<Gone>,
}

/// Where a value left out is once its row or column left the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gone {
    /// It isn't there, and there is nothing to say of it; `at` is where it
    /// was.
    Away,
    /// The value at `at` may be it, pasted back: the page asks.
    Back,
}

/// A value's place in its table's file, and what it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CellPlace {
    /// Of the lines that hold anything, from 1 after the header.
    pub line: usize,
    /// From 0, the rows' names. The time's, for a person left out whole.
    pub column: usize,
    /// The value as the file has it: another there means that the file
    /// was changed outside Sandhill.
    #[serde(default)]
    pub text: String,
}

/// A figure's options (Options…, section 4): what is drawn over the
/// dots and how.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupFigureOptions {
    /// `dots`, `bars`, `box` or `violin` (behind the dots).
    #[serde(default = "dots")]
    pub kind: String,
    /// `ci` (the mean's 95% interval, Q1070), `sd` or `sem`.
    #[serde(default = "ci")]
    pub bar: String,
    /// `p`, `stars` or `none` (Q1069).
    #[serde(default = "p")]
    pub marks: String,
    /// `even`, `doubling` or `tenfold`; none: doubling for ratios.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis_name: Option<String>,
    /// In points.
    #[serde(default = "text_size")]
    pub text_size: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The line under the figure saying what the dots, line and bar are.
    #[serde(default = "yes")]
    pub caption: bool,
    /// Join each experiment's dots (matched rows).
    #[serde(default = "yes")]
    pub join: bool,
    /// The groups' colours, by name; none: the project's (NPG).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub colours: std::collections::BTreeMap<String, String>,
    /// `small`, `medium` or `large`.
    #[serde(default = "medium")]
    pub dot_size: String,
    /// The line across each group: `mean` (with the bar above) or
    /// `median` (with the quartiles); none: the median for a rank test,
    /// the mean otherwise (section 4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_at: Option<String>,
    /// Leave out the marks of comparisons at or above 0.05.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub significant_only: bool,
    /// The axis's ends, in the values' units; none: automatic. They crop
    /// the view and never drop a value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis_from: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis_to: Option<f64>,
    /// The groups' order in the figure: `table`, `mean_up` or `mean_down`.
    #[serde(default = "table_order")]
    pub order: String,
    /// Names the figure shows for groups, by the table's name; the table,
    /// the test and the words keep the table's own.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub names: std::collections::BTreeMap<String, String>,
}

fn dots() -> String {
    "dots".into()
}
fn ci() -> String {
    "ci".into()
}
fn p() -> String {
    "p".into()
}
fn text_size() -> f64 {
    13.0
}
fn medium() -> String {
    "medium".into()
}
fn table_order() -> String {
    "table".into()
}
fn yes() -> bool {
    true
}

impl Default for GroupFigureOptions {
    fn default() -> Self {
        Self {
            kind: dots(),
            bar: ci(),
            marks: p(),
            axis: None,
            axis_name: None,
            text_size: text_size(),
            title: None,
            caption: true,
            join: true,
            colours: Default::default(),
            dot_size: medium(),
            line_at: None,
            significant_only: false,
            axis_from: None,
            axis_to: None,
            order: table_order(),
            names: Default::default(),
        }
    }
}

/// A table of several measures (Q1129): one row for each sample, a
/// column naming its group, one naming its experiment (or none), and a
/// column for each measure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SeveralMeasures {
    pub measures: Vec<String>,
    pub group_column: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_column: Option<String>,
}

/// A table opened from a Guide's Compare groups (Explore This Table).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct FromGuide {
    /// The Guide's name as said: "RT-qPCR", "image", "Western blot".
    pub guide: String,
    /// The Guide's project's name and folder.
    pub project: String,
    pub folder: String,
    /// Where in the Guide the groups and the measures were said ("Your
    /// samples", "Targets"), for What we know; empty: not said.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub groups_from: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub measures_from: String,
}

/// What What we know holds for a measurements table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeasureFacts {
    /// Several measures in one table; none for groups side by side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub several: Option<SeveralMeasures>,
    /// Two things varied (phase 2): the rows' and columns' things, and
    /// what each repeat is; none for groups side by side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub two_way: Option<TwoWay>,
    /// Opened by a Guide's Explore This Table (phase 2, Q1150): which Guide,
    /// its project, and where its folder is; the design came from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_guide: Option<FromGuide>,
    /// X and Y (phase 3): where X is and what it is, what each repeat
    /// is, and the curve; none for the other layouts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xy: Option<XyFacts>,
    /// Time to an event (phase 4): what each column is and the event's
    /// value (Q1194).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub survival: Option<SurvivalFacts>,
    /// Counts (phase 4): what each count is (Q1197).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts: Option<CountsFacts>,
    /// A result of this table is in `steps.R` (its first is added even
    /// when it was worked out live, Q1125).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub recorded: bool,
    /// The groups, in the table's order: the columns' names.
    pub groups: Known<Vec<String>>,
    /// The first column names the rows.
    #[serde(default)]
    pub row_names: bool,
    /// Asked always; a guess is `Suggested` until the person says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub one_row_is: Option<Known<OneRowIs>>,
    /// The group the others are compared with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<Known<String>>,
    /// What was measured, and its unit, typed once: they name the axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub values_name: Option<Known<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default)]
    pub compare: CompareWith,
    /// Chosen pairs, as `[a, b]`, when `compare` is `Pairs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pairs: Vec<[String; 2]>,
    /// The chosen pairs' adjustment, picked in Change…: `bonferroni` or
    /// `sidak`; none: Holm's (section 3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correction: Option<String>,
    #[serde(default)]
    pub compare_as: CompareAs,
    /// A test chosen in Change…; none: the design's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test: Option<GroupTest>,
    /// What is left out. One without its place (`at`) was left out by
    /// names that fit no value now, or several: the result counts it, and
    /// the page says so until the person has answered.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<LeftOut>,
    /// The lines of a typed table's file, from 1 after the header, whose
    /// row has no name: the file has the row's number there. None in what
    /// Sandhill wrote before 26 December 2026.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unnamed: Option<Vec<usize>>,
    /// Why the result made before is out of date, in one line: it used
    /// values that are left out, or left out others. It stays as it is
    /// until the person has it worked out again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outdated: Option<String>,
    /// The result of a table of two things varied or of several measures
    /// was made since 27 December 2026: it takes the mean of one
    /// experiment's (or subject's) values in one place. One made before
    /// counted each of them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub averaged: bool,
    /// The result of an X and Y table was made since 27 December 2026: the
    /// p of several comparisons is given after Holm's adjustment. One made
    /// before gave each as if it were the only one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adjusted: bool,
    /// The result of an X and Y table was made since 29 December 2026: a
    /// standard curve that can't tell a low amount from a high one gives no
    /// amounts. One made before gave them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub judged: bool,
    /// The result of an X and Y table was made since 29 December 2026: the
    /// top of a dose curve is its highest end, also where it rises. One made
    /// before could have a rising curve's numbers the wrong way round.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub top_is_highest: bool,
    /// The result of an X and Y table was made since the end of 29 December
    /// 2026: a straight line whose standards change by little more than wells
    /// differ by chance gives no amounts. One made before gave them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lines_judged: bool,
    /// The result of an X and Y table was made since 30 December 2026: a curve
    /// that changes by little more than its values differ by chance, or a decay
    /// that goes up, gives no IC50 and no half-life. One made before gave them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub responses_judged: bool,
    /// The same for a saturating curve, since later on 30 December 2026: one
    /// that hardly changes gives no half-maximal X and no plateau. One made
    /// before gave them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub saturating_judged: bool,
    /// The same for a decay or a rise with one experiment that goes the other
    /// way, since the end of 30 December 2026: it gives no half-life. One made
    /// before counted how fast that one goes as a half-life. And a half-maximal X
    /// beyond the highest X is said to be a guess, which one made before isn't.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub directions_judged: bool,
    /// An older Sandhill gave amounts from these standards, which this one
    /// reads nothing off (29 December 2026), or an IC50, a half-life or a
    /// half-maximal X where this one gives none (30 December 2026): the page
    /// says to look at them again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gave_amounts: bool,
    #[serde(default)]
    pub options: GroupFigureOptions,
    /// Typed in Sandhill (`tables/<name>.tsv` in the session): it can be
    /// changed in the grid. A file dropped in is read, not changed.
    #[serde(default)]
    pub typed: bool,
    /// Groups side by side picked by hand (phase 5, Q1212): no other
    /// layout is read from the table; one shaped for X and Y is read
    /// turned (each row a group), one shaped for time to an event by its
    /// group's column.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub groups_picked: bool,
    /// What the numbers are, for a table that fits counts and groups side
    /// by side (whole numbers, rows named in words): guessed, waiting
    /// until said (Q1212).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numbers: Option<Known<NumbersAre>>,
    /// The request its figure was last drawn by: a figure page draws it
    /// again (phase 5, Q1208).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn: Option<Box<CompareSpec>>,
    /// The other layouts that the table was read as, each with what was
    /// chosen and answered in it, for when it is picked again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layouts: Vec<MeasureFacts>,
}

/// What a table's numbers are, when it could be counts or measurements
/// (Q1212).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumbersAre {
    /// A measurement of each sample (colonies in a well): groups side by
    /// side.
    Measurements,
    /// How many people or samples fell in each box: counts.
    Counts,
}

impl MeasureFacts {
    /// A table's facts once its group names are known.
    pub fn new(groups: Vec<String>, row_names: bool, typed: bool) -> Self {
        Self {
            several: None,
            two_way: None,
            from_guide: None,
            xy: None,
            survival: None,
            counts: None,
            recorded: false,
            groups: Known::found(groups),
            row_names,
            one_row_is: None,
            control: None,
            values_name: None,
            unit: None,
            compare: CompareWith::Control,
            pairs: Vec::new(),
            correction: None,
            compare_as: CompareAs::Differences,
            test: None,
            left_out: Vec::new(),
            unnamed: Some(Vec::new()),
            outdated: None,
            averaged: false,
            adjusted: false,
            judged: false,
            top_is_highest: false,
            lines_judged: false,
            responses_judged: false,
            saturating_judged: false,
            directions_judged: false,
            gave_amounts: false,
            options: GroupFigureOptions::default(),
            typed,
            groups_picked: false,
            numbers: None,
            drawn: None,
            layouts: Vec::new(),
        }
    }
}

/// Where the figure is drawn, and how (in inches at `dpi`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompareFigure {
    pub file: String,
    /// `png`, `pdf` or `svg` (TIFF is drawn as PNG and turned into TIFF by
    /// the daemon).
    pub format: String,
    pub width: f64,
    pub height: f64,
    /// Nobody typed the height: where one row of panels would cut a p-value
    /// or a name of several measures, they stand in two, and the figure is
    /// as high as they need (`GroupResult::drawn_high`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub grows: bool,
    pub dpi: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// `file` as the project names it (`results/figures/…`), which the
    /// result gives back; `file` is the full path once resolved.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub relative: String,
}

/// Compare Groups, as `sandhill_compare$run` in `stats.R` takes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompareSpec {
    /// The table's file (the project's `tables/<name>.tsv`, or a file
    /// read in), relative to the project until resolved.
    pub table: String,
    pub groups: Vec<String>,
    pub row_names: bool,
    pub one_row_is: OneRowIs,
    pub compare: CompareWith,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pairs: Vec<[String; 2]>,
    /// The chosen pairs' adjustment; none: Holm's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correction: Option<String>,
    pub compare_as: CompareAs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test: Option<GroupTest>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<LeftOut>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub values_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default)]
    pub options: GroupFigureOptions,
    /// The folder for `values.tsv` and `comparisons.tsv`
    /// (`results/stats/<table>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figure: Option<CompareFigure>,
    /// Sandhill's version, for the methods.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandhill: Option<String>,
    /// Several measures in one table (Q1129): the columns holding them,
    /// the one naming each row's group and the one naming its experiment
    /// (none: the rows share nothing). Empty for groups side by side.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub measures: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_column: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_column: Option<String>,
    /// Two things varied (phase 2): what each repeat is (its presence
    /// makes the request two-way), what is compared, the rows' order and
    /// the two things' names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_is: Option<RepeatIs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inside: Option<Inside>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_name: Option<String>,
    /// X and Y (phase 3): its presence makes the request a line, a curve
    /// or a standard curve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xy: Option<XySpec>,
    /// Time to an event (phase 4): its presence makes the request
    /// survival curves and their test.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub survival: Option<SurvivalSpec>,
    /// Counts (phase 4): its presence makes the request a test of counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts: Option<CountsSpec>,
    /// A table read another way as groups (phase 5, Q1212): X and Y's
    /// rows each a group, or time to an event's times by their group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_groups: Option<AsGroups>,
}

/// How a table laid out for another kind is read as groups side by side
/// (Q1212).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AsGroups {
    /// X and Y turned: each row a group named by its first cell, each
    /// other column a sample named by its heading.
    Rows,
    /// Time to an event: one time a row (`value`, a column's heading) by
    /// its group's column (`group`); the people still followed when last
    /// seen (`event` not `event_value`) are counted and warned about.
    Times {
        value: String,
        group: String,
        event: String,
        event_value: String,
    },
}

/// The letters over a figure page's panels (Q1210): plain, 8 pt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageLetters {
    #[default]
    Lower,
    Upper,
}

/// A figure page (phase 5, Q1208–Q1211), as `sandhill_page$run` in
/// `stats.R` takes it: the session's figures, each its table's own
/// request, drawn again at their places' sizes on one page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FigurePageSpec {
    pub panels: Vec<PagePanel>,
    /// The page's width: 89, 120 or 183 mm (Nature's), or typed.
    pub width_mm: f64,
    /// 1 to 3.
    pub columns: u8,
    /// Every word on the page, 5 to 7 pt; the letters are 8 pt.
    pub text_pt: f64,
    #[serde(default)]
    pub letters: PageLetters,
    /// Where the page is drawn (`results/figures/…`); its width and
    /// height come from the page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figure: Option<CompareFigure>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandhill: Option<String>,
}

/// A figure page of an Explore session as its card keeps it (phase 5,
/// Q1208): its panels by table, in order, and how the page is set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FigurePage {
    /// "Figure 1".
    pub name: String,
    #[serde(default)]
    pub panels: Vec<PageRef>,
    pub width_mm: f64,
    pub columns: u8,
    pub text_pt: f64,
    #[serde(default)]
    pub letters: PageLetters,
}

impl FigurePage {
    /// A new page: two of Nature's columns, two panels a row, 7 pt.
    pub fn new(name: String) -> Self {
        FigurePage {
            name,
            panels: Vec::new(),
            width_mm: 183.0,
            columns: 2,
            text_pt: 7.0,
            letters: PageLetters::Lower,
        }
    }
}

/// A panel of a kept figure page: the table whose figure it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageRef {
    pub table: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wide: bool,
}

/// One panel of a figure page: its table's request, and whether it takes
/// the page's whole width.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PagePanel {
    pub spec: CompareSpec,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wide: bool,
}

/// What a figure page gives back (`facts`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PageResult {
    #[serde(default)]
    pub can_draw: bool,
    #[serde(default)]
    pub why: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub r_words: String,
    #[serde(default)]
    pub width_mm: f64,
    #[serde(default)]
    pub height_mm: f64,
    /// The lines under the figures, as the figure's legend ("a, …; b, …").
    #[serde(default)]
    pub legend: String,
    #[serde(default)]
    pub methods: String,
    #[serde(default)]
    pub panels: Vec<PageDrawn>,
    #[serde(default)]
    pub checks: Vec<GroupCheck>,
}

/// A panel as the page drew it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PageDrawn {
    #[serde(default)]
    pub letter: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub caption: String,
    #[serde(default)]
    pub height_mm: f64,
}

/// What X is: it decides the curve suggested and the axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XIs {
    /// Tenfold or halving steps: dose and response, a tenfold axis.
    Dose,
    /// Minutes, hours or days from 0: a decay or a rise.
    Time,
    /// Another measure of the same rows: a line and a correlation.
    Measure,
    /// Standards' concentrations, with samples to read off.
    Standard,
}

/// What we know of an X and Y table (phase 3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct XyFacts {
    /// X is the rows' names (the first column) when they are numbers;
    /// else the first column of numbers.
    pub x_in_names: bool,
    /// X's name and unit, from its heading ("Docetaxel (nM)").
    pub x_name: String,
    pub x_unit: String,
    pub x_is: Option<Known<XIs>>,
    pub kind: XyKind,
    /// The series' thing ("Cell line"), the heading over them.
    pub series_name: String,
    /// What each repeat (a column under a series, or a well) is: asked,
    /// always (Q1067).
    pub repeat_is: Option<Known<XyRepeat>>,
    pub curve: Option<Known<CurveModel>>,
    pub fix_bottom: Option<f64>,
    pub fix_top: Option<f64>,
    pub combine: Option<String>,
    pub compare: Option<String>,
    pub correlation: Option<String>,
    /// A standard curve's samples' dilution (1: not diluted).
    pub dilution: Option<f64>,
    /// How much a standard curve's wells weigh: picked in Change…, or found
    /// in a result from before there was a choice, which stays as it was
    /// made. None: [`CurveWeights::Auto`].
    pub weights: Option<Known<CurveWeights>>,
    /// Picked in New Table… or the layout cards: the layout stays X and Y
    /// whatever the table's shape.
    pub picked: bool,
    /// Some rows have no X, and `kind` and `x_in_names` stay as they are
    /// all the same: the table was read so before an X was emptied, or the
    /// person said so in Change….
    pub stays: bool,
}

/// What an X and Y table is asked for (phase 3, Q1173–Q1180).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XyKind {
    /// Dose and response, a decay, a rise or another curve.
    #[default]
    Curve,
    /// Two measures of the same rows: a line and a correlation (Q1176).
    Line,
    /// Standards with an X, samples without one, read off (Q1177).
    Standard,
}

/// The curves the engine fits (`stats.R`'s `sandhill_xy$models`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurveModel {
    Dose4,
    Dose3,
    Dose5,
    LineLog,
    Saturating,
    Decay,
    Rise,
    Line,
    Standard4,
    StandardLine,
}

impl CurveModel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dose4 => "Dose and response, four numbers",
            Self::Dose3 => "Dose and response, three numbers (slope fixed at 1)",
            Self::Dose5 => "Dose and response, five numbers (one side steeper than the other)",
            Self::LineLog => "A straight line on the log of the dose",
            Self::Saturating => "Rises to a plateau (Michaelis–Menten, binding)",
            Self::Decay => "Decay to a plateau",
            Self::Rise => "Rise to a plateau",
            Self::Line => "A straight line",
            Self::Standard4 => "Standard curve, four numbers",
            Self::StandardLine => "Standard curve, a straight line",
        }
    }

    /// Dose and response: an IC50, ends that may not be reached.
    pub fn is_dose(self) -> bool {
        matches!(self, Self::Dose4 | Self::Dose3 | Self::Dose5)
    }
}

/// How much each well weighs in a standard curve of four numbers, where Y is
/// the curve's own (Juanjose, 2026-12-29).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CurveWeights {
    /// By the standards' highest reading: [`Self::Equal`] up to 10, as
    /// absorbance reads; above, [`Self::OverYSquared`], as fluorescence and
    /// luminescence scatter more the higher they read.
    #[default]
    #[serde(rename = "auto")]
    Auto,
    /// The same for all, the only way before.
    #[serde(rename = "equal")]
    Equal,
    #[serde(rename = "1/Y")]
    OverY,
    #[serde(rename = "1/Y2")]
    OverYSquared,
}

impl CurveWeights {
    /// "1/Y²", as said of a curve; none when every well weighs the same.
    pub fn said(self) -> Option<&'static str> {
        match self {
            Self::OverY => Some("1/Y"),
            Self::OverYSquared => Some("1/Y²"),
            Self::Auto | Self::Equal => None,
        }
    }
}

/// What each repeat (a column under a series) is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XyRepeat {
    /// One experiment, with every series in it: fitted each, compared
    /// inside each experiment.
    Experiment,
    /// A separate experiment each time, nothing shared.
    Separate,
    /// Wells of one experiment: averaged at each X, one curve.
    Wells,
}

/// One series (a cell line, a drug) and its repeats' columns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct XySeries {
    pub name: String,
    /// The columns, counted from 0 in the file.
    pub columns: Vec<usize>,
    pub reps: Vec<String>,
}

/// An X and Y request: which column is X, the series, the curve and its
/// choices (Change…), as `stats.R` reads them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct XySpec {
    pub kind: XyKind,
    /// 2 when the series' names sit over their repeats' (as two things
    /// varied writes them).
    #[serde(default = "one_line")]
    pub header_lines: u8,
    pub x_column: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub names_column: Option<usize>,
    pub series: Vec<XySeries>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_is: Option<XyRepeat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<CurveModel>,
    /// Ends fixed in Change… (Q1174); none: fitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix_bottom: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix_top: Option<f64>,
    /// `each` (each experiment, then put together) or `one` (one curve
    /// through every value).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combine: Option<String>,
    /// `ic50` (the default), `all` (the other numbers too, as
    /// differences) or `none`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compare: Option<String>,
    /// A line's correlation: `pearson` (the default) or `spearman`
    /// (Change…, Q1176).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correlation: Option<String>,
    /// A standard curve's samples' dilution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dilution: Option<f64>,
    /// How much a standard curve's wells weigh. None, in a request from
    /// before there was a choice: [`CurveWeights::Equal`], as it was then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weights: Option<CurveWeights>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_unit: Option<String>,
    /// What a row is, for the words ("person", "people").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_word: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows_word: Option<String>,
}

fn one_line() -> u8 {
    1
}

/// A fitted number, put together across the experiments (`xy.params`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct XyParam {
    #[serde(default)]
    pub series: String,
    /// `ic50`, `top`, `bottom`, `slope`, `asym`, `intercept`,
    /// `half_life`, `half`.
    pub parameter: String,
    pub estimate: Option<f64>,
    #[serde(default)]
    pub low: Option<f64>,
    #[serde(default)]
    pub high: Option<f64>,
    #[serde(default)]
    pub fixed: bool,
    /// A dose curve's end that the doses do not reach, so that it is a guess:
    /// `highest` or `lowest`, the doses that it is at (Q1174). Also a saturating
    /// curve's half-maximal X beyond the highest X, and its plateau with it.
    #[serde(default)]
    pub guess: String,
    /// Each experiment's own value, as said ("2.3, 2.9, 1.9").
    #[serde(default)]
    pub each: String,
}

/// A curve compared with the first (`xy.comparisons`, Q1175).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct XyComparison {
    pub parameter: String,
    pub series: String,
    pub against: String,
    /// An IC50's or a half-life's ratio; another number's difference.
    #[serde(default)]
    pub ratio: Option<f64>,
    #[serde(default)]
    pub difference: Option<f64>,
    #[serde(default)]
    pub low: Option<f64>,
    #[serde(default)]
    pub high: Option<f64>,
    #[serde(default)]
    pub p: Option<f64>,
    #[serde(default)]
    pub p_adjusted: Option<f64>,
    #[serde(default)]
    pub paired: bool,
    #[serde(default)]
    pub n: Option<u32>,
}

/// A line and a correlation (`xy.line`, Q1176).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct XyLine {
    pub n: Option<u32>,
    pub slope: Option<f64>,
    pub slope_low: Option<f64>,
    pub slope_high: Option<f64>,
    pub intercept: Option<f64>,
    pub intercept_low: Option<f64>,
    pub intercept_high: Option<f64>,
    pub r_squared: Option<f64>,
    pub r: Option<f64>,
    pub r_low: Option<f64>,
    pub r_high: Option<f64>,
    pub p: Option<f64>,
    pub spearman: Option<f64>,
    pub spearman_p: Option<f64>,
    pub loo_low: Option<f64>,
    pub loo_high: Option<f64>,
}

/// A sample read off a standard curve (`xy.unknowns`, Q1178).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct XyUnknown {
    pub row: String,
    pub mean: Option<f64>,
    #[serde(default)]
    pub cv: Option<f64>,
    /// `inside`, `below` or `above`; `not read off`, all of them, where the
    /// standards can't tell a low amount from a high one.
    pub status: String,
    #[serde(default)]
    pub plate: Option<f64>,
    #[serde(default)]
    pub sample: Option<f64>,
    /// The 95% range of `sample`, where it may be more than 20% off.
    #[serde(default)]
    pub low: Option<f64>,
    #[serde(default)]
    pub high: Option<f64>,
    /// Read off, and no further from the blank than the blank's own scatter.
    #[serde(default)]
    pub like_blank: bool,
}

/// A standard read back from its curve (`xy.standards`, Q1179).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct XyStandard {
    pub row: String,
    pub x: Option<f64>,
    #[serde(default)]
    pub mean: Option<f64>,
    #[serde(default)]
    pub read: Option<f64>,
    #[serde(default)]
    pub percent: Option<f64>,
}

/// A series whose values tell no IC50, half-life or half-maximal X: it has its
/// dots, and no curve (`xy.no_response`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct XyNoResponse {
    pub series: String,
    /// `little change` (little more than its values differ by chance), `wrong
    /// way` (a decay that goes up, a rise or a saturating curve that goes down),
    /// `one wrong way` (some of a decay's or a rise's experiments do) or `no
    /// slowing` (a curve that gets steeper all the way).
    pub why: String,
}

/// What `stats.R` found on an X and Y table (`facts.xy`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct XyResult {
    pub kind: String,
    pub model: Option<CurveModel>,
    /// How much a standard curve's wells weighed, never
    /// [`CurveWeights::Auto`]: what that came to.
    pub weights: Option<CurveWeights>,
    /// A line's correlation as said: `pearson` or `spearman`.
    pub correlation: Option<String>,
    /// A standard curve: the line the standards suggested, and why.
    pub suggested: Option<CurveModel>,
    pub why: Option<String>,
    pub params: Vec<XyParam>,
    pub comparisons: Vec<XyComparison>,
    pub line: Option<XyLine>,
    pub unknowns: Vec<XyUnknown>,
    pub standards: Vec<XyStandard>,
    /// The series whose end the doses do not reach (Q1174).
    pub guesses: Vec<String>,
    /// The series that have no IC50, half-life or half-maximal X for want of a
    /// response, and why.
    pub no_response: Vec<XyNoResponse>,
    /// The series whose dose curve has its top at the highest doses.
    pub rising: Vec<String>,
    pub n: Option<u32>,
    pub dilution: Option<f64>,
    pub lowest: Option<f64>,
    pub highest: Option<f64>,
    /// Why no sample was read off a standard curve, else empty: `too loose`,
    /// `many curves` (its standards don't settle it), `no order` (four wells
    /// that go up and down) or `little change` (a straight line's standards
    /// change by little more than wells differ by chance).
    pub withheld: String,
}

/// How a time-to-an-event table is laid out (Q1195).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurvivalLayout {
    /// One row a person: the time, the event, the group.
    #[default]
    Rows,
    /// Prism's: the time, then a column for each group holding the
    /// event's value (or the other) in the rows of its people.
    Prism,
}

/// The test comparing survival curves (Change…).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurvivalTest {
    #[default]
    Logrank,
    /// Gehan–Breslow–Wilcoxon: the early part weighs more.
    Gehan,
    /// Log-rank inside each pair or block of a column (`strata_column`).
    Stratified,
    /// Log-rank for trend: three groups or more in their order.
    Trend,
}

/// How the hazard ratio is worked out (Q1196).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HazardMethod {
    /// Cox's model, Efron's ties (R's survival).
    #[default]
    Cox,
    /// exp((O − E) / V), as Prism shows it first.
    MantelHaenszel,
}

/// A time-to-an-event request (phase 4, Q1194–Q1196), as `stats.R`'s
/// `sandhill_survival` reads it. Columns count from 0 in the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SurvivalSpec {
    pub layout: SurvivalLayout,
    pub time_column: usize,
    pub event_column: usize,
    /// The event column's value that means it happened (Q1194).
    pub event_value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_column: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub names_column: Option<usize>,
    /// The groups in their order; empty: as they come.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<String>,
    pub test: SurvivalTest,
    pub hazard: HazardMethod,
    /// Three groups or more: `pairs` (all at once, then each pair with
    /// Holm's) or `all` (all at once only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub three: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strata_column: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strata_name: Option<String>,
    /// The words: the time's name and unit ("Weeks", "weeks"), the
    /// event's column name, what happened and what a tick is, each a verb
    /// phrase ("relapsed", "had not yet relapsed"), the events' plural
    /// ("relapses"), a person and people, the groups' column name, and
    /// whether groups are treatments ("People on placebo").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_word: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub without_word: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub events_word: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person_word: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub people_word: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_name: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub on_words: bool,
    /// The figure's Y axis ("Not yet relapsed"), "(%)" added.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y_name: Option<String>,
}

/// What we know of a time-to-an-event table (phase 4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SurvivalFacts {
    pub layout: SurvivalLayout,
    /// The file's columns, from 0: 0 is the rows' names (or the times,
    /// in a table without names), then the grid's columns.
    pub time_column: usize,
    pub event_column: usize,
    pub group_column: Option<usize>,
    pub time_name: String,
    pub time_unit: String,
    pub event_name: String,
    /// The value that means it happened: guessed, waiting until said
    /// (Q1194); `None` until the table is read.
    pub event_value: Option<Known<String>>,
    pub test: SurvivalTest,
    pub hazard: HazardMethod,
    pub three: Option<String>,
    /// Matched by (phase 5, Q1213): the column that says the pair or
    /// block, found in the table or picked (`strata_told`).
    pub strata_column: Option<usize>,
    pub strata_told: bool,
    /// Picked in New Table… or the layout cards.
    pub picked: bool,
}

/// What each count is (Q1197).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CountIs {
    /// A separate person or sample, each counted once.
    Person,
    /// Cells, fields or wells from a few samples: not tested as counts.
    Cells,
}

/// The test across a table of counts (Change…).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CountsTest {
    Fisher,
    Chisq,
    /// Cochran–Armitage, for rows in an order and two columns.
    Trend,
}

/// How a counts table is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CountsLayout {
    /// The counts, the rows' names in the first column.
    #[default]
    Counts,
    /// One row a person, a word in each of two columns: counted here.
    People,
}

/// A counts request (phase 4, Q1197–Q1199), as `stats.R`'s
/// `sandhill_counts` reads it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CountsSpec {
    pub layout: CountsLayout,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_column: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column_column: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub each_is: Option<CountIs>,
    /// The row the other is compared with (the first, or a name like WT).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control: Option<String>,
    /// None: Fisher's for two by two or a box expecting under 5, else
    /// chi-square.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test: Option<CountsTest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub three: Option<String>,
    /// The rows are in an order (stages, doses).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ordered: bool,
    /// The words: the rows' and columns' names ("KRAS", "Cetuximab"),
    /// their plurals ("stages"), a row ("stage"), what was counted
    /// ("organoid lines", "organoid line") and the first column as a verb
    /// ("responded").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rows_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rows_plural: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rows_word: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub columns_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub columns_plural: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count_word: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count_word_one: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
}

/// What we know of a counts table (phase 4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CountsFacts {
    /// What each count is: guessed, waiting until said (Q1197).
    pub each_is: Option<Known<CountIs>>,
    pub control: Option<Known<String>>,
    pub test: Option<CountsTest>,
    pub three: Option<String>,
    pub ordered: bool,
    /// The rows' and columns' names, from the top-left cell and the
    /// table's name ("KRAS", "Cetuximab").
    pub rows_name: String,
    pub columns_name: String,
    /// What was counted, plural and one ("organoid lines").
    pub count_word: String,
    pub count_word_one: String,
    /// Picked in New Table… or the layout cards.
    pub picked: bool,
}

/// One group's curve (`survival.groups`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SurvivalGroup {
    pub group: String,
    pub n: u32,
    pub events: u32,
    pub censored: u32,
    /// None: not reached.
    pub median: Option<f64>,
    pub low: Option<f64>,
    pub high: Option<f64>,
    /// The longest time followed.
    pub last: Option<f64>,
}

/// Two groups compared (`survival.pairs`): the hazard ratio of `group`
/// against `against`, said as 1 or more.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SurvivalPair {
    pub group: String,
    pub against: String,
    pub statistic: Option<f64>,
    pub p: Option<f64>,
    pub p_adjusted: Option<f64>,
    pub hazard_ratio: Option<f64>,
    pub low: Option<f64>,
    pub high: Option<f64>,
    /// Cox's hazard ratio, beside Mantel–Haenszel's when that is shown.
    pub cox: Option<f64>,
}

/// The people still followed at a time (`survival.at_risk`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AtRisk {
    pub group: String,
    pub at: f64,
    pub n: u32,
}

/// Where the longest-followed group has 5 people or fewer left.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SurvivalTail {
    pub group: String,
    pub at: f64,
    pub n: u32,
}

/// What `stats.R` found on a time-to-an-event table (`facts.survival`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SurvivalResult {
    pub groups: Vec<SurvivalGroup>,
    pub pairs: Vec<SurvivalPair>,
    pub at_risk: Vec<AtRisk>,
    pub test: SurvivalTest,
    pub hazard: HazardMethod,
    /// The test across every group.
    pub statistic: Option<f64>,
    pub df: Option<f64>,
    pub p: Option<f64>,
    pub tail: Option<SurvivalTail>,
    /// The pairs whose curves cross, in words.
    pub crossing: Vec<String>,
}

/// One box of a counts table (`counts.rows`), its row's share with
/// Wilson's interval and what it would expect.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CountsCell {
    pub row: String,
    pub column: String,
    pub count: f64,
    pub total: f64,
    pub share: Option<f64>,
    pub low: Option<f64>,
    pub high: Option<f64>,
    pub expected: Option<f64>,
}

/// A two-by-two table's measures (`counts.measures`): `difference`,
/// `risk_ratio` and `odds_ratio` of `of` against `against`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CountsMeasure {
    pub measure: String,
    pub of: String,
    pub against: String,
    pub estimate: Option<f64>,
    pub low: Option<f64>,
    pub high: Option<f64>,
    pub p: Option<f64>,
}

/// Two rows compared (`counts.pairs`), Fisher's with Holm's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CountsPair {
    pub row: String,
    pub against: String,
    pub share: Option<f64>,
    pub share_against: Option<f64>,
    pub p: Option<f64>,
    pub p_adjusted: Option<f64>,
}

/// What `stats.R` found on a counts table (`facts.counts`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CountsResult {
    pub rows: Vec<CountsCell>,
    pub measures: Vec<CountsMeasure>,
    pub pairs: Vec<CountsPair>,
    pub test: Option<CountsTest>,
    pub statistic: Option<f64>,
    pub df: Option<f64>,
    pub p: Option<f64>,
    /// Chi-square's own answer, said beside Fisher's.
    pub chisq: Option<f64>,
    pub chisq_df: Option<f64>,
    pub chisq_p: Option<f64>,
    pub fisher_p: Option<f64>,
    pub simulated: bool,
    pub trend: Option<f64>,
    pub trend_p: Option<f64>,
    pub smallest_expected: Option<f64>,
    pub control: String,
    pub n: f64,
}

/// One line of a two-way ANOVA (`facts.anova`): `interplay`, `columns`,
/// `rows` or `block`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AnovaTerm {
    #[serde(default)]
    pub term: String,
    #[serde(default)]
    pub statistic: Option<f64>,
    #[serde(default)]
    pub df1: Option<f64>,
    #[serde(default)]
    pub df2: Option<f64>,
    #[serde(default)]
    pub p: Option<f64>,
}

/// One comparison of a Compare Groups result (`facts.comparisons`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct GroupComparison {
    pub comparison: String,
    pub group: String,
    pub against: String,
    #[serde(default)]
    pub estimate: Option<f64>,
    #[serde(default)]
    pub ci_low: Option<f64>,
    #[serde(default)]
    pub ci_high: Option<f64>,
    #[serde(default)]
    pub p: Option<f64>,
    #[serde(default)]
    pub p_adjusted: Option<f64>,
    #[serde(default)]
    pub test: String,
    #[serde(default)]
    pub correction: String,
    /// Several measures: the measure, and the p adjusted across every
    /// comparison of every measure (Holm's, or Benjamini and Hochberg's
    /// from ten measures; Q1130).
    #[serde(default)]
    pub measure: Option<String>,
    #[serde(default)]
    pub p_across: Option<f64>,
    /// Two things varied: the row the comparison is inside ("" when it
    /// is over every row).
    #[serde(default)]
    pub row: Option<String>,
    #[serde(default)]
    pub sentence: String,
}

/// A check of a Compare Groups result (`facts.checks`): `warn` or `ok`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct GroupCheck {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub level: String,
    #[serde(default)]
    pub text: String,
}

/// How far apart the groups' spreads are (`facts.spread`, Q1086).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct GroupSpread {
    #[serde(default)]
    pub largest: String,
    #[serde(default)]
    pub smallest: String,
    #[serde(default)]
    pub sd_ratio: f64,
    /// The ratio groups of these sizes pass 1 time in 20 when they truly
    /// vary alike.
    #[serde(default)]
    pub sd_limit: f64,
    #[serde(default)]
    pub alike: bool,
}

/// How a figure as `stats.R` drew it differs from its options, in its words;
/// each is empty where it doesn't.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct FigureAsDrawn {
    /// The text is smaller than its size asks for: how large, and why. And
    /// what the figure is too narrow for even so.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub size: String,
    /// Several measures stand in two rows of panels: what one would be too
    /// narrow for, and how high the figure is where its height grew.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rows: String,
    /// What an axis in steps has no place for: values of 0 or less, and the
    /// lines and bars that would hold them.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub no_place: String,
    /// How many dots, bars and p-values lie below the axis's typed end.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub below: String,
    /// The same above the other end.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub above: String,
}

/// A Compare Groups result's facts, as `stats.R` returns them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct GroupResult {
    #[serde(default)]
    pub can_test: bool,
    #[serde(default)]
    pub why: String,
    /// R's own words for what it could not work out: the whole test (`why`
    /// says so in plain words), or a curve or a ratio (a check does).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub r_words: String,
    /// The test that ran, in words.
    #[serde(default)]
    pub test: String,
    #[serde(default)]
    pub overall: String,
    #[serde(default)]
    pub comparisons: Vec<GroupComparison>,
    #[serde(default)]
    pub checks: Vec<GroupCheck>,
    #[serde(default)]
    pub spread: Option<GroupSpread>,
    #[serde(default)]
    pub methods: String,
    /// R's version and each package's that the result used, by name: nlme
    /// and mvtnorm only where a test of it did.
    #[serde(default, deserialize_with = "named_versions")]
    pub versions: std::collections::BTreeMap<String, String>,
    /// What Options… says of the figure, where it isn't drawn as asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn: Option<FigureAsDrawn>,
    /// How high the figure is, in inches, where it grew (`CompareFigure::grows`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn_high: Option<f64>,
    /// Two things varied: the two-way ANOVA's lines.
    #[serde(default)]
    pub anova: Vec<AnovaTerm>,
    /// X and Y (phase 3): the line, the curves or the standard curve.
    #[serde(default)]
    pub xy: Option<XyResult>,
    /// Time to an event (phase 4).
    #[serde(default)]
    pub survival: Option<SurvivalResult>,
    /// Counts (phase 4).
    #[serde(default)]
    pub counts: Option<CountsResult>,
}

/// R writes an empty list for no versions, an object otherwise.
fn named_versions<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<std::collections::BTreeMap<String, String>, D::Error> {
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::Object(all) => all
            .into_iter()
            .filter_map(|(name, v)| Some((name, v.as_str()?.to_string())))
            .collect(),
        _ => Default::default(),
    })
}

/// The rows a matched table leaves out of the test (Q1102), as `stats.R`
/// returns them (`facts.left_out_blocks`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LeftOutBlock {
    #[serde(default)]
    pub block: String,
    #[serde(default)]
    pub lacks: String,
    /// Several measures: which.
    #[serde(default)]
    pub measure: Option<String>,
}
