//! What What we know and the grid make of a table of measurements: the
//! facts kept in step with the grid, whether Compare Groups can run (and
//! why not), and the request it sends (`CompareSpec`).

use std::borrow::Cow;
use std::collections::BTreeSet;

use sandhill_proto::{
    AsGroups, CompareAs, CompareFigure, CompareSpec, CompareWith, GroupTest, Known, MeasureFacts,
    NumbersAre, OneRowIs, QuickFrom,
};

use super::grid::{Grid, Pos};
use super::named::Followed;
use super::{colours, guess, kept};

/// A table's stem as file names take it: `psa-elisa` for
/// `tables/psa-elisa.tsv`, letters, digits, `-` and `_` only.
pub fn stem(file: &str) -> String {
    let base = file.rsplit('/').next().unwrap_or(file);
    let stem = sandhill_proto::quick_table_stem(base).unwrap_or(base);
    let clean: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let clean = clean.trim_matches('-').to_string();
    if clean.is_empty() {
        "table".into()
    } else {
        clean
    }
}

/// The figure Compare Groups draws for a table: `results/figures/<stem>-by-group.png`.
pub fn figure_file(stem: &str) -> String {
    format!("results/figures/{stem}-by-group.png")
}

/// The figure's name for the table in `file`: several measures take the
/// table's ("Cytokines by group", as drawn in `p1b-measures-results`), or
/// the values' or measures' while it keeps New Table…'s own name
/// ("table-2"); one measure, the values'.
pub fn figure_name(file: &str, facts: &MeasureFacts) -> String {
    // X and Y: "Viability by dose", "Standard curve".
    if facts.xy.is_some() {
        return super::xy::figure_label(facts);
    }
    // Time to an event and counts (phase 4): the request names them.
    if facts.survival.is_some() {
        return super::survival::figure_label(facts, None);
    }
    if let Some(c) = facts.counts.as_ref() {
        return if c.rows_name.is_empty() {
            "Counts".to_string()
        } else {
            format!("Counts by {}", c.rows_name)
        };
    }
    // Two things varied: "Viable cells by cell line and treatment".
    if let Some(t) = &facts.two_way {
        let values = facts
            .values_name
            .as_ref()
            .map_or("Values", |v| v.value.as_str());
        return format!(
            "{values} by {} and {}",
            t.row_name.to_lowercase(),
            t.column_name.to_lowercase()
        );
    }
    if facts.several.is_some() {
        let base = crate::panes::files::names::base_name(file);
        let stem = base.rsplit_once('.').map_or(base, |(stem, _)| stem);
        let own = stem
            .strip_prefix("table-")
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        let mut letters = stem.chars();
        if let (false, Some(first)) = (own, letters.next()) {
            // "relative-expression.tsv": "Relative expression by group".
            return format!(
                "{}{} by group",
                first.to_uppercase(),
                letters.as_str().replace(['-', '_'], " ")
            );
        }
    }
    figure_label(facts)
}

/// The figure's name under it: "PSA in the medium by group".
pub fn figure_label(facts: &MeasureFacts) -> String {
    // Several measures without a name for their values: the measures'.
    let several = facts
        .several
        .as_ref()
        .map(|s| s.measures.join(", "))
        .filter(|_| facts.values_name.is_none());
    format!(
        "{} by group",
        several.as_deref().unwrap_or_else(|| facts
            .values_name
            .as_ref()
            .map_or("Values", |v| v.value.as_str()))
    )
}

/// A group's column (from 0), its name, and its values with their rows
/// (from 0).
pub type GroupValues = (usize, String, Vec<(usize, f64)>);

/// What a table's groups hold, as the test will see them: each named
/// group with anything in it, and its numbers not left out.
#[derive(Debug, Clone, PartialEq)]
pub struct Used {
    pub groups: Vec<GroupValues>,
}

impl Used {
    /// A table picked as groups another way is read as such (Q1212).
    pub fn of(facts: &MeasureFacts, grid: &Grid) -> Used {
        Used::side_by_side(&groups_grid(facts, grid))
    }

    /// Of a grid that has a column for each group, as [`groups_grid`] makes
    /// it: made so once, it could look like another layout again.
    fn side_by_side(grid: &Grid) -> Used {
        let groups = grid
            .named_groups()
            .into_iter()
            .filter(|(c, _)| grid.cells.iter().any(|row| !row[*c].is_empty()))
            .map(|(c, g)| {
                let values = (0..grid.rows())
                    .filter(|&r| grid.left_out(Pos::new(r + 1, c + 1)).is_none())
                    .filter_map(|r| grid.cells[r][c].number().map(|v| (r, v)))
                    .collect();
                (c, g, values)
            })
            .collect();
        Used { groups }
    }

    pub fn names(&self) -> Vec<String> {
        self.groups.iter().map(|(_, g, _)| g.clone()).collect()
    }

    /// Values in all.
    pub fn count(&self) -> usize {
        self.groups.iter().map(|(_, _, v)| v.len()).sum()
    }

