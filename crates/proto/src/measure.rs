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
/// Sandhill itself).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftOut {
    /// The row's name as the table gives it (or its number). In a table
    /// of several measures, its line in the file, from 1.
    pub row: String,
    pub group: String,
    pub reason: String,
    /// In a table of several measures, the measure (the column).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measure: Option<String>,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<LeftOut>,
    #[serde(default)]
    pub options: GroupFigureOptions,
    /// Typed in Sandhill (`tables/<name>.tsv` in the session): it can be
    /// changed in the grid. A file dropped in is read, not changed.
    #[serde(default)]
    pub typed: bool,
}

impl MeasureFacts {
    /// A table's facts once its group names are known.
    pub fn new(groups: Vec<String>, row_names: bool, typed: bool) -> Self {
        Self {
            several: None,
            two_way: None,
            from_guide: None,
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
            options: GroupFigureOptions::default(),
            typed,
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

/// A Compare Groups result's facts, as `stats.R` returns them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct GroupResult {
    #[serde(default)]
    pub can_test: bool,
    #[serde(default)]
    pub why: String,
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
    /// Two things varied: the two-way ANOVA's lines.
    #[serde(default)]
    pub anova: Vec<AnovaTerm>,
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
