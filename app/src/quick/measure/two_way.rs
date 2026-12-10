//! Two things varied (phase 2, `p2-two-way-table`): a row for each level
//! of one thing (the cell line), a column for each level of the other
//! (the treatment) with its repeats side by side.
//!
//! The grid holds it as the file is written: over each column the
//! column's thing (`Vehicle`, written over every repeat or only the first,
//! as a merged cell pastes), the top-left cell naming the columns' thing
//! (`Treatment`); its first row the repeats' names (`Exp 1`, `Exp 2`…),
//! that row's name the rows' thing (`Cell line`); every other row a level
//! of the rows' thing. This module finds the layout, what the request
//! sends, what waits, and keeps What we know in step.

use sandhill_proto::{
    CompareAs, CompareFigure, CompareSpec, CompareWith, Inside, Known, LeftOut, MeasureFacts,
    OneRowIs, QuickFrom, RepeatIs, TwoWay,
};

use super::grid::{Grid, Pos};
use super::guess;
use super::spec::{Waiting, figure_file, stem};

/// Each column's thing and repeat, a name over only the first of its
/// repeats carrying on to the next columns.
pub fn columns(grid: &Grid) -> Vec<(String, String)> {
    let mut last = String::new();
    grid.groups
        .iter()
        .enumerate()
        .map(|(c, name)| {
            let name = name.trim();
            // A blank over a pasted merged cell becomes the grid's own
            // "Group N" (N its place): that carries on too.
            let placeholder = name == format!("Group {}", c + 1) && !last.is_empty();
            if !name.is_empty() && !placeholder {
                last = name.to_string();
            }
            let repeat = grid
                .cells
                .first()
                .and_then(|row| row.get(c))
                .map(|cell| cell.text.trim().to_string())
                .unwrap_or_default();
            (last.clone(), repeat)
        })
        .collect()
}

/// The columns' levels, each once, in order.
pub fn groups(grid: &Grid) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (g, _) in columns(grid) {
        if !g.is_empty() && !out.contains(&g) {
            out.push(g);
        }
    }
    out
}

/// The rows' levels: every named row after the repeats' names.
pub fn rows(grid: &Grid) -> Vec<String> {
    (1..grid.rows())
        .map(|r| grid.names[r].trim().to_string())
        .filter(|n| !n.is_empty())
        .collect()
}

/// The repeats' names, each once, in order.
pub fn repeats(grid: &Grid) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, rep) in columns(grid) {
        if !rep.is_empty() && !out.contains(&rep) {
            out.push(rep);
        }
    }
    out
}

/// Whether the table has the layout: a first row of words (the repeats'
/// names) over rows of numbers, and fewer column levels than columns
/// (each level's repeats side by side).
pub fn shape(grid: &Grid) -> bool {
    if grid.rows() < 2 || grid.cols() < 2 {
        return false;
    }
    let first = &grid.cells[0];
    let words = first
        .iter()
        .filter(|c| !c.text.trim().is_empty())
        .collect::<Vec<_>>();
    if words.len() < 2 || words.iter().any(|c| c.number().is_some()) {
        return false;
    }
    let numbers = (1..grid.rows()).any(|r| grid.cells[r].iter().any(|c| c.number().is_some()));
    numbers && groups(grid).len() >= 2 && groups(grid).len() < grid.cols()
}

/// A place's key in a left-out value: `group · repeat`.
pub fn place(group: &str, repeat: &str) -> String {
    format!("{group} · {repeat}")
}

/// The left-out entry for a cell, if any.
pub fn left_out<'a>(facts: &'a MeasureFacts, grid: &Grid, pos: Pos) -> Option<&'a LeftOut> {
    let (g, rep) = columns(grid).get(pos.col.checked_sub(1)?)?.clone();
    let row = grid.names.get(pos.row.checked_sub(1)?)?.trim().to_string();
    let key = place(&g, &rep);
    facts
        .left_out
        .iter()
        .find(|l| l.row == row && l.group == key)
}