    /// The most values in a group.
    pub fn most(&self) -> usize {
        self.groups
            .iter()
            .map(|(_, _, v)| v.len())
            .max()
            .unwrap_or(0)
    }

    /// The rows (from 0) that hold a value of some group but not of every
    /// group, with the groups they lack: an experiment with a gap (Q1102).
    pub fn gaps(&self, grid: &Grid) -> Vec<(usize, Vec<String>)> {
        let mut rows: Vec<usize> = self
            .groups
            .iter()
            .flat_map(|(_, _, v)| v.iter().map(|(r, _)| *r))
            .collect();
        rows.sort_unstable();
        rows.dedup();
        rows.into_iter()
            .filter_map(|r| {
                let lacks: Vec<String> = self
                    .groups
                    .iter()
                    .filter(|(_, _, v)| !v.iter().any(|(row, _)| *row == r))
                    .map(|(_, g, _)| g.clone())
                    .collect();
                (!lacks.is_empty()).then_some((r, lacks))
            })
            .filter(|(r, _)| *r < grid.rows())
            .collect()
    }

    /// Whether an experiment lacks a group: one row, or with `wells` all the
    /// rows of its name together.
    pub fn lacks_one(&self, grid: &Grid, wells: bool) -> bool {
        if !wells {
            return !self.gaps(grid).is_empty();
        }
        let of = |values: &[(usize, f64)]| -> BTreeSet<String> {
            let rows = values.iter().map(|(r, _)| grid.row_name(*r));
            rows.map(|n| n.trim().to_string()).collect()
        };
        let mut held = self.groups.iter().map(|(_, _, v)| of(v));
        let first = held.next().unwrap_or_default();
        held.any(|h| h != first)
    }

    /// The rows with every group: the experiments a matched test uses.
    pub fn complete_rows(&self, grid: &Grid) -> usize {
        let gaps = self.gaps(grid).len();
        let mut rows: Vec<usize> = self
            .groups
            .iter()
            .flat_map(|(_, _, v)| v.iter().map(|(r, _)| *r))
            .collect();
        rows.sort_unstable();
        rows.dedup();
        rows.len() - gaps
    }
}

/// Why Compare Groups waits, in the order they are asked.
#[derive(Debug, Clone, PartialEq)]
pub enum Waiting {
    /// Nothing typed yet.
    Empty,
    /// A file read as it is, with no names over its columns: R would take
    /// its first row of values for them.
    NoHeadings,
    /// A column holds values but has no name over it (from 1).
    Unnamed(usize),
    /// Two groups share a name.
    SameName(String),
    /// Fewer than two groups hold values.
    OneGroup,
    /// Cells that are not numbers and are not left out.
    Marks(usize),
    /// What one row is has not been answered.
    OneRow,
    /// Two things varied: what each repeat is has not been answered.
    EachRepeat,
    /// X and Y, in a table that an older Sandhill wrote: X is the column
    /// named here, or the rows' names (`kept::which_x`).
    WhichX(kept::OrElse),
    /// X and Y: what each repeat (or well) is has not been answered.
    XyRepeat,
    /// X and Y, a line: rows that are repeats of one person can't be
    /// counted once each.
    XyRows,
    /// A standard curve whose columns are separate plates.
    XyPlates,
    /// Each group is one sample measured this many times.
    Repeats(usize),
    /// Two values in this place have no name, so nobody knows whether they
    /// are of one experiment (or subject, as said) and averaged (Q1849).
    NoName(&'static str, String),
    /// Two experiments share a name.
    SameRow(String),
    /// Ratios need every value above zero: this row's value in this group is not.
    NotPositive(String, String, f64),
    /// A group has fewer than two values to test.
    Few(String),
    /// Two things varied: a place without a value, where one of each
    /// experiment (or subject) is enough.
    NoValue(String),
    /// None of the pairs chosen has both its groups in the table.
    NoPairs,
    /// Time to an event: which value of the event column (named) means it
    /// happened has not been said (Q1194).
    EventValue(String),
    /// Time to an event: the event column (named) holds more than two
    /// values.
    EventValues(String),
    /// Time to an event: people who lack a time, whether the event
    /// happened, or a group.
    Lacks(Box<super::survival::Lacks>),
    /// Counts: what each count is has not been said (Q1197).
    EachCount,
    /// Counts: cells, fields or wells from a few samples, not tested as
    /// counts.
    Cells,
    /// Counts: a box (row, column, text) that is not a whole number.
    NotCount(String, String, String),
    /// A table that could be counts or measurements: what its numbers are
    /// has not been said (Q1212).
    Numbers,
}

/// How a table picked as groups side by side is read (Q1212).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// One column for each group, as typed.
    Columns,
    /// Shaped for X and Y: each row a group named by its first cell, each
    /// other column a sample.
    Rows,
    /// Shaped for time to an event: the times by their group's column.
    Times,
}

