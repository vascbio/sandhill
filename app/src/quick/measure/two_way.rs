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

use std::collections::{BTreeMap, BTreeSet};

use sandhill_proto::{
    CompareAs, CompareFigure, CompareSpec, CompareWith, Inside, Known, MeasureFacts, OneRowIs,
    QuickFrom, RepeatIs, TwoWay,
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

/// How many there are, as the test counts them: by the values it reads,
/// not by the repeats' names, which can be one for all, used again or
/// missing.
pub struct Counted {
    /// The values in a place, the fewest and the most.
    pub place: (usize, usize),
    /// The experiments the repeats' names say, each once, in the columns'
    /// order; repeats without a name count as one.
    pub experiments: Vec<String>,
    /// Every experiment is in every place.
    pub whole: bool,
    /// An experiment that has a name is in a place more than once.
    pub again: bool,
    /// A place with several values without a name ("LNCaP · Vehicle"):
    /// nobody knows whether they are of one experiment.
    pub unnamed: Option<String>,
    /// An experiment is in more than one column's group.
    pub shared: bool,
    /// The subjects in a column's group, the fewest and the most.
    pub subjects: (usize, usize),
}

/// What the test counts. A table without a value yet counts its columns.
pub fn counted(grid: &Grid) -> Counted {
    let cols = columns(grid);
    let mut read: Vec<(String, String, String)> = values(grid)
        .into_iter()
        .map(|(row, group, rep, _)| (row, group, rep))
        .collect();
    if read.is_empty() {
        let layout = cols.iter().filter(|(g, _)| !g.is_empty());
        read.extend(layout.map(|(g, rep)| (String::new(), g.clone(), rep.clone())));
    }
    let mut places: BTreeMap<(&str, &str), Vec<&str>> = BTreeMap::new();
    let mut subjects: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut groups_of: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (row, group, rep) in &read {
        places.entry((row, group)).or_default().push(rep);
        subjects.entry(group).or_default().insert(rep);
        groups_of.entry(rep).or_default().insert(group);
    }
    let mut experiments: Vec<String> = Vec::new();
    for (_, rep) in &cols {
        if groups_of.contains_key(rep.as_str()) && !experiments.contains(rep) {
            experiments.push(rep.clone());
        }
    }
    let mut blank = BTreeSet::new();
    let distinct = |reps: &Vec<&str>| reps.iter().collect::<BTreeSet<_>>().len();
    Counted {
        place: fewest_and_most(places.values().map(Vec::len)),
        whole: places.values().all(|r| distinct(r) == experiments.len()),
        again: places.values().any(|r| {
            let named: Vec<&str> = r.iter().copied().filter(|n| !n.is_empty()).collect();
            distinct(&named) < named.len()
        }),
        unnamed: read
            .iter()
            .filter(|(_, _, rep)| rep.is_empty())
            .find(|(row, group, _)| !blank.insert((row, group)))
            .map(|(row, group, _)| format!("{row} · {group}")),
        shared: groups_of.values().any(|g| g.len() > 1),
        subjects: fewest_and_most(subjects.values().map(BTreeSet::len)),
        experiments,
    }
}

pub fn fewest_and_most(counts: impl Iterator<Item = usize> + Clone) -> (usize, usize) {
    (counts.clone().min().unwrap_or(0), counts.max().unwrap_or(0))
}

/// "3", or "2 to 3" where they differ.
pub fn range_words((least, most): (usize, usize)) -> String {
    if least == most {
        most.to_string()
    } else {
        format!("{least} to {most}")
    }
}

/// "3 repeats", or "2 to 3 repeats": in each place, or with the subjects
/// named, theirs, as the test counts them.
pub fn repeats_words(grid: &Grid, each: Option<RepeatIs>) -> String {
    let n = counted(grid);
    let place = match each {
        Some(RepeatIs::Subject) if n.again => n.subjects,
        _ => n.place,
    };
    let word = if place.1 == 1 { "repeat" } else { "repeats" };
    format!("{} {word}", range_words(place))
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

/// Each value the test reads: (row's level, column's level, repeat, value).
pub fn values(grid: &Grid) -> Vec<(String, String, String, f64)> {
    let cols = columns(grid);
    let mut out = Vec::new();
    for r in 1..grid.rows() {
        let row = grid.names[r].trim().to_string();
        if row.is_empty() {
            continue;
        }
        for (c, (g, rep)) in cols.iter().enumerate() {
            if g.is_empty() || grid.left_out(Pos::new(r + 1, c + 1)).is_some() {
                continue;
            }
            if let Some(v) = grid.cells[r][c].number() {
                out.push((row.clone(), g.clone(), rep.clone(), v));
            }
        }
    }
    out
}

/// The empty cells where the table has a place for a value: under each
/// repeat it names, each column that holds anything and each group's first.
pub fn missing(grid: &Grid) -> usize {
    let cols = columns(grid);
    let rows = || (1..grid.rows()).filter(|&r| !grid.names[r].trim().is_empty());
    let held = |c: usize| rows().any(|r| !grid.cells[r][c].is_empty());
    let used = (0..cols.len()).filter(|&c| {
        let (group, rep) = &cols[c];
        let first = c == 0 || cols[c - 1].0 != *group;
        !group.is_empty() && (first || !rep.is_empty() || held(c))
    });
    used.map(|c| rows().filter(|&r| grid.cells[r][c].is_empty()).count())
        .sum()
}

/// Cells among the numbers that aren't numbers and aren't left out.
pub fn open_marks(grid: &Grid) -> usize {
    grid.marks()
        .iter()
        .filter(|(pos, _, _)| pos.row >= 2 && grid.left_out(*pos).is_none())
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
    let v = values(grid);
    if v.is_empty() {
        return Some(Waiting::Empty);
    }
    let gs = groups(grid);
    if gs.len() < 2 {
        return Some(Waiting::OneGroup);
    }
    let marks = open_marks(grid);
    if marks > 0 {
        return Some(Waiting::Marks(marks));
    }
    let Some(each) = repeat_is(facts) else {
        return Some(Waiting::EachRepeat);
    };
    if each == RepeatIs::Repeat {
        return Some(Waiting::Repeats(counted(grid).place.1));
    }
    if let (Some(one), Some(place)) = (one_of(each), counted(grid).unnamed) {
        return Some(Waiting::NoName(one, place));
    }
    if facts.compare_as == CompareAs::Ratios
        && let Some((r, g, rep, x)) = v.iter().find(|(_, _, _, x)| *x <= 0.0)
    {
        return Some(Waiting::NotPositive(r.clone(), place(g, rep), *x));
    }
    for row in rows(grid) {
        for g in &gs {
            let held = v.iter().filter(|(r, vg, _, _)| *r == row && vg == g);
            let place = || format!("{row} · {g}");
            match (each, held.count()) {
                (RepeatIs::Sample, 0 | 1) => return Some(Waiting::Few(place())),
                (_, 0) => return Some(Waiting::NoValue(place())),
                _ => {}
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
        pairs: super::spec::pairs(facts, &groups),
        groups,
        row_names: true,
        one_row_is: OneRowIs::Sample,
        compare: facts.compare,
        correction: (facts.compare == CompareWith::Pairs)
            .then(|| facts.correction.clone())
            .flatten(),
        compare_as: facts.compare_as,
        test: None,
        left_out: super::kept::asked(facts, grid),
        values_name: facts.values_name.as_ref().map(|v| v.value.clone()),
        unit: facts.unit.clone().filter(|u| !u.is_empty()),
        options: facts.options.clone(),
        output: None,
        figure: Some(CompareFigure {
            file: figure_file(&stem),
            format: "png".into(),
            width: 6.4,
            height: 3.6,
            grows: false,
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
    *facts != was
}

/// What each repeat is, said for What we know and the question.
pub fn repeat_words(answer: RepeatIs, t: &TwoWay, grid: &Grid) -> (&'static str, String) {
    let values = values(grid).len();
    match answer {
        RepeatIs::Sample => (
            "A separate culture each time, nothing shared",
            format!("The {values} values share nothing: each repeat is its own culture."),
        ),
        RepeatIs::Experiment => (
            "One experiment, with every row and column in it",
            experiment_words(t, &counted(grid)),
        ),
        RepeatIs::Subject => {
            let mut said = format!(
                "Each repeat follows one subject down the {}: compared inside each subject, a mixed model with the subject as a grouping.",
                super::words::lower_plural(&t.row_name)
            );
            if counted(grid).again {
                said += &format!(" {}", super::words::averaged("subject", "place"));
            }
            (
                "The same person or culture in every row of its column",
                said,
            )
        }
        RepeatIs::Repeat => (
            "Repeats of one culture",
            "Wells of the same culture: averaged first, and one culture in each place cannot be tested.".into(),
        ),
    }
}

/// The experiments the repeats' names say, and what the test does with them.
fn experiment_words(t: &TwoWay, n: &Counted) -> String {
    let column = t.column_name.to_lowercase();
    let named: Vec<String> = n
        .experiments
        .iter()
        .filter(|name| !name.is_empty())
        .cloned()
        .collect();
    let first = match (named.as_slice(), n.experiments.len()) {
        ([], _) => Some("The repeats have no names".to_string()),
        ([one], 1) => Some(format!("Every repeat is named {one}")),
        _ if !n.shared => Some(format!("Each name stands under one {column} only")),
        _ if n.unnamed.is_some() => Some("Some repeats have no name".to_string()),
        _ => None,
    };
    if let Some(first) = first {
        return format!(
            "{first}. Name the experiment each repeat is from, the same under every {column} (Exp 1, Exp 2), and the test compares inside each."
        );
    }
    let unnamed = if named.len() < n.experiments.len() {
        " and the repeats without a name"
    } else {
        ""
    };
    let mut said = format!(
        "{}{unnamed} say which: the test compares inside each of the {} experiments (a block), so a good day and a bad day do not count as noise.",
        super::words::span(&named),
        n.experiments.len()
    );
    if n.again {
        said += &format!(" {}", super::words::averaged("experiment", "place"));
    }
    said
}

/// What a repeat's name names, where the test takes the mean of several
/// values of one in a place (Juanjose, 2026-12-27, Q1849).
pub fn one_of(each: RepeatIs) -> Option<&'static str> {
    match each {
        RepeatIs::Experiment => Some("experiment"),
        RepeatIs::Subject => Some("subject"),
        _ => None,
    }
}

/// The most places whose every pair the figure marks (`most_places` in
/// stats.R).
const MOST_PLACES: usize = 6;

/// How many comparisons there are, where they are of every place with every
/// other and too many for the figure to mark.
pub fn too_many_to_mark(spec: &CompareSpec) -> Option<usize> {
    let places = spec.rows.len() * spec.groups.len();
    (spec.inside == Some(Inside::Cells) && places > MOST_PLACES).then(|| places * (places - 1) / 2)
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

    /// R draws the marks and Options… offers them for as many places.
    #[test]
    fn the_most_places_marked_are_the_ones_r_marks() {
        let r = format!("most_places <- {MOST_PLACES}L");
        assert!(sandhill_daemon::quick::compare_script::STATS_R.contains(&r));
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
        super::super::spec::follow(&mut f, &Grid::new(0, 0), &g);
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
        assert_eq!(values(&g).len(), 18);
    }

    /// The drawing's table with these names for its nine repeats.
    fn named(names: &str) -> Grid {
        let names = names.split(',').collect::<Vec<_>>().join("\t");
        let lines: Vec<&str> = VIABLE.lines().collect();
        grid(&format!(
            "{}\nCell line\t{names}\n{}\n{}",
            lines[0], lines[2], lines[3]
        ))
    }

    /// The repeats are counted by their values, as R counts them (with a
    /// real R in `stats_phase2_r.rs`), whatever they are named.
    #[test]
    fn repeats_are_counted_as_the_test_counts_them() {
        let f = {
            let mut f = MeasureFacts::new(Vec::new(), true, true);
            super::super::spec::follow(&mut f, &Grid::new(0, 0), &grid(VIABLE));
            f.two_way.unwrap()
        };
        let first = "Name the experiment each repeat is from, the same under every treatment (Exp 1, Exp 2), and the test compares inside each.";
        let block = "a block), so a good day and a bad day do not count as noise.";
        for (names, experiments, subjects, said) in [
            (
                "Exp 1,Exp 2,Exp 3,Exp 1,Exp 2,Exp 3,Exp 1,Exp 2,Exp 3",
                3,
                3,
                format!(
                    "Exp 1 to Exp 3 say which: the test compares inside each of the 3 experiments ({block}"
                ),
            ),
            // One name for all, none, and names of their own in each group.
            (
                "Rep,Rep,Rep,Rep,Rep,Rep,Rep,Rep,Rep",
                1,
                1,
                format!("Every repeat is named Rep. {first}"),
            ),
            (
                ",,,,,,,,",
                1,
                1,
                format!("The repeats have no names. {first}"),
            ),
            (
                "P1,P2,P3,P4,P5,P6,P7,P8,P9",
                9,
                3,
                format!("Each name stands under one treatment only. {first}"),
            ),
            // Two without a name in a place, one, and an experiment twice
            // in every place.
            (
                "Exp 1,,,Exp 1,,,Exp 1,,",
                2,
                2,
                format!("Some repeats have no name. {first}"),
            ),
            (
                "Exp 1,Exp 2,,Exp 1,Exp 2,,Exp 1,Exp 2,",
                3,
                3,
                format!(
                    "Exp 1 and Exp 2 and the repeats without a name say which: the test compares inside each of the 3 experiments ({block}"
                ),
            ),
            (
                "Exp 1,Exp 1,Exp 2,Exp 1,Exp 1,Exp 2,Exp 1,Exp 1,Exp 2",
                2,
                2,
                format!(
                    "Exp 1 and Exp 2 say which: the test compares inside each of the 2 experiments ({block} The values of one experiment in a place are averaged first, so each experiment counts once, not each value."
                ),
            ),
        ] {
            let g = named(names);
            let n = counted(&g);
            assert_eq!(n.place, (3, 3), "{names}");
            assert_eq!(n.experiments.len(), experiments, "{names}");
            assert_eq!(n.subjects, (subjects, subjects), "{names}");
            assert_eq!(repeats_words(&g, None), "3 repeats", "{names}");
            let followed = repeats_words(&g, Some(RepeatIs::Subject));
            // Values without a name wait for one, and stay as they are.
            let n = if names.contains(",,") { 3 } else { subjects };
            let s = if n == 1 { "" } else { "s" };
            assert_eq!(followed, format!("{n} repeat{s}"), "{names}");
            let (_, words) = repeat_words(RepeatIs::Experiment, &f, &g);
            assert_eq!(words, said);
        }
        // One value left out, then its whole experiment.
        let mut g = grid(VIABLE);
        assert!(counted(&g).whole);
        let mut leave_out = |row, col| {
            g.leave_out(Pos::new(row, col), "a spill".into());
            let n = counted(&g);
            (n.place, n.experiments.len(), n.subjects, n.whole)
        };
        assert_eq!(leave_out(2, 3), ((2, 3), 3, (3, 3), false));
        for (row, col) in [(2, 6), (2, 9), (3, 3), (3, 6)] {
            leave_out(row, col);
        }
        assert_eq!(leave_out(3, 9), ((2, 2), 2, (2, 2), true));
        // Before a number is typed, the columns laid out for them.
        let mut bare = grid(VIABLE);
        for row in 2..=3 {
            for col in 1..=9 {
                bare.set(Pos::new(row, col), "");
            }
        }
        assert_eq!(repeats_words(&bare, None), "3 repeats");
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