/// The left-out entry Leave Out… makes for a cell of the numbers.
pub fn leave_out_at(grid: &Grid, pos: Pos, reason: String) -> Option<LeftOut> {
    if pos.row < 2 || pos.col == 0 {
        return None;
    }
    let (g, rep) = columns(grid).get(pos.col - 1)?.clone();
    Some(LeftOut {
        row: grid.names.get(pos.row - 1)?.trim().to_string(),
        group: place(&g, &rep),
        reason,
        measure: None,
    })
}

/// Each value the test reads: (row's level, column's level, repeat, value).
pub fn values(grid: &Grid, facts: &MeasureFacts) -> Vec<(String, String, String, f64)> {
    let cols = columns(grid);
    let mut out = Vec::new();
    for r in 1..grid.rows() {
        let row = grid.names[r].trim().to_string();
        if row.is_empty() {
            continue;
        }
        for (c, (g, rep)) in cols.iter().enumerate() {
            if g.is_empty() || left_out(facts, grid, Pos::new(r + 1, c + 1)).is_some() {
                continue;
            }
            if let Some(v) = grid.cells[r][c].number() {
                out.push((row.clone(), g.clone(), rep.clone(), v));
            }
        }
    }
    out
}

/// Cells among the numbers that aren't numbers and aren't left out.
pub fn open_marks(grid: &Grid, facts: &MeasureFacts) -> usize {
    grid.marks()
        .iter()
        .filter(|(pos, _, _)| pos.row >= 2 && left_out(facts, grid, *pos).is_none())
        .count()
}

/// The answer to what each repeat is, when given (or a guess).
pub fn repeat_is(facts: &MeasureFacts) -> Option<RepeatIs> {
    facts
        .two_way
        .as_ref()?
        .repeat_is
        .as_ref()
        .and_then(Known::usable)
        .copied()
}

/// Why Compare Groups can't run yet on a table of two things varied.
pub fn waiting(facts: &MeasureFacts, grid: &Grid) -> Option<Waiting> {
    let v = values(grid, facts);
    if v.is_empty() {
        return Some(Waiting::Empty);
    }
    let gs = groups(grid);
    if gs.len() < 2 {
        return Some(Waiting::OneGroup);
    }
    let marks = open_marks(grid, facts);
    if marks > 0 {
        return Some(Waiting::Marks(marks));
    }
    let Some(each) = repeat_is(facts) else {
        return Some(Waiting::EachRepeat);
    };
    if each == RepeatIs::Repeat {
        return Some(Waiting::Repeats(repeats(grid).len()));
    }
    if facts.compare_as == CompareAs::Ratios
        && let Some((r, g, rep, x)) = v.iter().find(|(_, _, _, x)| *x <= 0.0)
    {
        return Some(Waiting::NotPositive(r.clone(), place(g, rep), *x));
    }
    let need = if each == RepeatIs::Sample { 2 } else { 1 };
    for row in rows(grid) {
        for g in &gs {
            if v.iter()
                .filter(|(r, vg, _, _)| *r == row && vg == g)
                .count()
                < need
            {
                return Some(Waiting::Few(format!("{row} · {g}")));
            }
        }
    }
    None
}