/// How the table is read as groups: as typed, unless groups side by side
/// was picked on a table shaped for X and Y or time to an event.
pub fn turn(facts: &MeasureFacts, grid: &Grid) -> Turn {
    if !facts.groups_picked {
        return Turn::Columns;
    }
    if super::survival::shape(grid, false).is_some_and(|sh| {
        sh.layout == sandhill_proto::SurvivalLayout::Rows
            && sh.group.is_some()
            && sh.event.is_some()
    }) {
        return Turn::Times;
    }
    match turned(facts, grid) {
        Some(_) => Turn::Rows,
        None => Turn::Columns,
    }
}

/// The table read for X and Y, one series, whose rows are each a group where
/// groups side by side was picked. One whose groups are its rows already stays
/// so when a number gone wrong in X hides what the table is (`xy::as_before`).
pub fn turned(facts: &MeasureFacts, grid: &Grid) -> Option<super::xy::Shape> {
    let by_rows = |shape: &super::xy::Shape| {
        super::xy::data_rows(grid).into_iter().any(|r| {
            let name = super::xy::row_label(grid, shape, r);
            !name.is_empty() && facts.groups.value.contains(&name)
        })
    };
    let before = || super::xy::as_before(grid).filter(by_rows);
    let shape = super::xy::shape(grid, false).or_else(before)?;
    (shape.series.len() == 1).then_some(shape)
}

/// The grid the groups' logic reads (Q1212): the table as typed; turned,
/// each row a group; or each group's times in a column of its own, the
/// people left out aside.
pub fn groups_grid<'a>(facts: &MeasureFacts, grid: &'a Grid) -> Cow<'a, Grid> {
    match turn(facts, grid) {
        Turn::Columns => Cow::Borrowed(grid),
        Turn::Rows => {
            // X in the rows' names or the first column; one series, its
            // repeats the samples.
            let Some(shape) = turned(facts, grid) else {
                return Cow::Borrowed(grid);
            };
            let cols = shape.series[0].cols.clone();
            let rows: Vec<usize> = (0..grid.rows())
                .filter(|&r| !super::xy::row_label(grid, &shape, r).is_empty())
                .collect();
            let mut out = Grid::new(rows.len().max(1), cols.len().max(1));
            out.names_head = String::new();
            out.groups = rows
                .iter()
                .map(|&r| super::xy::row_label(grid, &shape, r))
                .collect();
            out.names = cols
                .iter()
                .map(|&c| grid.groups[c].trim().to_string())
                .collect();
            out.cells = cols
                .iter()
                .map(|&c| rows.iter().map(|&r| grid.cells[r][c].clone()).collect())
                .collect();
            for (i, &c) in cols.iter().enumerate() {
                for (j, &r) in rows.iter().enumerate() {
                    if let Some(why) = grid.left_out(Pos::new(r + 1, c + 1)) {
                        out.leave_out(Pos::new(i + 1, j + 1), why.to_string());
                    }
                }
            }
            Cow::Owned(out)
        }
        Turn::Times => {
            let Some(shape) = super::survival::shape(grid, false) else {
                return Cow::Borrowed(grid);
            };
            let (Some(gcol), tcol) = (shape.group, shape.time) else {
                return Cow::Borrowed(grid);
            };
            let groups = super::survival::groups(grid, &shape);
            let mut columns: Vec<Vec<super::grid::Cell>> = vec![Vec::new(); groups.len()];
            for r in super::survival::data_rows(grid) {
                if grid.row_left_out(r) {
                    continue;
                }
                let g = super::survival::text(grid, gcol, r);
                if let Some(k) = groups.iter().position(|x| *x == g) {
                    columns[k].push(super::grid::Cell {
                        text: super::survival::text(grid, tcol, r),
                        mark: None,
                    });
                }
            }
            let n = columns.iter().map(Vec::len).max().unwrap_or(0).max(1);
            let mut out = Grid::new(groups.len().max(1), n);
            out.names_head = String::new();
            out.groups = groups;
            out.names = vec![String::new(); n];
            out.cells = (0..n)
                .map(|r| {
                    columns
                        .iter()
                        .map(|c| c.get(r).cloned().unwrap_or_default())
                        .collect()
                })
                .collect();
            Cow::Owned(out)
        }
    }
}

/// Whether what the numbers are is asked: a table that fits counts and
/// groups side by side (whole numbers, rows named in words), not yet
/// said, and no layout picked (Q1212).
pub fn numbers_asked(facts: &MeasureFacts, grid: &Grid) -> bool {
    facts
        .numbers
        .as_ref()
        .is_some_and(|k| k.from == QuickFrom::Suggested)
        && !facts.groups_picked
        && facts.counts.as_ref().is_none_or(|c| !c.picked)
        && super::counts::shape(grid, false).is_some()
}

