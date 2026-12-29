//! Several measures in one table (Q1129, `p1b-measures-table`): one row
//! for each sample, a column of words naming its group, one naming its
//! experiment (or none), and a column of numbers for each measure. Read
//! from a file or pasted; New Table… stays one measure to a table.
//!
//! The grid holds such a table as it is: its first column the rows'
//! names (with their own name over them, `Grid::names_head`), the rest
//! its other columns. This module finds the layout, what the request
//! sends, what waits, and keeps What we know in step.

use std::collections::{BTreeMap, BTreeSet};

use sandhill_proto::{
    CompareAs, CompareFigure, CompareSpec, CompareWith, GroupTest, Known, MeasureFacts, OneRowIs,
    QuickFrom, SeveralMeasures,
};

use sandhill_daemon::quick::paste::{self, Kind};

use super::grid::{Grid, Pos};
use super::guess;
use super::spec::{Waiting, figure_file, stem};
use super::words::{ControlFrom, control_is};

/// Names a column naming the experiment goes by (`p1b-measures-table`'s
/// words: Experiment, Donor or Mouse), compared without case.
const BLOCK_NAMES: [&str; 10] = [
    "experiment",
    "exp",
    "donor",
    "mouse",
    "patient",
    "subject",
    "replicate",
    "batch",
    "day",
    "run",
];

/// Names a column of groups goes by first.
const GROUP_NAMES: [&str; 5] = ["group", "groups", "treatment", "condition", "genotype"];

/// A column of the table: its name and each row's text.
fn columns(grid: &Grid) -> Vec<(String, Vec<String>)> {
    let rows = grid.rows();
    let mut out = vec![(
        grid.names_head.clone(),
        (0..rows).map(|r| grid.names[r].clone()).collect(),
    )];
    for (c, name) in grid.groups.iter().enumerate() {
        out.push((
            name.clone(),
            (0..rows).map(|r| grid.cells[r][c].text.clone()).collect(),
        ));
    }
    out
}

/// What a column's cells hold: numbers (as the paste reader reads them,
/// a marked cell such as "n.d." counting among them) or words.
fn numeric(cells: &[String]) -> bool {
    let filled: Vec<&String> = cells.iter().filter(|c| !c.trim().is_empty()).collect();
    if filled.is_empty() {
        return false;
    }
    // A cell the reader marks ("n.d.", "<0.5") is a number gone wrong.
    let numbers = filled
        .iter()
        .filter(|c| {
            matches!(
                paste::read(c)
                    .rows
                    .first()
                    .and_then(|r| r.first())
                    .map(|c| &c.kind),
                Some(Kind::Number { .. } | Kind::Text { reason: Some(_) })
            )
        })
        .count();
    numbers * 2 >= filled.len()
}

fn named(name: &str, names: &[&str]) -> bool {
    let n = name.trim().to_lowercase();
    names
        .iter()
        .any(|w| n == *w || n.starts_with(&format!("{w} ")))
}

/// The layout of several measures, if `grid` is one: a header over every
/// column, a column of words whose values repeat (the groups, one named
/// Group or Treatment first), maybe one naming the experiment, and the
/// columns of numbers. A table of groups side by side (a column of
/// numbers for each group, the rows named) is never one.
pub fn shape(grid: &Grid) -> Option<SeveralMeasures> {
    let cols = columns(grid);
    let rows = grid.used_rows().len().max(
        (0..grid.rows())
            .filter(|&r| !grid.names[r].trim().is_empty())
            .count(),
    );
    if rows < 3
        || cols.iter().any(|(name, cells)| {
            name.trim().is_empty() && cells.iter().any(|c| !c.trim().is_empty())
        })
    {
        return None;
    }
    let filled = |cells: &[String]| -> Vec<String> {
        cells
            .iter()
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty())
            .collect()
    };
    let words: Vec<&(String, Vec<String>)> = cols
        .iter()
        .filter(|(name, cells)| {
            !name.trim().is_empty() && !filled(cells).is_empty() && !numeric(cells)
        })
        .collect();
    let repeats = |cells: &[String]| {
        let f = filled(cells);
        let mut distinct = f.clone();
        distinct.sort();
        distinct.dedup();
        distinct.len() >= 2 && distinct.len() < f.len()
    };
    let block = cols
        .iter()
        .find(|(name, cells)| named(name, &BLOCK_NAMES) && !filled(cells).is_empty())
        .map(|(n, _)| n.clone());
    let group = words
        .iter()
        .filter(|(name, cells)| Some(name) != block.as_ref() && repeats(cells))
        .max_by_key(|(name, _)| named(name, &GROUP_NAMES))
        .map(|(n, _)| n.clone())?;
    let measures: Vec<String> = cols
        .iter()
        .filter(|(name, cells)| {
            !name.trim().is_empty()
                && *name != group
                && Some(name) != block.as_ref()
                && numeric(cells)
        })
        .map(|(n, _)| n.clone())
        .collect();
    if measures.is_empty() {
        return None;
    }
    Some(SeveralMeasures {
        measures,
        group_column: group,
        block_column: block,
    })
}