/// The request for a table of two things varied, once nothing waits.
pub fn compare_spec(
    file: &str,
    facts: &MeasureFacts,
    grid: &Grid,
    sandhill: &str,
) -> Option<CompareSpec> {
    if waiting(facts, grid).is_some() {
        return None;
    }
    let t = facts.two_way.as_ref()?;
    let groups = groups(grid);
    let stem = stem(file);
    Some(CompareSpec {
        table: file.to_string(),
        control: (facts.compare == CompareWith::Control)
            .then(|| super::spec::control(facts, &groups))
            .flatten(),
        groups,
        row_names: true,
        one_row_is: OneRowIs::Sample,
        compare: facts.compare,
        pairs: facts.pairs.clone(),
        correction: (facts.compare == CompareWith::Pairs)
            .then(|| facts.correction.clone())
            .flatten(),
        compare_as: facts.compare_as,
        test: None,
        left_out: facts.left_out.clone(),
        values_name: facts.values_name.as_ref().map(|v| v.value.clone()),
        unit: facts.unit.clone().filter(|u| !u.is_empty()),
        options: facts.options.clone(),
        output: None,
        figure: Some(CompareFigure {
            file: figure_file(&stem),
            format: "png".into(),
            width: 6.4,
            height: 3.6,
            dpi: 200,
            label: super::spec::figure_name(file, facts),
            relative: String::new(),
        }),
        sandhill: Some(sandhill.to_string()),
        measures: Vec::new(),
        group_column: None,
        block_column: None,
        repeat_is: repeat_is(facts),
        inside: Some(t.inside),
        rows: rows(grid),
        row_name: Some(t.row_name.clone()),
        column_name: Some(t.column_name.clone()),
        xy: None,
        survival: None,
        counts: None,
        as_groups: None,
    })
}

/// What each repeat is, guessed: one experiment holding every place when
/// the same repeats' names (Exp 1…) stand under every column level and
/// name experiments; the same subject down its column when each column
/// level has repeats of its own named as people; else separate cultures.
pub fn guess_repeat(grid: &Grid) -> RepeatIs {
    let cols = columns(grid);
    let gs = groups(grid);
    let reps_of = |g: &str| -> Vec<String> {
        cols.iter()
            .filter(|(cg, _)| cg == g)
            .map(|(_, r)| r.clone())
            .collect()
    };
    let first = gs.first().map(|g| reps_of(g)).unwrap_or_default();
    let named = |names: &[String]| guess::one_row(names) == OneRowIs::Experiment;
    if !first.is_empty() && gs.iter().all(|g| reps_of(g) == first) && named(&first) {
        RepeatIs::Experiment
    } else if gs.len() > 1 && named(&repeats(grid)) && {
        let all = repeats(grid);
        all.len() == cols.len()
    } {
        RepeatIs::Subject
    } else {
        RepeatIs::Sample
    }
}

/// What we know for a table of two things varied, after a change. True
/// when the facts changed.
pub fn follow(facts: &mut MeasureFacts, grid: &Grid) -> bool {
    let was = facts.clone();
    let gs = groups(grid);
    if facts.groups.value != gs {
        facts.groups = Known::found(gs.clone());
    }
    let mut t = facts.two_way.clone().unwrap_or_default();
    let row_name = grid
        .names
        .first()
        .map(|n| n.trim().to_string())
        .unwrap_or_default();
    t.row_name = if row_name.is_empty() {
        "Rows".into()
    } else {
        row_name
    };
    let column_name = grid.names_head.trim().to_string();
    t.column_name = if column_name.is_empty() {
        "Columns".into()
    } else {
        column_name
    };
    t.rows = rows(grid);
    if t.repeat_is
        .as_ref()
        .is_none_or(|k| k.from == QuickFrom::Suggested)
    {
        t.repeat_is = Some(Known {
            value: guess_repeat(grid),
            from: QuickFrom::Suggested,
        });
    }
    facts.two_way = Some(t);
    facts.row_names = true;
    let told = facts
        .control
        .as_ref()
        .is_some_and(|c| c.from == QuickFrom::Told && gs.contains(&c.value));
    if !told {
        facts.control = guess::control(&gs).map(|(g, _)| Known::found(g));
    }
    *facts != was
}

/// What each repeat is, said for What we know and the question.
pub fn repeat_words(answer: RepeatIs, t: &TwoWay, grid: &Grid) -> (&'static str, String) {
    let reps = repeats(grid);
    let values = values(grid, &MeasureFacts::new(Vec::new(), true, true)).len();
    match answer {
        RepeatIs::Sample => (
            "A separate culture each time, nothing shared",
            format!("The {values} values share nothing: each repeat is its own culture."),
        ),
        RepeatIs::Experiment => (
            "One experiment, with every row and column in it",
            format!(
                "{} say which: the test compares inside each of the {} experiments (a block), so a good day and a bad day do not count as noise.",
                super::words::span(&reps),
                reps.len()
            ),
        ),
        RepeatIs::Subject => (
            "The same person or culture in every row of its column",
            format!(
                "Each repeat follows one subject down the {}: compared inside each subject, a mixed model with the subject as a grouping.",
                super::words::lower_plural(&t.row_name)
            ),
        ),
        RepeatIs::Repeat => (
            "Repeats of one culture",
            "Wells of the same culture: averaged first, and one culture in each place cannot be tested.".into(),
        ),
    }
}