/// Why Compare Groups can't run yet, if it can't.
pub fn waiting(facts: &MeasureFacts, grid: &Grid) -> Option<Waiting> {
    if numbers_asked(facts, grid) {
        return Some(Waiting::Numbers);
    }
    if let Some(or_else) = kept::which_x(facts, grid) {
        return Some(Waiting::WhichX(or_else));
    }
    if !grid.headings_in_file && !grid.no_values() {
        return Some(Waiting::NoHeadings);
    }
    let grid = &*groups_grid(facts, grid);
    if facts.survival.is_some() {
        return super::survival::waiting(facts, grid);
    }
    if facts.counts.is_some() {
        return super::counts::waiting(facts, grid);
    }
    if facts.xy.is_some() {
        return super::xy::waiting(facts, grid);
    }
    if let Some(s) = &facts.several {
        return super::several::waiting(facts, grid, s);
    }
    if facts.two_way.is_some() {
        return super::two_way::waiting(facts, grid);
    }
    if grid.no_values() {
        return Some(Waiting::Empty);
    }
    if let Some(col) = grid.unnamed_group() {
        return Some(Waiting::Unnamed(col));
    }
    if let Some(name) = grid.same_group_name() {
        return Some(Waiting::SameName(name));
    }
    let used = Used::side_by_side(grid);
    if used.groups.len() < 2 {
        return Some(Waiting::OneGroup);
    }
    let marks = open_marks(facts, grid);
    if marks > 0 {
        return Some(Waiting::Marks(marks));
    }
    let one_row = facts.one_row_is.as_ref().and_then(Known::usable).copied();
    let Some(one_row) = one_row else {
        return Some(Waiting::OneRow);
    };
    if one_row == OneRowIs::Repeat {
        return Some(Waiting::Repeats(used.most()));
    }
    // Wells of one experiment only are repeats of one sample.
    if one_row == OneRowIs::Well {
        let mut experiments: Vec<String> = (0..grid.rows())
            .map(|r| grid.row_name(r).trim().to_string())
            .filter(|n| !n.is_empty())
            .collect();
        experiments.sort();
        experiments.dedup();
        if experiments.len() < 2 {
            return Some(Waiting::Repeats(used.most()));
        }
    }
    if one_row == OneRowIs::Experiment
        && let Some(name) = grid.same_row_name()
    {
        return Some(Waiting::SameRow(name));
    }
    if facts.compare_as == CompareAs::Ratios {
        for (_, g, values) in &used.groups {
            if let Some((r, v)) = values.iter().find(|(_, v)| *v <= 0.0) {
                return Some(Waiting::NotPositive(grid.row_name(*r), g.clone(), *v));
            }
        }
    }
    let few = if one_row == OneRowIs::Experiment && used.complete_rows(grid) < 2 {
        used.groups.first().map(|(_, g, _)| g.clone())
    } else {
        used.groups
            .iter()
            .find(|(_, _, v)| v.len() < 2)
            .map(|(_, g, _)| g.clone())
    };
    few.map(Waiting::Few)
        .or_else(|| no_pairs(facts, &used.names()))
}

/// Chosen pairs, and none that can be compared.
pub fn no_pairs(facts: &MeasureFacts, groups: &[String]) -> Option<Waiting> {
    (facts.compare == CompareWith::Pairs && pairs(facts, groups).is_empty())
        .then_some(Waiting::NoPairs)
}

/// Cells holding text that are not left out: each must become a number
/// or be left out with a reason before a test (Q1101).
pub fn open_marks(facts: &MeasureFacts, grid: &Grid) -> usize {
    if facts.survival.is_some() {
        return super::survival::open_marks(grid, facts);
    }
    if facts.counts.is_some() {
        return 0;
    }
    if let Some(x) = &facts.xy {
        return super::xy::read(grid, x).map_or(0, |shape| super::xy::open_marks(grid, &shape));
    }
    if let Some(s) = &facts.several {
        return super::several::open_marks(grid, s);
    }
    if facts.two_way.is_some() {
        return super::two_way::open_marks(grid);
    }
    grid.marks()
        .iter()
        .filter(|(pos, _, _)| {
            let group = &grid.groups[pos.col - 1];
            !group.is_empty() && grid.left_out(*pos).is_none()
        })
        .count()
}

/// The groups' names as the test sees them: the columns' in groups side
/// by side, the group column's values in a table of several measures.
pub fn group_names(facts: &MeasureFacts, grid: &Grid) -> Vec<String> {
    match &facts.several {
        Some(s) => super::several::groups(grid, s),
        None if facts.xy.is_some() || facts.survival.is_some() || facts.counts.is_some() => {
            facts.groups.value.clone()
        }
        None if facts.two_way.is_some() => super::two_way::groups(grid),
        None => Used::of(facts, grid).names(),
    }
}

/// The control the card names, else Sandhill's guess.
pub fn control(facts: &MeasureFacts, groups: &[String]) -> Option<String> {
    let (said, guess) = match &facts.counts {
        Some(c) => (&c.control, super::counts::guess_control(groups)),
        None => (&facts.control, guess::control(groups).map(|(g, _)| g)),
    };
    let said = said.as_ref().map(|c| c.value.clone());
    said.filter(|c| groups.contains(c)).or(guess)
}