/// A column's cells by its name, row by row.
fn column(grid: &Grid, name: &str) -> Vec<String> {
    columns(grid)
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, cells)| cells)
        .unwrap_or_default()
}

/// The grid's column (from 1) a column name is at, or 0 for the rows'
/// names.
pub fn grid_col(grid: &Grid, name: &str) -> Option<usize> {
    if grid.names_head == name {
        return Some(0);
    }
    grid.groups.iter().position(|g| g == name).map(|c| c + 1)
}

/// The columns of words (the group's, the experiment's): shown as words,
/// never marked as cells that aren't numbers.
pub fn label_cols(grid: &Grid, s: &SeveralMeasures) -> Vec<usize> {
    let mut out = Vec::new();
    for name in std::iter::once(&s.group_column).chain(s.block_column.as_ref()) {
        if let Some(c) = grid_col(grid, name).filter(|c| *c > 0) {
            out.push(c);
        }
    }
    out
}

/// The groups, in the order the table first names them.
pub fn groups(grid: &Grid, s: &SeveralMeasures) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for g in column(grid, &s.group_column) {
        let g = g.trim().to_string();
        if !g.is_empty() && !out.contains(&g) {
            out.push(g);
        }
    }
    out
}

/// The experiments, in order.
pub fn blocks(grid: &Grid, s: &SeveralMeasures) -> Vec<String> {
    let Some(b) = &s.block_column else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for v in column(grid, b) {
        let v = v.trim().to_string();
        if !v.is_empty() && !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

/// How many experiments have a value that is not left out.
pub fn blocks_used(grid: &Grid, s: &SeveralMeasures) -> usize {
    let names = s.block_column.as_ref().map(|b| column(grid, b));
    let used = |m: &String| values(grid, s, m).into_iter().map(|(row, _, _)| row);
    let rows = s.measures.iter().flat_map(used);
    let named = rows.filter_map(|row| Some(names.as_ref()?.get(row)?.trim().to_string()));
    named
        .filter(|name| !name.is_empty())
        .collect::<BTreeSet<_>>()
        .len()
}

/// Whether the groups are compared inside each experiment: the one-way
/// ANOVA picked instead takes the rows as separate samples.
pub fn inside(facts: &MeasureFacts) -> bool {
    let one_row = facts.one_row_is.as_ref().and_then(Known::usable);
    one_row == Some(&OneRowIs::Experiment) && facts.test != Some(GroupTest::Anova)
}

/// A group in which one experiment has several values of a measure: the
/// test takes their mean (Juanjose, 2026-12-27, Q1849). Or, `unnamed`, one
/// with several values that have no experiment's name.
pub fn twice(grid: &Grid, s: &SeveralMeasures, unnamed: bool) -> Option<String> {
    let names = column(grid, s.block_column.as_ref()?);
    s.measures.iter().find_map(|m| {
        let mut seen = BTreeSet::new();
        values(grid, s, m).into_iter().find_map(|(row, group, _)| {
            let name = names.get(row).map(|n| n.trim()).unwrap_or_default();
            let again = name.is_empty() == unnamed && !seen.insert((name, group.clone()));
            again.then(|| format!("{group} ({m})"))
        })
    })
}

/// A row's place in words: its experiment and group ("Exp 1, LPS").
pub fn row_words(grid: &Grid, s: &SeveralMeasures, row: usize) -> String {
    let group = column(grid, &s.group_column)
        .get(row)
        .cloned()
        .unwrap_or_default();
    match &s.block_column {
        Some(b) => format!(
            "{}, {group}",
            column(grid, b).get(row).cloned().unwrap_or_default()
        ),
        None => format!("Row {}, {group}", row + 1),
    }
}

/// Each row's group, as the group column has it.
pub(super) fn group_column(grid: &Grid, s: &SeveralMeasures) -> Vec<String> {
    let mut groups = column(grid, &s.group_column);
    groups.resize(grid.rows(), String::new());
    groups
}

/// A measure's numbers, each with its row (from 0) and group, left-out
/// ones not counted.
pub fn values(grid: &Grid, s: &SeveralMeasures, measure: &str) -> Vec<(usize, String, f64)> {
    let Some(c) = grid_col(grid, measure).filter(|c| *c > 0) else {
        return Vec::new();
    };
    let groups = column(grid, &s.group_column);
    (0..grid.rows())
        .filter(|&r| grid.left_out(Pos::new(r + 1, c)).is_none())
        .filter_map(|r| {
            let g = groups.get(r)?.trim().to_string();
            (!g.is_empty())
                .then(|| grid.cells[r][c - 1].number().map(|v| (r, g, v)))
                .flatten()
        })
        .collect()
}

/// The measures in which an experiment lacks a group: each is tested on its
/// own, so a gap in one changes the test of that one.
pub fn gapped(grid: &Grid, s: &SeveralMeasures) -> Vec<String> {
    let groups = groups(grid, s).len();
    let Some(names) = s.block_column.as_ref().map(|b| column(grid, b)) else {
        return Vec::new();
    };
    let lacks = |m: &&String| {
        let mut held: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        for (row, group, _) in values(grid, s, m) {
            let name = names.get(row).map(|n| n.trim()).unwrap_or_default();
            held.entry(name).or_default().insert(group);
        }
        held.values().any(|has| has.len() < groups)
    };
    s.measures.iter().filter(lacks).cloned().collect()
}

/// The empty cells in the measures' columns, and the rows that hold
/// something but not their group's name: no test sees their numbers.
pub fn missing(grid: &Grid, s: &SeveralMeasures) -> (usize, usize) {
    let rows = grid.used_rows();
    let cols = s.measures.iter().filter_map(|m| grid_col(grid, m));
    let empty = |c: usize| {
        rows.iter()
            .filter(move |&&r| grid.cells[r][c - 1].is_empty())
    };
    let cells = cols.filter(|c| *c > 0).map(|c| empty(c).count()).sum();
    let groups = column(grid, &s.group_column);
    let unnamed = rows.iter().filter(|&&r| groups[r].trim().is_empty());
    (cells, unnamed.count())
}

/// Cells in the measures' columns that aren't numbers and aren't left
/// out (Q1101).
pub fn open_marks(grid: &Grid, s: &SeveralMeasures) -> usize {
    grid.marks()
        .iter()
        .filter(|(pos, _, _)| {
            grid.groups
                .get(pos.col - 1)
                .is_some_and(|m| s.measures.contains(m) && grid.left_out(*pos).is_none())
        })
        .count()
}

/// Why Compare Groups can't run yet on a table of several measures.
pub fn waiting(facts: &MeasureFacts, grid: &Grid, s: &SeveralMeasures) -> Option<Waiting> {
    if grid.no_values() {
        return Some(Waiting::Empty);
    }
    let groups = groups(grid, s);
    if groups.len() < 2 {
        return Some(Waiting::OneGroup);
    }
    let marks = open_marks(grid, s);
    if marks > 0 {
        return Some(Waiting::Marks(marks));
    }
    let one_row = facts.one_row_is.as_ref().and_then(Known::usable).copied();
    let Some(one_row) = one_row else {
        return Some(Waiting::OneRow);
    };
    if one_row == OneRowIs::Repeat {
        return Some(Waiting::Repeats(grid.rows()));
    }
    if inside(facts)
        && let Some(place) = twice(grid, s, true)
    {
        return Some(Waiting::NoName("experiment", place));
    }
    for m in &s.measures {
        let v = values(grid, s, m);
        if facts.compare_as == CompareAs::Ratios
            && let Some((r, g, x)) = v.iter().find(|(_, _, x)| *x <= 0.0)
        {
            return Some(Waiting::NotPositive(
                format!(
                    "{} ({m})",
                    row_words(grid, s, *r).split(", ").next().unwrap_or("")
                ),
                g.clone(),
                *x,
            ));
        }
        if let Some(g) = groups
            .iter()
            .find(|g| v.iter().filter(|(_, vg, _)| vg == *g).count() < 2)
        {
            return Some(Waiting::Few(format!("{g} ({m})")));
        }
    }
    super::spec::no_pairs(facts, &groups)
}

/// The request for a table of several measures, once nothing waits.
pub fn compare_spec(
    file: &str,
    facts: &MeasureFacts,
    grid: &Grid,
    s: &SeveralMeasures,
    sandhill: &str,
) -> Option<CompareSpec> {
    if waiting(facts, grid, s).is_some() {
        return None;
    }
    let mut one_row_is = facts.one_row_is.as_ref().and_then(Known::usable).copied()?;
    let groups = groups(grid, s);
    let mut test = facts.test;
    if test == Some(GroupTest::Anova) && one_row_is == OneRowIs::Experiment {
        one_row_is = OneRowIs::Sample;
        test = None;
    }
    let stem = stem(file);
    // A panel for each measure: wider, at most twelve inches.
    let width = (2.6 * s.measures.len() as f64 + 0.6).clamp(5.0, 12.0);
    Some(CompareSpec {
        table: file.to_string(),
        control: (facts.compare == CompareWith::Control)
            .then(|| super::spec::control(facts, &groups))
            .flatten(),
        pairs: super::spec::pairs(facts, &groups),
        groups,
        row_names: false,
        one_row_is,
        compare: facts.compare,
        correction: (facts.compare == CompareWith::Pairs)
            .then(|| facts.correction.clone())
            .flatten(),
        compare_as: facts.compare_as,
        test,
        left_out: super::kept::asked(facts, grid),
        values_name: facts.values_name.as_ref().map(|v| v.value.clone()),
        unit: facts.unit.clone().filter(|u| !u.is_empty()),
        options: facts.options.clone(),
        output: None,
        figure: Some(CompareFigure {
            file: figure_file(&stem),
            format: "png".into(),
            width,
            height: 4.0,
            grows: true,
            dpi: 200,
            label: super::spec::figure_name(file, facts),
            relative: String::new(),
        }),
        sandhill: Some(sandhill.to_string()),
        measures: s.measures.clone(),
        group_column: Some(s.group_column.clone()),
        block_column: s.block_column.clone(),
        repeat_is: None,
        inside: None,
        rows: Vec::new(),
        row_name: None,
        column_name: None,
        xy: None,
        survival: None,
        counts: None,
        as_groups: None,
    })
}

/// Where the control came from, for What we know: "you said", "found in
/// the table: its name", or first in the group column.
pub fn control_from(facts: &MeasureFacts, groups: &[String], s: &SeveralMeasures) -> String {
    match control_is(facts, groups) {
        Some((g, ControlFrom::First)) if guess::says_control(&g) => {
            "found in the table: its name".into()
        }
        Some((_, ControlFrom::First)) => {
            format!("found in the table: first in the column {}", s.group_column)
        }
        _ => super::words::control_from(facts, groups).into(),
    }
}

/// The notes' line about the control.
pub fn control_note(
    facts: &MeasureFacts,
    groups: &[String],
    s: &SeveralMeasures,
) -> Option<String> {
    if !super::spec::needs_control(facts) {
        return super::words::compared_note(facts, groups);
    }
    let (control, from) = control_is(facts, groups)?;
    let why = match from {
        ControlFrom::Told => {
            return Some(format!(
                "{control} is the group the others are compared with: you said so."
            ));
        }
        ControlFrom::First if guess::says_control(&control) => "it is named so".to_string(),
        ControlFrom::Named => "it is named so".to_string(),
        ControlFrom::First => format!("it comes first in the column {}", s.group_column),
        ControlFrom::Before => "the result before compared with it".into(),
    };
    Some(format!(
        "{control} is taken as the group the others are compared with: {why}. Change it in What we know."
    ))
}

/// Whether each experiment holds every group once: what Sandhill's guess
/// that one row is one sample of an experiment rests on.
pub fn complete_blocks(grid: &Grid, s: &SeveralMeasures) -> bool {
    let Some(b) = &s.block_column else {
        return false;
    };
    let groups = groups(grid, s);
    let gs = column(grid, &s.group_column);
    let bs = column(grid, b);
    let blocks = blocks(grid, s);
    !blocks.is_empty()
        && blocks.iter().all(|block| {
            groups.iter().all(|g| {
                (0..grid.rows())
                    .filter(|&r| bs[r].trim() == block && gs[r].trim() == g)
                    .count()
                    == 1
            })
        })
}

/// What we know for a table of several measures, after a change: the
/// groups from the group column, what one row is guessed while it is a
/// guess (one sample of an experiment when a column names each row's and
/// each holds every group once, else separate samples), and the control
/// guessed while the card only found it. True when the facts changed.
pub fn follow(facts: &mut MeasureFacts, grid: &Grid, s: &SeveralMeasures) -> bool {
    let was = facts.clone();
    let groups = groups(grid, s);
    if facts.groups.value != groups {
        facts.groups = Known::found(groups.clone());
    }
    let guessing = facts
        .one_row_is
        .as_ref()
        .is_none_or(|k| k.from == QuickFrom::Suggested);
    if guessing {
        facts.one_row_is = Some(Known {
            value: if complete_blocks(grid, s) {
                OneRowIs::Experiment
            } else {
                OneRowIs::Sample
            },
            from: QuickFrom::Suggested,
        });
    }
    *facts != was
}

#[cfg(test)]
mod tests {
    use super::super::kept;
    use super::*;
    use crate::quick::measure::session::grid_of_cells;

    /// The approved drawing's table (`p1b-measures-table`), made up.
    const CYTOKINES: &str = "Experiment\tGroup\tIL-6\tTNF\tIL-1β
Exp 1\tVehicle\t27.6\t5.2\t5.2
Exp 1\tLPS\t2189.7\t389.5\t199.9
Exp 1\tLPS + Dex\t25.2\t148.4\t150.2
Exp 2\tVehicle\t16.6\t19.4\t3.5
Exp 2\tLPS\t3137.8\t1282.2\t119.5
Exp 2\tLPS + Dex\t28.0\t251.1\t219.0
Exp 3\tVehicle\t36.4\t23.3\t5.2
Exp 3\tLPS\t4188.6\t781.2\t159.6
Exp 3\tLPS + Dex\t45.7\t677.1\t63.0
Exp 4\tVehicle\t20.9\t35.2\t10.5
Exp 4\tLPS\t1951.1\t856.0\t74.0
Exp 4\tLPS + Dex\t23.2\t259.9\t133.0
";

    fn cells(text: &str) -> Vec<Vec<String>> {
        text.lines()
            .map(|l| l.split('\t').map(str::to_string).collect())
            .collect()
    }

    fn cytokines() -> SeveralMeasures {
        SeveralMeasures {
            measures: vec!["IL-6".into(), "TNF".into(), "IL-1β".into()],
            group_column: "Group".into(),
            block_column: Some("Experiment".into()),
        }
    }

    #[test]
    fn a_table_of_several_measures_is_found_read_or_pasted() {
        let read = grid_of_cells(&cells(CYTOKINES));
        assert_eq!(read.names_head, "Experiment");
        assert_eq!(shape(&read), Some(cytokines()));
        // Pasted into New Table…, from its first cell.
        let mut pasted = Grid::new(3, 5);
        pasted.paste(CYTOKINES);
        assert_eq!(pasted.names_head, "Experiment");
        assert_eq!(shape(&pasted), Some(cytokines()));
        // Its file keeps the columns as they are.
        assert!(
            pasted
                .tsv()
                .starts_with("Experiment\tGroup\tIL-6\tTNF\tIL-1β\n")
        );
        // The words' columns are never cells waiting to be numbers.
        let s = cytokines();
        assert_eq!(label_cols(&read, &s), vec![1]);
        assert_eq!(open_marks(&read, &s), 0);
    }

    #[test]
    fn a_copy_to_type_into_keeps_its_columns() {
        // Edit a Copy writes the grid as a tab-separated file and reads it
        // back: the first column's name and the shape must survive.
        let grid = grid_of_cells(&cells(CYTOKINES));
        let copy = Grid::from_tsv(&grid.tsv());
        assert_eq!(copy.names_head, "Experiment");
        assert_eq!(shape(&copy), Some(cytokines()));
        assert_eq!(groups(&copy, &cytokines()), groups(&grid, &cytokines()));
    }

    #[test]
    fn groups_side_by_side_are_never_several_measures() {
        let psa = "\tVehicle\tR1881\tR1881 + Enza
Exp 1\t5.2\t39.0\t12.4
Exp 2\t2.3\t17.8\t5.9
Exp 3\t3.3\t30.3\tn.d.
Exp 4\t3.1\t22.9\t10.0
Exp 5\t4.4\t30.2\t10.1
";
        assert_eq!(shape(&grid_of_cells(&cells(psa))), None);
        let mut typed = Grid::new(3, 5);
        typed.paste(psa);
        assert_eq!(shape(&typed), None);
    }

    #[test]
    fn what_we_know_follows_the_columns_and_guesses_one_row() {
        let grid = grid_of_cells(&cells(CYTOKINES));
        let mut facts = MeasureFacts::new(Vec::new(), true, false);
        let empty = Grid::new(0, 0);
        assert!(super::super::spec::follow(&mut facts, &empty, &grid));
        assert_eq!(facts.groups.value, ["Vehicle", "LPS", "LPS + Dex"]);
        assert_eq!(
            facts.control.as_ref().map(|c| c.value.as_str()),
            Some("Vehicle")
        );
        let one = facts.one_row_is.clone().unwrap();
        assert_eq!(
            (one.value, one.from),
            (OneRowIs::Experiment, QuickFrom::Suggested)
        );
        // Without a column naming the experiment, the rows share nothing.
        let none: String = CYTOKINES
            .lines()
            .map(|l| l.split_once('\t').unwrap().1.to_string() + "\n")
            .collect();
        let grid = grid_of_cells(&cells(&none));
        let found = shape(&grid).unwrap();
        assert_eq!(found.block_column, None);
        let mut facts = MeasureFacts::new(Vec::new(), true, false);
        follow(&mut facts, &grid, &found);
        assert_eq!(facts.one_row_is.unwrap().value, OneRowIs::Sample);
    }

    #[test]
    fn a_cell_that_isnt_a_number_waits_until_left_out_by_its_line_and_measure() {
        let text = CYTOKINES.replacen("\t25.2\t", "\tn.d.\t", 1);
        let mut grid = grid_of_cells(&cells(&text));
        let s = shape(&grid).unwrap();
        let mut facts = MeasureFacts::new(Vec::new(), true, false);
        facts.several = Some(s.clone());
        follow(&mut facts, &grid, &s);
        facts.one_row_is = Some(Known::told(OneRowIs::Experiment));
        assert_eq!(waiting(&facts, &grid, &s), Some(Waiting::Marks(1)));
        let at = grid_col(&grid, "IL-6").unwrap();
        let why = "below the kit's range".to_string();
        assert!(kept::leave_out(&mut facts, &mut grid, Pos::new(3, at), why));
        let left = kept::asked(&facts, &grid)[0].clone();
        assert_eq!(
            (
                left.row.as_str(),
                left.group.as_str(),
                left.measure.as_deref()
            ),
            ("3", "LPS + Dex", Some("IL-6"))
        );
        assert_eq!(left.at.unwrap().line, 3);
        assert_eq!(waiting(&facts, &grid, &s), None);
        let spec = compare_spec("cytokines.csv", &facts, &grid, &s, "0.1.0").unwrap();
        assert_eq!(spec.measures, s.measures);
        assert_eq!(spec.group_column.as_deref(), Some("Group"));
        assert_eq!(spec.block_column.as_deref(), Some("Experiment"));
        assert_eq!(spec.groups, ["Vehicle", "LPS", "LPS + Dex"]);
        assert_eq!(spec.left_out.len(), 1);
        let figure = spec.figure.unwrap();
        assert!(figure.width > 5.0);
        // Nobody typed its height: it may grow to two rows of measures.
        assert!(figure.grows);
    }
}