/// What is compared, said for Change….
pub fn inside_words(inside: Inside, t: &TwoWay, control: &str) -> String {
    let row = t.row_name.to_lowercase();
    match inside {
        Inside::Rows => format!(
            "Each {} with {control} inside each {row}",
            t.column_name.to_lowercase()
        ),
        Inside::Cells => "Every place with every other".into(),
        Inside::Main => format!(
            "The {} over every {row}",
            super::words::lower_plural(&t.column_name)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick::measure::session::grid_of_cells;

    /// The approved drawing's table (`p2-two-way-table`), made up.
    pub const VIABLE: &str = "Treatment\tVehicle\tVehicle\tVehicle\tR1881\tR1881\tR1881\tR1881 + Enza\tR1881 + Enza\tR1881 + Enza
Cell line\tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3
LNCaP\t52.2\t56.4\t36.8\t98.1\t127.1\t82.1\t61.4\t73.2\t39.5
PC-3\t197.7\t265.6\t164.7\t182.9\t270.2\t144.7\t166.7\t248.6\t147.4";

    fn grid(text: &str) -> Grid {
        let rows: Vec<Vec<String>> = text
            .lines()
            .map(|l| l.split('\t').map(str::to_string).collect())
            .collect();
        grid_of_cells(&rows)
    }

    #[test]
    fn the_drawings_table_is_two_things_varied_and_what_each_repeat_is_is_guessed() {
        let g = grid(VIABLE);
        assert!(shape(&g));
        assert_eq!(groups(&g), ["Vehicle", "R1881", "R1881 + Enza"]);
        assert_eq!(rows(&g), ["LNCaP", "PC-3"]);
        assert_eq!(repeats(&g), ["Exp 1", "Exp 2", "Exp 3"]);
        assert_eq!(guess_repeat(&g), RepeatIs::Experiment);
        let mut f = MeasureFacts::new(Vec::new(), true, true);
        follow(&mut f, &g);
        let t = f.two_way.clone().unwrap();
        assert_eq!(
            (t.row_name.as_str(), t.column_name.as_str()),
            ("Cell line", "Treatment")
        );
        assert_eq!(f.control.as_ref().unwrap().value, "Vehicle");
        // It waits for the answer, then asks for the two-way request.
        assert_eq!(waiting(&f, &g), Some(Waiting::EachRepeat));
        f.two_way.as_mut().unwrap().repeat_is = Some(Known::told(RepeatIs::Experiment));
        let spec = compare_spec("tables/viable-cells.tsv", &f, &g, "0.1.0").unwrap();
        assert_eq!(spec.repeat_is, Some(RepeatIs::Experiment));
        assert_eq!(spec.rows, ["LNCaP", "PC-3"]);
        assert_eq!(values(&g, &f).len(), 18);
    }

    #[test]
    fn a_name_over_only_the_first_repeat_carries_on_and_groups_side_by_side_are_not_two_way() {
        let merged = VIABLE
            .replacen("\tVehicle\tVehicle\tVehicle", "\tVehicle\t\t", 1)
            .replacen("\tR1881\tR1881\tR1881", "\tR1881\t\t", 1);
        let g = grid(&merged);
        assert!(shape(&g));
        assert_eq!(groups(&g), ["Vehicle", "R1881", "R1881 + Enza"]);
        let side = grid("\tVehicle\tR1881\nExp 1\t1\t2\nExp 2\t3\t4");
        assert!(!shape(&side));
    }
}