/// Whether the result compares with a control.
pub fn needs_control(facts: &MeasureFacts) -> bool {
    let compares = facts.counts.is_some() || facts.compare == CompareWith::Control;
    compares && facts.xy.is_none() && facts.survival.is_none()
}

/// The same with the table's groups known: of counts, only two rows are said
/// one against the other.
pub fn has_control(facts: &MeasureFacts, groups: &[String]) -> bool {
    needs_control(facts) && (facts.counts.is_none() || groups.len() <= 2)
}

/// The control that the person said, when the result needs one and the table
/// has it no more, and the one that takes its place.
pub fn control_gone(facts: &MeasureFacts, groups: &[String]) -> Option<(String, String)> {
    if !has_control(facts, groups) {
        return None;
    }
    let said = match &facts.counts {
        Some(c) => c.control.as_ref(),
        None => facts.control.as_ref(),
    };
    let said = said.filter(|c| c.from == QuickFrom::Told && !groups.contains(&c.value))?;
    Some((said.value.clone(), control(facts, groups)?))
}

/// Whether both groups of a pair are in the table, and are two.
pub fn has_pair(groups: &[String], [a, b]: &[String; 2]) -> bool {
    a != b && groups.contains(a) && groups.contains(b)
}

/// The pairs chosen that the table has a group of no more.
pub fn pairs_gone(facts: &MeasureFacts, groups: &[String]) -> Vec<[String; 2]> {
    if facts.compare != CompareWith::Pairs {
        return Vec::new();
    }
    let gone = |pair: &&[String; 2]| !has_pair(groups, pair);
    facts.pairs.iter().filter(gone).cloned().collect()
}

/// The pairs chosen, each with both its groups in the table.
pub fn pairs(facts: &MeasureFacts, groups: &[String]) -> Vec<[String; 2]> {
    let mut out: Vec<[String; 2]> = Vec::new();
    for pair in &facts.pairs {
        if has_pair(groups, pair) && !out.contains(pair) {
            out.push(pair.clone());
        }
    }
    out
}

/// The request Compare Groups sends for `file` (relative to the session),
/// once nothing waits.
pub fn compare_spec(
    file: &str,
    facts: &MeasureFacts,
    grid: &Grid,
    sandhill: &str,
) -> Option<CompareSpec> {
    let mut spec = spec_of(file, facts, grid, sandhill)?;
    spec.options.colours = colours::shown(facts, grid);
    Some(spec)
}

/// The same for the table's kind. "One-way ANOVA without the experiments"
/// chosen in Change… sends the rows as separate samples.
fn spec_of(file: &str, facts: &MeasureFacts, grid: &Grid, sandhill: &str) -> Option<CompareSpec> {
    if facts.survival.is_some() {
        return super::survival::compare_spec(file, facts, grid, sandhill);
    }
    if facts.counts.is_some() {
        return super::counts::compare_spec(file, facts, grid, sandhill);
    }
    if facts.xy.is_some() {
        return super::xy::compare_spec(file, facts, grid, sandhill);
    }
    if let Some(s) = &facts.several {
        return super::several::compare_spec(file, facts, grid, s, sandhill);
    }
    if facts.two_way.is_some() {
        return super::two_way::compare_spec(file, facts, grid, sandhill);
    }
    if waiting(facts, grid).is_some() {
        return None;
    }
    let mut one_row_is = facts.one_row_is.as_ref().and_then(Known::usable).copied()?;
    // Read another way as groups (Q1212): the engine turns the table, or
    // reads the times by their group's column, as the app does here.
    let how = turn(facts, grid);
    let groups = Used::of(facts, grid).names();
    let as_groups = match how {
        Turn::Columns => None,
        Turn::Rows => Some(AsGroups::Rows),
        Turn::Times => {
            let shape = super::survival::shape(grid, false)?;
            let (event, group) = (shape.event?, shape.group?);
            let name = super::survival::heading(grid, event);
            Some(AsGroups::Times {
                value: super::survival::heading(grid, shape.time),
                group: super::survival::heading(grid, group),
                event_value: super::survival::guess_event(
                    &super::survival::event_values(grid, &shape),
                    &name,
                ),
                event: name,
            })
        }
    };
    let mut test = facts.test;
    if test == Some(GroupTest::Anova) && one_row_is == OneRowIs::Experiment {
        one_row_is = OneRowIs::Sample;
        test = None;
    }
    let left_out = kept::asked(facts, grid)
        .into_iter()
        .filter(|l| groups.contains(&l.group) || how == Turn::Times)
        .collect();
    let stem = stem(file);
    Some(CompareSpec {
        table: file.to_string(),
        control: (facts.compare == CompareWith::Control)
            .then(|| control(facts, &groups))
            .flatten(),
        pairs: pairs(facts, &groups),
        groups,
        row_names: grid.names_in_file,
        one_row_is,
        compare: facts.compare,
        correction: (facts.compare == CompareWith::Pairs)
            .then(|| facts.correction.clone())
            .flatten(),
        compare_as: facts.compare_as,
        test,
        left_out,
        values_name: facts.values_name.as_ref().map(|v| v.value.clone()),
        unit: facts.unit.clone().filter(|u| !u.is_empty()),
        options: facts.options.clone(),
        output: None,
        figure: Some(CompareFigure {
            file: figure_file(&stem),
            format: "png".into(),
            width: 5.0,
            height: 4.0,
            grows: false,
            dpi: 200,
            label: figure_label(facts),
            relative: String::new(),
        }),
        sandhill: Some(sandhill.to_string()),
        measures: Vec::new(),
        group_column: None,
        block_column: None,
        repeat_is: None,
        inside: None,
        rows: Vec::new(),
        row_name: None,
        column_name: None,
        xy: None,
        survival: None,
        counts: None,
        as_groups,
    })
}

/// Keeps What we know in step with the grid after a change (`before` is
/// the grid as it was), once: [`Followed`] keeps it from change to change.
pub fn follow(facts: &mut MeasureFacts, before: &Grid, grid: &Grid) -> bool {
    Followed::new(before.clone()).follow(facts, grid)
}

/// The layout that the table is read as, its groups and what is guessed
/// from it. True when the facts changed.
pub(super) fn follow_layout(facts: &mut MeasureFacts, grid: &Grid) -> bool {
    // Groups side by side picked (Q1212): no other layout is read; a table
    // shaped for X and Y is read turned, one for time to an event by its
    // group's column, each row one person.
    if facts.groups_picked {
        facts.survival = None;
        facts.counts = None;
        facts.xy = None;
        facts.several = None;
        facts.two_way = None;
        let times = turn(facts, grid) == Turn::Times;
        let turned = groups_grid(facts, grid).into_owned();
        follow_groups(facts, &turned);
        if times {
            facts.one_row_is = Some(Known::found(OneRowIs::Sample));
        }
        return true;
    }
    // Time to an event (phase 4): picked, or a time and an event found in
    // the table, before X and Y (whose first column of numbers it shares).
    let picked = facts.survival.as_ref().is_some_and(|s| s.picked);
    // X and Y picked, or read before an X was emptied, stays.
    let is_xy = facts.xy.as_ref().is_some_and(|x| x.picked || x.stays);
    if super::survival::shape(grid, picked).is_some()
        && facts.two_way.is_none()
        && facts.counts.as_ref().is_none_or(|c| !c.picked)
        && !is_xy
    {
        return super::survival::follow(facts, grid);
    }
    if facts.survival.as_ref().is_some_and(|s| !s.picked) {
        facts.survival = None;
    }
    // Counts (phase 4): picked, or rows named in words over whole numbers.
    // Such a table could be measurements by group too, so what its numbers
    // are is asked, the guess read meanwhile (Q1212).
    let picked = facts.counts.as_ref().is_some_and(|c| c.picked);
    let mut measurements = false;
    if super::counts::shape(grid, picked).is_some()
        && facts.two_way.is_none()
        && !is_xy
        && facts.survival.is_none()
    {
        if !picked {
            let told = facts
                .numbers
                .as_ref()
                .is_some_and(|k| k.from == QuickFrom::Told);
            if !told {
                facts.numbers = Some(Known {
                    value: super::counts::guess_numbers(grid),
                    from: QuickFrom::Suggested,
                });
            }
            measurements = facts
                .numbers
                .as_ref()
                .is_some_and(|k| k.value == NumbersAre::Measurements);
        }
        if !measurements {
            return super::counts::follow(facts, grid);
        }
    } else if facts
        .numbers
        .as_ref()
        .is_some_and(|k| k.from == QuickFrom::Suggested)
    {
        facts.numbers = None;
    }
    if measurements {
        facts.counts = None;
    }
    if facts.counts.as_ref().is_some_and(|c| !c.picked) {
        facts.counts = None;
    }
    // A layout picked that the table does not fit yet (an empty grid):
    // it stays picked, and nothing else is read.
    if facts.survival.is_some() || facts.counts.is_some() {
        return false;
    }
    // X and Y (phase 3): picked, or X found in the rows' names (going one
    // way) or a standard curve's samples without an X.
    let found = match &facts.xy {
        Some(x) => super::xy::read(grid, x),
        None => super::xy::shape(grid, false).filter(|_| facts.two_way.is_none()),
    };
    if found.is_some() {
        return super::xy::follow(facts, grid);
    }
    if facts.xy.as_ref().is_some_and(|x| !x.picked) {
        facts.xy = None;
    }
    // Several measures in one table (Q1129): found in the table's shape,
    // read or pasted; such a table follows its own columns.
    if let Some(shape) = super::several::shape(grid) {
        let was = facts.clone();
        if facts.several.as_ref() != Some(&shape) {
            facts.several = Some(shape.clone());
            facts.row_names = true;
        }
        facts.two_way = None;
        super::several::follow(facts, grid, &shape);
        return *facts != was;
    }
    // Two things varied (phase 2): the repeats' names in the first row,
    // each column level's repeats side by side; or picked in New Table….
    if facts.two_way.is_some() || super::two_way::shape(grid) {
        let was = facts.clone();
        facts.several = None;
        super::two_way::follow(facts, grid);
        return *facts != was;
    }
    follow_groups(facts, grid)
}

/// Groups side by side: the groups and what one row is follow the grid.
fn follow_groups(facts: &mut MeasureFacts, grid: &Grid) -> bool {
    let was = facts.clone();
    if facts.several.take().is_some() {
        // No longer that shape: groups side by side again, guessed afresh.
        facts.one_row_is = facts
            .one_row_is
            .take()
            .filter(|k| k.from == QuickFrom::Told);
    }
    let used = Used::side_by_side(grid).names();
    if facts.groups.value != used {
        facts.groups = Known::found(used.clone());
    }
    let guessing = facts
        .one_row_is
        .as_ref()
        .is_none_or(|k| k.from == QuickFrom::Suggested);
    if guessing {
        facts.one_row_is = (!grid.no_values()).then(|| Known {
            value: guess::one_row(&grid.names),
            from: QuickFrom::Suggested,
        });
    }
    *facts != was
}

#[cfg(test)]
mod tests {
    use super::super::grid::{Grid, Pos};
    use super::*;

    const PSA: &str = "\tVehicle\tR1881\tR1881 + Enza\r\n\
Exp 1\t5.2\t39.0\t12.4\r\n\
Exp 2\t2.3\t17.8\t5.9\r\n\
Exp 3\t3.3\t30.3\t9.0\r\n\
Exp 4\t3.1\t22.9\t10.0\r\n\
Exp 5\t4.4\t30.2\t10.1\r\n";

    fn table() -> (MeasureFacts, Grid) {
        let mut grid = Grid::new(3, 5);
        let before = grid.clone();
        grid.paste(PSA);
        let mut facts = MeasureFacts::new(grid.groups.clone(), true, true);
        follow(&mut facts, &before, &grid);
        (facts, grid)
    }

    #[test]
    fn the_card_follows_the_grid_and_waits_for_what_one_row_is() {
        let (mut facts, grid) = table();
        assert_eq!(facts.groups.value, ["Vehicle", "R1881", "R1881 + Enza"]);
        assert_eq!(
            facts.one_row_is,
            Some(Known {
                value: OneRowIs::Experiment,
                from: QuickFrom::Suggested
            })
        );
        assert_eq!(facts.control, Some(Known::found("Vehicle".to_string())));
        assert_eq!(waiting(&facts, &grid), Some(Waiting::OneRow));
        assert!(compare_spec("tables/psa-elisa.tsv", &facts, &grid, "0.1.0").is_none());
        facts.one_row_is = Some(Known::told(OneRowIs::Experiment));
        assert_eq!(waiting(&facts, &grid), None);
    }

    #[test]
    fn the_request_is_built_from_the_card_and_the_grid() {
        let (mut facts, grid) = table();
        facts.one_row_is = Some(Known::told(OneRowIs::Experiment));
        facts.values_name = Some(Known::told("PSA in the medium".into()));
        facts.unit = Some("ng/mL".into());
        let spec = compare_spec("tables/psa-elisa.tsv", &facts, &grid, "0.1.0").unwrap();
        assert_eq!(spec.table, "tables/psa-elisa.tsv");
        assert_eq!(spec.groups, ["Vehicle", "R1881", "R1881 + Enza"]);
        assert_eq!(spec.one_row_is, OneRowIs::Experiment);
        assert_eq!(spec.compare, CompareWith::Control);
        assert_eq!(spec.control.as_deref(), Some("Vehicle"));
        assert_eq!(spec.compare_as, CompareAs::Differences);
        assert_eq!(spec.unit.as_deref(), Some("ng/mL"));
        let figure = spec.figure.unwrap();
        assert_eq!(figure.file, "results/figures/psa-elisa-by-group.png");
        assert_eq!(figure.label, "PSA in the medium by group");
        assert_eq!((figure.width, figure.height, figure.dpi), (5.0, 4.0, 200));
        assert_eq!(spec.sandhill.as_deref(), Some("0.1.0"));
        // One-way ANOVA without the experiments sends the rows as samples.
        facts.test = Some(GroupTest::Anova);
        let spec = compare_spec("tables/psa-elisa.tsv", &facts, &grid, "0.1.0").unwrap();
        assert_eq!((spec.one_row_is, spec.test), (OneRowIs::Sample, None));
        // Every pair names no control.
        facts.test = None;
        facts.compare = CompareWith::EveryPair;
        let spec = compare_spec("tables/psa-elisa.tsv", &facts, &grid, "0.1.0").unwrap();
        assert_eq!(spec.control, None);
    }

    #[test]
    fn marked_cells_wait_until_a_number_or_left_out_with_a_reason() {
        let (mut facts, mut grid) = table();
        facts.one_row_is = Some(Known::told(OneRowIs::Experiment));
        grid.go(Pos::new(3, 3));
        grid.enter("n.d.");
        assert_eq!(waiting(&facts, &grid), Some(Waiting::Marks(1)));
        let why = "below what the kit measures".to_string();
        assert!(kept::leave_out(&mut facts, &mut grid, Pos::new(3, 3), why));
        assert_eq!(waiting(&facts, &grid), None);
        let spec = compare_spec("tables/psa-elisa.tsv", &facts, &grid, "0.1.0").unwrap();
        assert_eq!(spec.left_out.len(), 1);
        let used = Used::of(&facts, &grid);
        assert_eq!(used.groups[2].2.len(), 4);
        // Exp 3 then lacks a group: a gap the matched test leaves out.
        assert_eq!(
            used.gaps(&grid),
            vec![(2, vec!["R1881 + Enza".to_string()])]
        );
        assert_eq!(used.complete_rows(&grid), 4);
    }

    #[test]
    fn repeats_alone_cannot_be_tested() {
        let mut grid = Grid::new(3, 5);
        let before = grid.clone();
        grid.paste(&PSA.replace("Exp ", "Well "));
        let mut facts = MeasureFacts::new(Vec::new(), true, true);
        follow(&mut facts, &before, &grid);
        assert_eq!(facts.one_row_is.as_ref().unwrap().value, OneRowIs::Repeat);
        facts.one_row_is = Some(Known::told(OneRowIs::Repeat));
        assert_eq!(waiting(&facts, &grid), Some(Waiting::Repeats(5)));
    }

    #[test]
    fn other_reasons_to_wait() {
        let (mut facts, mut grid) = table();
        facts.one_row_is = Some(Known::told(OneRowIs::Sample));
        assert_eq!(waiting(&facts, &Grid::new(3, 5)), Some(Waiting::Empty));
        let mut one = grid.clone();
        one.set(Pos::new(0, 2), "Vehicle");
        assert_eq!(
            waiting(&facts, &one),
            Some(Waiting::SameName("Vehicle".into()))
        );
        let mut unnamed = grid.clone();
        unnamed.set(Pos::new(0, 3), "");
        assert_eq!(waiting(&facts, &unnamed), Some(Waiting::Unnamed(3)));
        facts.compare_as = CompareAs::Ratios;
        grid.go(Pos::new(1, 1));
        grid.enter("0");
        assert_eq!(
            waiting(&facts, &grid),
            Some(Waiting::NotPositive("Exp 1".into(), "Vehicle".into(), 0.0))
        );
        facts.compare_as = CompareAs::Differences;
        let mut few = Grid::new(2, 3);
        few.paste("1\t2\r\n3\t\r\n");
        assert_eq!(waiting(&facts, &few), Some(Waiting::Few("Group 2".into())));
        let mut dup = grid.clone();
        dup.set(Pos::new(2, 0), "Exp 1");
        facts.one_row_is = Some(Known::told(OneRowIs::Experiment));
        assert_eq!(
            waiting(&facts, &dup),
            Some(Waiting::SameRow("Exp 1".into()))
        );
    }

    #[test]
    fn a_renamed_group_takes_its_control_left_out_values_and_colours_along() {
        let (mut facts, mut grid) = table();
        facts.control = Some(Known::told("Vehicle".into()));
        kept::leave_out(&mut facts, &mut grid, Pos::new(2, 1), "a spill".into());
        facts
            .options
            .colours
            .insert("Vehicle".into(), "#E64B35".into());
        let mut renamed = grid.clone();
        renamed.set(Pos::new(0, 1), "DMSO");
        renamed.set(Pos::new(2, 0), "Exp 2b");
        assert!(follow(&mut facts, &grid, &renamed));
        assert_eq!(facts.control.as_ref().unwrap().value, "DMSO");
        assert_eq!(facts.left_out[0].group, "DMSO");
        assert_eq!(facts.left_out[0].row, "Exp 2b");
        assert!(facts.options.colours.contains_key("DMSO"));
        assert_eq!(facts.groups.value[0], "DMSO");
        // A guess already made is no change.
        let again = renamed.clone();
        assert!(!follow(&mut facts, &renamed, &again));
    }

    #[test]
    fn a_stem_is_safe_for_a_figure_file() {
        assert_eq!(stem("tables/psa-elisa.tsv"), "psa-elisa");
        assert_eq!(stem("tables/table-1.tsv"), "table-1");
        assert_eq!(stem("PSA ELISA (day 3).xlsx"), "PSA-ELISA--day-3");
        assert_eq!(
            figure_file("table-1"),
            "results/figures/table-1-by-group.png"
        );
    }
}
