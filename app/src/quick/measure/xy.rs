//! X and Y (phase 3, `p3-xy-table`, Q1173–Q1180): a dose, a time or
//! another measure in the first column, then each series with its
//! repeats side by side; or a column of names, X in the next column and Y
//! after it (two measures of the same people, or a standard curve whose
//! samples have no X).
//!
//! The grid holds it as the file is written. With the series named over
//! their repeats (as two things varied writes them), the top-left cell
//! names the series' thing (`Cell line`), each column's heading its series
//! (written over every repeat or only the first), the first row the
//! repeats' names, that row's name X's heading (`Docetaxel (nM)`), and
//! every other row's name its X. This module finds the layout, what X is,
//! the curve to suggest, what waits, and what the request sends.

use std::collections::BTreeSet;

use sandhill_proto::{
    CompareAs, CompareFigure, CompareSpec, CompareWith, CurveModel, CurveWeights, Known,
    MeasureFacts, OneRowIs, QuickFrom, XIs, XyFacts, XyKind, XyRepeat, XySeries, XySpec,
};

use super::grid::{Grid, Pos};
use super::guess;
use super::spec::{Waiting, figure_file, stem};

/// One series and its repeats: the grid's columns of numbers (from 0)
/// and the repeats' names.
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    pub name: String,
    pub cols: Vec<usize>,
    pub reps: Vec<String>,
}

/// The table's layout, as read.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    /// The first row holds the repeats' names, the series over them.
    pub two_lines: bool,
    /// X is the rows' names; else the first column of numbers.
    pub x_in_names: bool,
    pub x_heading: String,
    pub series: Vec<Series>,
    pub kind: XyKind,
}

/// A name or cell as a number, if it is one.
fn number(text: &str) -> Option<f64> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn filled(grid: &Grid, r: usize) -> bool {
    grid.cells[r].iter().any(|c| !c.text.trim().is_empty())
}

/// Whether the first row is the repeats' names: words over numbers (X's
/// heading among them or in the row's name), not a number in its name.
fn two_lines(grid: &Grid) -> bool {
    if grid.rows() < 2 {
        return false;
    }
    let first = &grid.cells[0];
    let words = first.iter().filter(|c| !c.text.trim().is_empty()).count();
    words >= 1
        && first
            .iter()
            .all(|c| c.text.trim().is_empty() || c.number().is_none())
        && number(&grid.names[0]).is_none()
        && (1..grid.rows()).any(|r| grid.cells[r].iter().any(|c| c.number().is_some()))
}

/// Each column's series from column `from` on, a name over only the
/// first of its repeats carrying on to the next columns (as two things
/// varied reads them).
fn carried(grid: &Grid, from: usize) -> Vec<String> {
    let mut last = String::new();
    grid.groups
        .iter()
        .enumerate()
        .map(|(c, name)| {
            if c < from {
                return String::new();
            }
            let name = name.trim();
            let placeholder = name == format!("Group {}", c + 1) && !last.is_empty();
            if !name.is_empty() && !placeholder {
                last = name.to_string();
            }
            last.clone()
        })
        .collect()
}

/// The rows holding data, from the first after any repeats' names.
pub fn data_rows(grid: &Grid) -> Vec<usize> {
    let first = usize::from(two_lines(grid));
    (first..grid.rows())
        .filter(|&r| filled(grid, r) || !grid.names[r].trim().is_empty())
        .collect()
}

/// A row's X: its name, or its first column of numbers.
pub fn x_at(grid: &Grid, shape: &Shape, r: usize) -> Option<f64> {
    if shape.x_in_names {
        number(&grid.names[r])
    } else {
        grid.cells[r].first().and_then(|c| c.number())
    }
}

/// A row as the engine names it: its name, else its X as typed.
pub fn row_label(grid: &Grid, shape: &Shape, r: usize) -> String {
    let name = grid.names[r].trim();
    if !name.is_empty() || shape.x_in_names {
        return name.to_string();
    }
    grid.cells[r]
        .first()
        .map(|c| c.text.trim().to_string())
        .unwrap_or_default()
}

/// The table read as X and Y, if it is one. X going one way down the
/// rows' names, or down the first column of numbers when the rows have
/// no names (as a paste puts it), at least 4 of them unless the layout
/// was picked: a curve. X in the first column of numbers, the rows named
/// or not, and rows without one that are a standard curve's samples
/// (`samples_lack_x`): a standard curve. Two measures of the same rows
/// are X and Y only when picked.
///
/// An X that is empty is a missing value (Juanjose, 2026-12-27): it makes
/// no table another one than it is with the X typed. Nor does one X in
/// words, `1o` or `Vehicle` among doses (Juanjose, 2026-12-27, Q1665): its
/// row is not used, and said. Two or more are names, unless X and Y was
/// picked. What the table can't show, [`XyFacts::stays`] says; so [`read`]
/// is the one to ask of a table that is X and Y already.
pub fn shape(grid: &Grid, picked: bool) -> Option<Shape> {
    if grid.cols() < 1 || grid.no_values() {
        return None;
    }
    let rows = data_rows(grid);
    let unnamed = rows.iter().all(|&r| grid.names[r].trim().is_empty());
    // X, or none, down a place where numbers are, and how many are in words.
    let down = |in_names: bool| -> Option<(Vec<Option<f64>>, usize)> {
        let text = |r: usize| x_text(grid, in_names, r);
        let xs: Vec<Option<f64>> = rows.iter().map(|&r| number(&text(r))).collect();
        let words = worded(grid, in_names);
        let numbers = xs.iter().flatten().count();
        // One left out with a reason is a value, as the person said, until
        // they pick X and Y.
        let value = |r: &usize| !picked && !in_names && grid.left_out(Pos::new(r + 1, 1)).is_some();
        let few = words.len() <= 1 || picked && words.len() < numbers;
        (numbers >= 3 && few && !words.iter().any(value)).then_some((xs, words.len()))
    };
    let names_x = down(true);
    let col0_x = (names_x.is_none() && unnamed && grid.cols() >= 2)
        .then(|| down(false))
        .flatten();
    if let Some((xs, words)) = names_x.as_ref().or(col0_x.as_ref()) {
        let curve = built(grid, names_x.is_some(), XyKind::Curve);
        let there: Vec<f64> = xs.iter().flatten().copied().collect();
        if there.len() + words == xs.len() {
            let x = *words == 0 || names_x.is_some() || looks_x(grid, &curve, xs);
            let enough = xs.len() >= 4 && one_way(&there, false) && x;
            return (picked || enough).then_some(curve);
        }
        if col0_x.is_some() && samples_lack_x(grid) {
            return Some(built(grid, false, XyKind::Standard));
        }
        // Read from the numbers alone, doses or times with one missing: at
        // the end of a first column that says no more, it is as well the
        // shorter of two groups.
        let inside =
            xs.first().is_some_and(Option::is_some) && xs.last().is_some_and(Option::is_some);
        let said = names_x.is_some() || curve.two_lines || says_curve(&curve);
        let stepped =
            guess_x(grid, &curve) != XIs::Measure || *words > 0 && looks_x(grid, &curve, xs);
        let enough = xs.len() >= 4 && one_way(&there, false) && stepped && (inside || said);
        return (picked || enough).then_some(curve);
    }
    if grid.cols() < 2 || two_lines(grid) {
        return None;
    }
    if samples_lack_x(grid) {
        return Some(built(grid, false, XyKind::Standard));
    }
    picked.then(|| built(grid, false, XyKind::Line))
}

/// An X and Y table as it is read: by its numbers, or as What we know has
/// it while rows lack an X ([`XyFacts::stays`]).
pub fn read(grid: &Grid, x: &XyFacts) -> Option<Shape> {
    if x.stays && !grid.no_values() && grid.cols() > usize::from(!x.x_in_names) {
        return Some(built(grid, x.x_in_names, x.kind));
    }
    shape(grid, x.picked)
}

/// The table laid out with X in the rows' names or the first column of
/// numbers.
fn built(grid: &Grid, x_in_names: bool, kind: XyKind) -> Shape {
    let two = kind == XyKind::Curve && two_lines(grid);
    let rows = data_rows(grid);
    let from = usize::from(!x_in_names);
    let used: Vec<usize> = (from..grid.cols())
        .filter(|&c| {
            rows.iter()
                .any(|&r| !grid.cells[r][c].text.trim().is_empty())
        })
        .collect();
    let mut series: Vec<Series> = Vec::new();
    if two {
        let names = carried(grid, from);
        for &c in &used {
            let name = names[c].clone();
            let rep = grid.cells[0][c].text.trim().to_string();
            match series.iter_mut().find(|s| s.name == name) {
                Some(s) => {
                    s.cols.push(c);
                    s.reps.push(rep);
                }
                None => series.push(Series {
                    name,
                    cols: vec![c],
                    reps: vec![rep],
                }),
            }
        }
    } else {
        series.push(Series {
            name: String::new(),
            reps: used
                .iter()
                .map(|&c| grid.groups[c].trim().to_string())
                .collect(),
            cols: used,
        });
    }
    let x_heading = match (two, x_in_names) {
        (true, true) => &grid.names[0],
        (true, false) => &grid.cells[0][0].text,
        (false, true) => &grid.names_head,
        (false, false) => &grid.groups[0],
    };
    Shape {
        two_lines: two,
        x_in_names,
        x_heading: x_heading.trim().to_string(),
        series,
        kind,
    }
}

/// Whether a first column with a cell in words holds X, and not the first
/// group's values with one that could not be measured: by its steps, its
/// heading or the headings beside it.
fn looks_x(grid: &Grid, curve: &Shape, xs: &[Option<f64>]) -> bool {
    let beside = &curve.series[0].reps;
    // "Day 2" may be a group as well.
    let repeats = guess::one_row(beside) != OneRowIs::Sample
        && beside.iter().all(|r| guess::first_word(r) != "day");
    let unit = |name: &str| !heading(name).1.is_empty();
    curve.two_lines
        || guess_x(grid, curve) != XIs::Measure
        || repeats
        || unit(&curve.x_heading) && !beside.iter().any(|r| unit(r))
        || even_by_row(xs)
}

/// Whether the numbers go up or down by as much from row to row, or by as
/// many times, over the rows that lack one too.
fn even_by_row(xs: &[Option<f64>]) -> bool {
    let at: Vec<(f64, f64)> = xs
        .iter()
        .enumerate()
        .filter_map(|(i, x)| x.map(|x| (i as f64, x)))
        .collect();
    let (Some(a), Some(b)) = (at.first(), at.last()) else {
        return false;
    };
    let step = (b.1 - a.1) / (b.0 - a.0);
    let by = (b.1 / a.1).powf(1.0 / (b.0 - a.0));
    at.iter()
        .all(|(i, x)| (a.1 + step * (i - a.0) - x).abs() <= 1e-6 * step.abs())
        || by.max(1.0 / by) >= 1.5
            && at
                .iter()
                .all(|(i, x)| (x / a.1 / by.powf(i - a.0) - 1.0).abs() <= 0.06)
}

/// Whether the numbers go one way: each above the one before, or each
/// below (`ties`: or the same).
fn one_way(xs: &[f64], ties: bool) -> bool {
    let goes = |up: bool| {
        xs.windows(2)
            .all(|w| (ties && w[0] == w[1]) || (w[1] > w[0]) == up && w[0] != w[1])
    };
    goes(true) || goes(false)
}

/// Words that a standard's name begins with.
const STANDARD_WORDS: [&str; 8] = [
    "standard",
    "standards",
    "std",
    "stds",
    "blank",
    "calibrator",
    "calibrators",
    "cal",
];

fn named_standard(grid: &Grid, r: usize) -> bool {
    STANDARD_WORDS.contains(&guess::first_word(&grid.names[r]).as_str())
}

/// What an X in words is, where only the steps of the others tell a standard
/// curve.
#[derive(Debug, PartialEq)]
enum InWords {
    /// "Blank", "0 (blank)": no amount, wherever it stands.
    Blank,
    /// "400 pg/mL", ">400": its number is there.
    Number(f64),
    /// "1oo", "4b": a number gone wrong, which can have been any.
    Wrong,
    /// "Patient 1", "K562", "NC", "n/a": as good as empty.
    Name,
}

/// Units of an amount, before any "/mL".
const UNITS: [&str; 13] = [
    "pg", "ng", "µg", "ug", "mg", "pm", "nm", "µm", "um", "mm", "u", "iu", "miu",
];

/// What `text`, in a row called `name`, is where an X in `unit` belongs.
fn in_words(text: &str, name: &str, unit: &str) -> InWords {
    let blank = |word: &str| ["blank", "zero"].contains(&word);
    let said = |word: &str| blank(word) || STANDARD_WORDS.contains(&word);
    let lower = text.to_lowercase();
    if lower.split(|c: char| !c.is_alphabetic()).any(said) || blank(&guess::first_word(name)) {
        return InWords::Blank;
    }
    let signs = ['<', '>', '≤', '≥', '~', '≈', ' '];
    let plain = text.trim_start_matches(signs);
    // Its digits, letters typed for a 0 or a 1 among them, and what follows.
    let digit = |c: char| c.is_ascii_digit() || ".,oOlI".contains(c);
    let end = plain.find(|c: char| !digit(c)).unwrap_or(plain.len());
    let (digits, rest) = plain.split_at(end);
    let small = |t: &str| t.trim().to_lowercase().replace('μ', "µ");
    let after = small(rest);
    let amount = after.split('/').next().unwrap_or_default().trim_end();
    let no_more = after.is_empty() || after == small(unit) || UNITS.contains(&amount);
    let others = plain.chars().filter(|&c| c.is_alphabetic() && !digit(c));
    let others = others.count();
    // "22Rv1", "786-O" and "293T" are cells, "1A" and "1:10" samples and
    // "Ivo" a person; "4b" and "6.2S" are numbers.
    let whole = digits.chars().all(|c| c.is_ascii_digit());
    let no_digit = !plain.contains(|c: char| c.is_ascii_digit());
    let name = digits.is_empty()
        || others > 1
        || others == 1 && (no_digit || whole && rest.starts_with(char::is_uppercase))
        || rest.contains(['-', ':', '/']);
    match number(digits) {
        Some(x) if no_more => InWords::Number(x),
        None if no_more && !digits.is_empty() => InWords::Wrong,
        _ if name && plain.chars().count() > 1 || "?-–—".contains(plain) => InWords::Name,
        _ => InWords::Wrong,
    }
}

/// Whether the rows without an X, in a table with X in its first column of
/// numbers, are the samples that a standard curve reads off: the rows with
/// one are named as standards; or their X's go one way in the steps that
/// standards are made in, and the samples are all under them (or over
/// them). An X missing among two measures of the same rows is neither. A
/// standard whose X is in words is one of them where the names say it
/// (Q1665); by the steps alone, a number gone wrong makes the table none: it
/// could have been one that is in no such steps (2027-01-01).
fn samples_lack_x(grid: &Grid) -> bool {
    samples(grid, false)
}

/// The table as the standard curve it was taken for until 1 January 2027, when
/// the steps were looked at without the X's in words. A result made so stays.
pub fn as_before(grid: &Grid) -> Option<Shape> {
    samples(grid, true).then(|| built(grid, false, XyKind::Standard))
}

fn samples(grid: &Grid, without_words: bool) -> bool {
    let rows = data_rows(grid);
    let x = |r: usize| grid.cells[r][0].number();
    let with: Vec<usize> = (0..rows.len()).filter(|&i| x(rows[i]).is_some()).collect();
    let mut lack: Vec<usize> = (0..rows.len())
        .filter(|&i| {
            grid.cells[rows[i]][0].is_empty()
                && grid.cells[rows[i]][1..].iter().any(|c| !c.is_empty())
        })
        .collect();
    let words = worded(grid, false);
    if two_lines(grid) || with.len() + words.len().min(1) < 4 || lack.is_empty() {
        return false;
    }
    if with
        .iter()
        .filter(|&&i| named_standard(grid, rows[i]))
        .count()
        >= 3
    {
        return true;
    }
    if with.len() < 4 {
        return false;
    }
    let curve = built(grid, false, XyKind::Standard);
    let (first, last) = (with[0], with[with.len() - 1]);
    let steps = |xs: &[f64]| one_way(xs, true) && stepped(xs);
    let plain: Vec<f64> = rows.iter().filter_map(|&r| x(r)).collect();
    let plain: Vec<f64> = plain.into_iter().filter(|x| *x > 0.0).collect();
    let standards = if without_words {
        // One word in its place, the step between the two beside it.
        let before = |odd: usize| {
            let xs = rows.iter().take_while(|r| **r < odd).filter_map(|&r| x(r));
            xs.filter(|x| *x > 0.0).count()
        };
        let at = words.first().map_or(0, |&odd| before(odd));
        let mut filled = plain.clone();
        if words.len() == 1 && (1..plain.len()).contains(&at) {
            filled.insert(at, (plain[at - 1] * plain[at]).sqrt());
        }
        steps(&plain) || steps(&filled)
    } else {
        let unit = heading(&curve.x_heading).1;
        let rises = plain.first() < plain.last();
        let mut all: Vec<f64> = Vec::new();
        for (i, &r) in rows.iter().enumerate() {
            let read = match x(r) {
                None if words.contains(&r) => {
                    in_words(&x_text(grid, false, r), &grid.names[r], &unit)
                }
                x => x.map_or(InWords::Blank, InWords::Number),
            };
            match read {
                InWords::Number(x) if x > 0.0 => all.push(x),
                InWords::Number(_) | InWords::Blank => {}
                InWords::Wrong => return false,
                // A sample's, or for the blank: past the lowest standard.
                InWords::Name if if rises { i < first } else { i > last } => {}
                InWords::Name => lack.push(i),
            }
        }
        // 1000 pg/mL over 300, 100, 30 and 10 is in their steps.
        let joins = || one_way(&all, true) && even(&sorted(&all), step(&sorted(&plain)));
        steps(&all) || all.len() > plain.len() && steps(&plain) && joins()
    };
    let apart = lack.iter().all(|i| *i > last) || lack.iter().all(|i| *i < first);
    apart && standards && !says_curve(&curve)
}

/// Whether the headings say a dose or a time and its experiments, which a
/// standard curve's wells are not.
fn says_curve(shape: &Shape) -> bool {
    is_time(&heading(&shape.x_heading).1)
        || guess::one_row(&shape.series[0].reps) == OneRowIs::Experiment
}

/// Whether the numbers, above 0 and in order, are in the steps that
/// standards are made in: each as many times the one before (1000, 333,
/// 111, 37), or each a multiple of the smallest or of its half (25, 125,
/// 250, 500, 750).
fn stepped(xs: &[f64]) -> bool {
    let xs = sorted(xs);
    if xs.len() < 3 {
        return false;
    }
    let whole = |v: f64| (v - v.round()).abs() <= (0.005 * v).min(0.1);
    even(&xs, step(&xs)) || xs.iter().all(|x| whole(2.0 * x / xs[0]))
}

/// The numbers from the lowest to the highest, each once.
fn sorted(xs: &[f64]) -> Vec<f64> {
    let mut xs = xs.to_vec();
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    xs
}

/// How many times the one before each sorted number is, on average.
fn step(xs: &[f64]) -> f64 {
    (xs[xs.len() - 1] / xs[0]).powf(1.0 / (xs.len() - 1) as f64)
}

/// Whether each sorted number is `step` times the one before. Half-log steps
/// are written 1, 3, 10, 30: 3 and 3.33 times.
fn even(xs: &[f64], step: f64) -> bool {
    let near = |w: &[f64]| (w[1] / w[0] / step - 1.0).abs() <= 0.06;
    step >= 1.5 && xs.windows(2).all(near)
}

/// A row's X as it is typed.
fn x_text(grid: &Grid, x_in_names: bool, r: usize) -> String {
    match x_in_names {
        true => grid.names[r].trim().to_string(),
        false => grid.cells[r]
            .first()
            .map_or(String::new(), |c| c.text.trim().to_string()),
    }
}

/// The rows (from 0) with an X in words, where a number belongs.
fn worded(grid: &Grid, x_in_names: bool) -> Vec<usize> {
    let words = |t: String| !t.is_empty() && number(&t).is_none();
    data_rows(grid)
        .into_iter()
        .filter(|&r| words(x_text(grid, x_in_names, r)))
        .collect()
}

/// What a row holds but its X, to know it by.
fn but_x(grid: &Grid, x_in_names: bool, r: usize) -> Vec<String> {
    if r >= grid.rows() {
        return Vec::new();
    }
    let mut out: Vec<String> = grid.cells[r]
        .iter()
        .map(|c| c.text.trim().to_string())
        .collect();
    match x_in_names {
        true => out.insert(0, String::new()),
        false => out[0] = grid.names[r].trim().to_string(),
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out
}

/// The rows (from 0) with values and no X.
fn lacks_x(grid: &Grid, x_in_names: bool) -> Vec<usize> {
    data_rows(grid)
        .into_iter()
        .filter(|&r| {
            let y = &grid.cells[r][usize::from(!x_in_names)..];
            number(&x_text(grid, x_in_names, r)).is_none() && y.iter().any(|c| !c.is_empty())
        })
        .collect()
}

/// Keeps an X and Y table what it is when an X in it is emptied (or typed
/// wrong), and until no row lacks one or another table is in its place; a
/// standard curve told by its steps, until the number gone wrong is put right.
/// Before the table is read again: `was` is the grid before the change.
pub fn stay(facts: &mut MeasureFacts, was: &Grid, now: &Grid) {
    let told = curve_told(facts);
    let Some(x) = facts.xy.as_mut() else {
        return;
    };
    // With no X left at all, the numbers are read afresh.
    let any = |at: bool| {
        data_rows(now)
            .iter()
            .any(|&r| number(&x_text(now, at, r)).is_some())
    };
    let lacks = any(x.x_in_names) && !lacks_x(now, x.x_in_names).is_empty();
    if x.stays {
        let at = x.x_in_names;
        let right =
            || worded(now, at).is_empty() && lacks_x(now, at).len() < lacks_x(was, at).len();
        let by_steps = || !samples(was, false) && samples(was, true);
        let afresh = x.kind == XyKind::Standard && !told && !at && right() && by_steps();
        x.stays = lacks && !afresh && (was.no_values() || same_table(was, now, at));
        return;
    }
    if !lacks || was.no_values() {
        return;
    }
    let Some(shape) = shape(was, x.picked) else {
        return;
    };
    let at = shape.x_in_names;
    let x_of = |g: &Grid, r: usize| (r < g.rows()).then(|| number(&x_text(g, at, r))).flatten();
    let rows = 0..was.rows().max(now.rows());
    let emptied = rows
        .clone()
        .any(|r| x_of(was, r).is_some() && x_of(now, r).is_none());
    if emptied && rows.clone().all(|r| but_x(was, at, r) == but_x(now, at, r)) {
        (x.x_in_names, x.kind, x.stays) = (at, shape.kind, true);
    }
}

/// A curve picked in Change…. A line for a standard curve, or the other
/// way round, says what the rows without an X are, whatever they look like.
pub fn picks_curve(x: &mut XyFacts, curve: CurveModel) {
    let kind = match curve {
        CurveModel::Standard4 | CurveModel::StandardLine => XyKind::Standard,
        CurveModel::Line => XyKind::Line,
        _ => x.kind,
    };
    if x.kind != XyKind::Curve && x.kind != kind {
        (x.x_is, x.repeat_is) = (None, None);
    }
    // A standard curve picked stays one, whatever is typed for an X after.
    if x.kind != XyKind::Curve && (x.kind != kind || kind == XyKind::Standard) {
        (x.kind, x.stays) = (kind, true);
    }
    x.curve = Some(Known::told(curve));
}

/// Whether half of the rows or more are those there were: known by their
/// name or by their values.
fn same_table(was: &Grid, now: &Grid, x_in_names: bool) -> bool {
    let rows = data_rows(now);
    let before: Vec<Vec<String>> = data_rows(was)
        .into_iter()
        .map(|r| but_x(was, x_in_names, r))
        .collect();
    let same = |r: usize| {
        let row = but_x(now, x_in_names, r);
        before.iter().any(|b| {
            let named = |row: &[String]| row.first().filter(|n| !n.is_empty()).cloned();
            *b == row || named(b).is_some_and(|n| named(&row) == Some(n))
        })
    };
    2 * rows.iter().filter(|&&r| same(r)).count() >= rows.len()
}

/// X's name and unit from its heading: "Docetaxel (nM)" is Docetaxel in
/// nM; a heading naming minutes, hours or days is a time in them.
pub fn heading(text: &str) -> (String, String) {
    let t = text.trim();
    if let (Some(open), true) = (t.rfind('('), t.ends_with(')')) {
        let name = t[..open].trim().to_string();
        let unit = t[open + 1..t.len() - 1].trim().to_string();
        return (name, unit);
    }
    let lower = t.to_lowercase();
    let unit = if lower.starts_with("minute") || lower == "min" || lower.contains(" minutes") {
        "min"
    } else if lower.starts_with("hour") || lower.contains(" hours") {
        "h"
    } else if lower.starts_with("day") || lower.contains(" days") {
        "days"
    } else {
        ""
    };
    (t.to_string(), unit.to_string())
}

/// Each X, as the request reads it: the rows' names, or the first column.
pub fn x_values(grid: &Grid, shape: &Shape) -> Vec<f64> {
    data_rows(grid)
        .into_iter()
        .filter_map(|r| x_at(grid, shape, r))
        .collect()
}

fn is_time(unit: &str) -> bool {
    ["min", "h", "days", "s", "sec", "hours", "minutes"].contains(&unit)
}

/// What X is: a standard curve's standards; a time when its heading says
/// so or it starts at 0 in even steps; a dose when it goes up in steps of
/// at least twice over 30-fold or more; else another measure.
pub fn guess_x(grid: &Grid, shape: &Shape) -> XIs {
    match shape.kind {
        XyKind::Standard => return XIs::Standard,
        XyKind::Line => return XIs::Measure,
        XyKind::Curve => {}
    }
    if is_time(&heading(&shape.x_heading).1) {
        return XIs::Time;
    }
    let mut xs = x_values(grid, shape);
    xs.sort_by(f64::total_cmp);
    if xs.first() == Some(&0.0) {
        return XIs::Time;
    }
    let positive = xs.iter().all(|&x| x > 0.0);
    let span = xs.last().zip(xs.first()).map_or(1.0, |(hi, lo)| hi / lo);
    let stepped = xs.windows(2).all(|w| w[1] / w[0] >= 1.8);
    if positive && span >= 30.0 && stepped {
        XIs::Dose
    } else {
        XIs::Measure
    }
}

/// Each series' mean Y at its first and last X (rows in the table's order).
fn ends(grid: &Grid, shape: &Shape) -> Option<(f64, f64)> {
    let rows = data_rows(grid);
    let mean_at = |r: usize| -> Option<f64> {
        let v: Vec<f64> = shape
            .series
            .iter()
            .flat_map(|s| s.cols.iter().filter_map(|&c| grid.cells[r][c].number()))
            .collect();
        (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
    };
    let first = rows.iter().find_map(|&r| mean_at(r))?;
    let last = rows.iter().rev().find_map(|&r| mean_at(r))?;
    Some((first, last))
}

/// The standards' means, (X, mean Y), for a standard curve.
fn standards(grid: &Grid, shape: &Shape) -> Vec<(f64, f64)> {
    data_rows(grid)
        .into_iter()
        .filter_map(|r| {
            let x = grid.cells[r][0].number()?;
            let v: Vec<f64> = shape.series[0]
                .cols
                .iter()
                .filter_map(|&c| grid.cells[r][c].number())
                .collect();
            (!v.is_empty()).then(|| (x, v.iter().sum::<f64>() / v.len() as f64))
        })
        .collect()
}

/// Whether a series' values are higher at the highest dose than at the lowest.
pub fn rises(grid: &Grid, facts: &MeasureFacts) -> bool {
    let all = values(grid, facts);
    let series: BTreeSet<&str> = all.iter().map(|v| v.2.as_str()).collect();
    series.into_iter().any(|name| {
        let own = || all.iter().filter(move |v| v.2 == name);
        let doses = own().filter_map(|v| v.1).filter(|&x| x > 0.0);
        let mean_at = |x: f64| {
            let v: Vec<f64> = own().filter(|v| v.1 == Some(x)).map(|v| v.4).collect();
            v.iter().sum::<f64>() / v.len() as f64
        };
        let (low, high) = doses.fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
        low < high && mean_at(low) < mean_at(high)
    })
}

/// A reading above which standards are not absorbance (`stats.R`'s
/// `ABSORBANCE`).
const ABSORBANCE: f64 = 10.0;

/// Whether the standards on the curve read above absorbance.
pub fn above_absorbance(grid: &Grid, x: &XyFacts) -> bool {
    read(grid, x).is_some_and(|shape| {
        standards(grid, &shape)
            .iter()
            .any(|&(at, y)| at > 0.0 && y > ABSORBANCE)
    })
}

/// Whether a standard curve stays as an earlier Sandhill made it, every well
/// weighing the same, until the person says (`kept::open`).
pub fn weighs_as_before(x: &XyFacts) -> bool {
    x.kind == XyKind::Standard
        && x.weights
            .as_ref()
            .is_some_and(|w| w.value == CurveWeights::Equal && w.from == QuickFrom::Found)
}

/// Whether the person picked the curve in Change….
pub fn curve_told(facts: &MeasureFacts) -> bool {
    let curve = facts.xy.as_ref().and_then(|x| x.curve.as_ref());
    curve.is_some_and(|k| k.from == QuickFrom::Told)
}

/// The curve suggested from what X is (Q1177 for a standard curve: a
/// straight line when the standards lie on one, R² 0.995 or more, or
/// span under 30-fold; four numbers otherwise).
pub fn suggest(grid: &Grid, shape: &Shape, x_is: XIs) -> CurveModel {
    match x_is {
        XIs::Dose => {
            if x_values(grid, shape).len() >= 6 {
                CurveModel::Dose4
            } else {
                CurveModel::Dose3
            }
        }
        XIs::Time => match ends(grid, shape) {
            Some((first, last)) if last > first => CurveModel::Rise,
            _ => CurveModel::Decay,
        },
        XIs::Measure => CurveModel::Line,
        XIs::Standard => {
            let s = standards(grid, shape);
            if s.len() < 3 {
                return CurveModel::Standard4;
            }
            let pos: Vec<f64> = s.iter().map(|p| p.0).filter(|&x| x > 0.0).collect();
            let span = pos.iter().cloned().fold(f64::MIN, f64::max)
                / pos.iter().cloned().fold(f64::MAX, f64::min);
            if on_a_line(&s) || span < 30.0 {
                CurveModel::StandardLine
            } else {
                CurveModel::Standard4
            }
        }
    }
}

/// Whether the standards lie on a straight line: R² 0.995 or more.
fn on_a_line(s: &[(f64, f64)]) -> bool {
    let n = s.len() as f64;
    let mx = s.iter().map(|p| p.0).sum::<f64>() / n;
    let my = s.iter().map(|p| p.1).sum::<f64>() / n;
    let sxy: f64 = s.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let sxx: f64 = s.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let syy: f64 = s.iter().map(|p| (p.1 - my).powi(2)).sum();
    sxx > 0.0 && syy > 0.0 && sxy * sxy / (sxx * syy) >= 0.995
}

/// Why a standard curve's line is the one suggested, for Change….
pub fn suggested_why(grid: &Grid, shape: &Shape) -> &'static str {
    if suggest(grid, shape, XIs::Standard) == CurveModel::Standard4 {
        "The standards lie on no straight line and span 30-fold or more, so four numbers are suggested: an S on the tenfold axis."
    } else if on_a_line(&standards(grid, shape)) {
        "The standards lie on a straight line, so the line is suggested."
    } else {
        "The standards span less than 30-fold, too little for an S on the tenfold axis, so the line is suggested."
    }
}

/// What each repeat is, guessed from the repeats' names: Exp 1… are
/// experiments, Well 1… or Rep 1… wells of one experiment, anything
/// else separate experiments; a standard curve's columns are wells.
pub fn guess_repeat(shape: &Shape) -> XyRepeat {
    // Each name once: Exp 1 under every series is one experiment's name.
    let mut reps: Vec<String> = Vec::new();
    for r in shape.series.iter().flat_map(|s| s.reps.iter()) {
        if !reps.contains(r) {
            reps.push(r.clone());
        }
    }
    if shape.kind == XyKind::Standard {
        return XyRepeat::Wells;
    }
    match guess::one_row(&reps) {
        OneRowIs::Experiment => XyRepeat::Experiment,
        OneRowIs::Repeat | OneRowIs::Well => XyRepeat::Wells,
        OneRowIs::Sample => XyRepeat::Separate,
    }
}

/// Whether the table asks what each repeat is: a curve with a series of
/// several columns, or a standard curve with several wells.
pub fn asks_repeat(shape: &Shape) -> bool {
    shape.kind != XyKind::Line && shape.series.iter().any(|s| s.cols.len() > 1)
}

/// The answer to what each repeat is, when given (or a guess).
pub fn repeat_is(facts: &MeasureFacts) -> Option<XyRepeat> {
    facts
        .xy
        .as_ref()?
        .repeat_is
        .as_ref()
        .and_then(Known::usable)
        .copied()
}

/// The curve, told or suggested.
pub fn curve(facts: &MeasureFacts) -> Option<CurveModel> {
    facts.xy.as_ref()?.curve.as_ref().map(|k| k.value)
}

/// What we know for an X and Y table, after a change. True when the facts
/// changed.
pub fn follow(facts: &mut MeasureFacts, grid: &Grid) -> bool {
    let was = facts.clone();
    let mut x = facts.xy.clone().unwrap_or_default();
    let Some(shape) = read(grid, &x) else {
        return false;
    };
    let (name, unit) = heading(&shape.x_heading);
    x.x_in_names = shape.x_in_names;
    x.x_name = if name.is_empty() { "X".into() } else { name };
    x.x_unit = unit;
    x.kind = shape.kind;
    x.series_name = match (shape.two_lines, shape.x_in_names) {
        (true, true) => grid.names_head.trim().to_string(),
        (true, false) => grid.groups[0].trim().to_string(),
        _ => String::new(),
    };
    let x_is = guess_x(grid, &shape);
    if x.x_is.as_ref().is_none_or(|k| k.from != QuickFrom::Told) {
        x.x_is = Some(Known::found(x_is));
    }
    let x_is = x.x_is.as_ref().map_or(x_is, |k| k.value);
    if x.curve.as_ref().is_none_or(|k| k.from != QuickFrom::Told) {
        x.curve = Some(Known {
            value: suggest(grid, &shape, x_is),
            from: QuickFrom::Suggested,
        });
    }
    if asks_repeat(&shape)
        && x.repeat_is
            .as_ref()
            .is_none_or(|k| k.from == QuickFrom::Suggested)
    {
        x.repeat_is = Some(Known {
            value: guess_repeat(&shape),
            from: QuickFrom::Suggested,
        });
    }
    if shape.kind == XyKind::Line
        && facts
            .one_row_is
            .as_ref()
            .is_none_or(|k| k.from == QuickFrom::Suggested)
    {
        facts.one_row_is = Some(Known {
            value: OneRowIs::Sample,
            from: QuickFrom::Suggested,
        });
    }
    let names: Vec<String> = shape.series.iter().map(|s| s.name.clone()).collect();
    if facts.groups.value != names {
        facts.groups = Known::found(names);
    }
    facts.row_names = true;
    facts.two_way = None;
    facts.several = None;
    facts.xy = Some(x);
    *facts != was
}

/// A value's key in a left-out entry: `series · repeat`, as the engine
/// reads it.
fn place(series: &str, rep: &str) -> String {
    format!("{series} · {rep}")
}

/// The series and repeat of a grid column of numbers, if it holds Y.
fn column_of(shape: &Shape, col: usize) -> Option<(String, String)> {
    shape.series.iter().find_map(|s| {
        let i = s.cols.iter().position(|&c| c == col)?;
        Some((series_name(s), s.reps[i].clone()))
    })
}

/// What the request calls a series without a name.
pub const UNNAMED: &str = "Y";

/// A series' name as the request sends it.
pub fn series_name(s: &Series) -> String {
    if s.name.is_empty() {
        UNNAMED.into()
    } else {
        s.name.clone()
    }
}

/// The value in column `col` of row `row` (both from 0), by its row and
/// its `series · repeat`, as the engine names it; none where there is X,
/// a repeat's name or nothing.
pub(super) fn names_at(
    grid: &Grid,
    shape: &Shape,
    row: usize,
    col: usize,
) -> Option<(String, String)> {
    if shape.two_lines && row == 0 {
        return None;
    }
    let (series, rep) = column_of(shape, col)?;
    Some((row_label(grid, shape, row), place(&series, &rep)))
}

/// Cells among the numbers that aren't numbers and aren't left out. An X
/// in words is not one of them: its row is not used ([`not_x`]).
pub fn open_marks(grid: &Grid, shape: &Shape) -> usize {
    let row = if two_lines(grid) { 2 } else { 1 };
    let col = if shape.x_in_names { 1 } else { 2 };
    grid.marks()
        .iter()
        .filter(|(pos, _, _)| pos.row >= row && pos.col >= col && grid.left_out(*pos).is_none())
        .count()
}

/// The empty cells where a row has a place for a number: under each repeat,
/// and X, which a standard curve's samples have none of.
pub fn missing(grid: &Grid, shape: &Shape) -> usize {
    let empty = |r: usize| {
        let y = shape.series.iter().flat_map(|s| s.cols.iter().copied());
        y.filter(move |&c| grid.cells[r][c].is_empty()).count()
            + usize::from(
                !shape.x_in_names
                    && x_text(grid, false, r).is_empty()
                    && !is_sample(grid, shape, r),
            )
    };
    let rows = data_rows(grid).into_iter().map(empty).sum::<usize>();
    // A row's name that is no X is empty, or it is another kind of row.
    let names = || {
        lacks_x(grid, true)
            .into_iter()
            .filter(|&r| x_text(grid, true, r).is_empty())
    };
    rows + if shape.x_in_names { names().count() } else { 0 }
}

/// Whether a row without an X is a standard curve's sample: no standard by
/// its name, and not among the standards.
fn is_sample(grid: &Grid, shape: &Shape, r: usize) -> bool {
    let among = || {
        let with = |r: &usize| grid.cells[*r][0].number().is_some();
        let rows = data_rows(grid);
        rows.iter().take_while(|x| **x < r).any(with)
            && rows.iter().skip_while(|x| **x <= r).any(with)
    };
    shape.kind == XyKind::Standard && !named_standard(grid, r) && !among()
}

/// The rows whose values are not used as they should be for want of an X,
/// said; none when every row has one, or is a standard curve's sample.
pub fn no_x(grid: &Grid, shape: &Shape) -> Option<String> {
    let rows: Vec<String> = lacks_x(grid, shape.x_in_names)
        .into_iter()
        .filter(|&r| !is_sample(grid, shape, r) && x_text(grid, shape.x_in_names, r).is_empty())
        .map(|r| place_of(grid, shape, r))
        .collect();
    super::words::no_x(&rows, shape.kind == XyKind::Standard)
}

/// A row in the page's words: its name when that isn't X, else its place.
fn place_of(grid: &Grid, shape: &Shape, r: usize) -> String {
    match grid.names[r].trim() {
        name if !name.is_empty() && !shape.x_in_names => name.to_string(),
        _ => format!("Row {}", r + 1),
    }
}

/// The rows with values whose X is no number, said: they are not used
/// (Q1665). None when there is none.
pub fn not_x(grid: &Grid, shape: &Shape) -> Option<String> {
    let rows: Vec<(String, String)> = lacks_x(grid, shape.x_in_names)
        .into_iter()
        .map(|r| (place_of(grid, shape, r), x_text(grid, shape.x_in_names, r)))
        .filter(|(_, x)| !x.is_empty())
        .collect();
    super::words::not_x(&rows, shape.kind == XyKind::Standard)
}

/// The values the request reads: (row, X if any, series, repeat, Y).
pub fn values(
    grid: &Grid,
    facts: &MeasureFacts,
) -> Vec<(String, Option<f64>, String, String, f64)> {
    let Some(shape) = facts.xy.as_ref().and_then(|x| read(grid, x)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for r in data_rows(grid) {
        let x = x_at(grid, &shape, r);
        // A sample's values are read; those of an X that is missing or no
        // number can't be.
        let sample = shape.kind == XyKind::Standard && x_text(grid, shape.x_in_names, r).is_empty();
        if x.is_none() && !sample {
            continue;
        }
        for s in &shape.series {
            for (i, &c) in s.cols.iter().enumerate() {
                if grid.left_out(Pos::new(r + 1, c + 1)).is_some() {
                    continue;
                }
                if let Some(v) = grid.cells[r][c].number() {
                    out.push((
                        row_label(grid, &shape, r),
                        x,
                        series_name(s),
                        s.reps[i].clone(),
                        v,
                    ));
                }
            }
        }
    }
    out
}

/// Why the fit can't run yet on an X and Y table.
pub fn waiting(facts: &MeasureFacts, grid: &Grid) -> Option<Waiting> {
    let x = facts.xy.as_ref()?;
    let Some(shape) = read(grid, x) else {
        return Some(Waiting::Empty);
    };
    let v = values(grid, facts);
    if v.is_empty() {
        return Some(Waiting::Empty);
    }
    let marks = open_marks(grid, &shape);
    if marks > 0 {
        return Some(Waiting::Marks(marks));
    }
    match shape.kind {
        XyKind::Line => {
            match facts.one_row_is.as_ref() {
                Some(k) if k.from == QuickFrom::Told => {
                    if k.value != OneRowIs::Sample {
                        return Some(Waiting::XyRows);
                    }
                }
                _ => return Some(Waiting::OneRow),
            }
            let rows = v.iter().filter(|r| r.1.is_some()).count();
            if rows < 3 {
                return Some(Waiting::Few("the rows".into()));
            }
        }
        XyKind::Standard => {
            if asks_repeat(&shape) {
                match x.repeat_is.as_ref() {
                    Some(k) if k.from == QuickFrom::Told => {
                        if k.value != XyRepeat::Wells {
                            return Some(Waiting::XyPlates);
                        }
                    }
                    _ => return Some(Waiting::XyRepeat),
                }
            }
            let mut stds: Vec<f64> = v.iter().filter_map(|r| r.1).filter(|&x| x > 0.0).collect();
            stds.sort_by(f64::total_cmp);
            stds.dedup();
            if stds.len() < 4 {
                return Some(Waiting::Few("the standards".into()));
            }
        }
        XyKind::Curve => {
            if asks_repeat(&shape)
                && x.repeat_is
                    .as_ref()
                    .is_none_or(|k| k.from != QuickFrom::Told)
            {
                return Some(Waiting::XyRepeat);
            }
            let need = match curve(facts) {
                Some(CurveModel::Dose5) => 6,
                Some(CurveModel::Dose4) => 5,
                Some(CurveModel::Line | CurveModel::LineLog | CurveModel::Saturating) => 3,
                _ => 4,
            };
            for s in &shape.series {
                let mut xs: Vec<f64> = v
                    .iter()
                    .filter(|r| r.2 == series_name(s))
                    .filter_map(|r| r.1)
                    .collect();
                xs.sort_by(f64::total_cmp);
                xs.dedup();
                if xs.len() < need {
                    return Some(Waiting::Few(series_name(s)));
                }
            }
        }
    }
    None
}

/// Whether a decay's start is each experiment's own 100: X starts at 0
/// and every repeat reads 100 there. Then the start is fixed, not fitted.
pub fn start_is_100(grid: &Grid, facts: &MeasureFacts) -> bool {
    let Some(shape) = facts.xy.as_ref().and_then(|x| read(grid, x)) else {
        return false;
    };
    let Some(&first) = data_rows(grid).first() else {
        return false;
    };
    let at_zero = x_at(grid, &shape, first) == Some(0.0);
    at_zero
        && shape.series.iter().all(|s| {
            s.cols.iter().all(|&c| {
                grid.cells[first][c]
                    .number()
                    .is_some_and(|v| (v - 100.0).abs() < 1e-9)
            })
        })
}

/// What a row is, for the words: people when the names say so.
pub fn row_words(grid: &Grid) -> (String, String) {
    let first = data_rows(grid)
        .first()
        .map(|&r| grid.names[r].trim().to_lowercase())
        .unwrap_or_default();
    if ["person", "patient", "donor", "subject", "participant"]
        .iter()
        .any(|w| first.starts_with(w))
    {
        ("person".into(), "people".into())
    } else {
        ("sample".into(), "samples".into())
    }
}

/// What the card and the header say of an X and Y table: how many X,
/// the series' names, the repeats, the rows without an X (a standard
/// curve's samples) and every row (of a line, those with an X and a Y).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Counts {
    pub xs: usize,
    pub series: Vec<String>,
    pub reps: usize,
    pub unknowns: usize,
    pub rows: usize,
}

pub fn counts(grid: &Grid, facts: &MeasureFacts) -> Option<Counts> {
    let x = facts.xy.as_ref()?;
    let shape = read(grid, x)?;
    let all_x = x_values(grid, &shape);
    let rows = if shape.kind == XyKind::Line {
        // The rows that the line goes through, as R counts them.
        values(grid, facts).len()
    } else {
        data_rows(grid).len()
    };
    // A standard curve's blank (X = 0) is not one of its standards.
    let xs = if shape.kind == XyKind::Standard {
        all_x.iter().filter(|x| **x > 0.0).count()
    } else {
        all_x.len()
    };
    Some(Counts {
        xs,
        series: shape
            .series
            .iter()
            .filter(|s| !s.name.is_empty())
            .map(|s| s.name.clone())
            .collect(),
        reps: shape.series.iter().map(|s| s.cols.len()).max().unwrap_or(0),
        unknowns: if shape.kind == XyKind::Standard {
            rows.saturating_sub(all_x.len() + worded(grid, false).len())
        } else {
            0
        },
        rows,
    })
}

/// What each repeat is, in the card's words: "One experiment, with both
/// cell lines in it", "A well of one plate".
pub fn repeat_label(answer: XyRepeat, kind: XyKind, series: &[String], thing: &str) -> String {
    match (answer, kind) {
        (XyRepeat::Wells, XyKind::Standard) => "A well of one plate".into(),
        (XyRepeat::Separate, XyKind::Standard) => "A separate plate or run".into(),
        (XyRepeat::Experiment, _) if series.len() > 1 => format!(
            "One experiment, with {} in it",
            super::words::every_series(series.len(), thing)
        ),
        (XyRepeat::Experiment, _) => "One experiment".into(),
        (XyRepeat::Separate, _) => "A separate experiment each time".into(),
        (XyRepeat::Wells, _) => "Wells of one experiment".into(),
    }
}

/// Why the curve was suggested, for the card.
pub fn curve_why(x_is: XIs, kind: XyKind) -> &'static str {
    match (kind, x_is) {
        (XyKind::Standard, _) => "suggested from the standards",
        (XyKind::Line, _) | (_, XIs::Measure) => "suggested: X is a measure, not a dose or a time",
        (_, XIs::Dose) => "suggested: X is a dose in tenfold steps",
        (_, XIs::Time) => "suggested: X is a time",
        (_, XIs::Standard) => "suggested from the standards",
    }
}

/// How many tests compare the curves of a request, as `stats.R` makes them:
/// each series of two experiments or more with the first, by its IC50 (its
/// half-life, its half-maximal X), or by every number that is fitted.
pub fn tests_made(spec: &XySpec) -> usize {
    let each = spec.combine.as_deref().is_none_or(|c| c == "each");
    let wells = spec.repeat_is == Some(XyRepeat::Wells);
    if spec.kind != XyKind::Curve || !each || wells || spec.compare.as_deref() == Some("none") {
        return 0;
    }
    let (bottom, top) = (
        usize::from(spec.fix_bottom.is_none()),
        usize::from(spec.fix_top.is_none()),
    );
    let others = match spec.model {
        Some(CurveModel::Dose5) => bottom + top + 2,
        Some(CurveModel::Dose4) => bottom + top + 1,
        Some(CurveModel::Dose3 | CurveModel::Decay | CurveModel::Rise) => bottom + top,
        Some(CurveModel::Saturating) => top,
        _ => return 0,
    };
    let every = spec.compare.as_deref() == Some("all");
    let numbers = if every { others + 1 } else { 1 };
    let twice = |s: &XySeries| s.reps.iter().any(|r| *r != s.reps[0]);
    match spec.series.split_first() {
        Some((first, rest)) if twice(first) => rest.iter().filter(|s| twice(s)).count() * numbers,
        _ => 0,
    }
}

/// The request for an X and Y table, once nothing waits.
pub fn compare_spec(
    file: &str,
    facts: &MeasureFacts,
    grid: &Grid,
    sandhill: &str,
) -> Option<CompareSpec> {
    if waiting(facts, grid).is_some() {
        return None;
    }
    let x = facts.xy.as_ref()?;
    let shape = read(grid, x)?;
    let model = curve(facts);
    let fix_top = x.fix_top.or_else(|| {
        (model == Some(CurveModel::Decay) && start_is_100(grid, facts)).then_some(100.0)
    });
    let (row_word, rows_word) = row_words(grid);
    let series: Vec<XySeries> = shape
        .series
        .iter()
        .map(|s| XySeries {
            name: series_name(s),
            columns: s.cols.iter().map(|c| grid.file_column(c + 1)).collect(),
            reps: s.reps.clone(),
        })
        .collect();
    let stem = stem(file);
    Some(CompareSpec {
        table: file.to_string(),
        groups: series.iter().map(|s| s.name.clone()).collect(),
        row_names: true,
        one_row_is: OneRowIs::Sample,
        compare: CompareWith::Control,
        control: None,
        pairs: Vec::new(),
        correction: None,
        compare_as: CompareAs::Differences,
        test: None,
        left_out: super::kept::asked(facts, grid),
        values_name: facts.values_name.as_ref().map(|v| v.value.clone()),
        unit: facts.unit.clone().filter(|u| !u.is_empty()),
        options: facts.options.clone(),
        output: None,
        figure: Some(CompareFigure {
            file: figure_file(&stem),
            format: "png".into(),
            width: 6.0,
            height: 4.5,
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
        xy: Some(XySpec {
            kind: shape.kind,
            header_lines: if shape.two_lines { 2 } else { 1 },
            x_column: if shape.x_in_names {
                0
            } else {
                grid.file_column(1)
            },
            // A curve's rows are named by their X; a line's and a
            // standard curve's by their names.
            names_column: (shape.kind != XyKind::Curve && grid.names_in_file).then_some(0),
            series,
            repeat_is: Some(repeat_is(facts).unwrap_or(XyRepeat::Experiment)),
            model,
            fix_bottom: x.fix_bottom,
            fix_top,
            combine: x.combine.clone(),
            compare: x.compare.clone(),
            correlation: x.correlation.clone(),
            dilution: (shape.kind == XyKind::Standard).then(|| x.dilution.unwrap_or(1.0)),
            weights: (shape.kind == XyKind::Standard && model != Some(CurveModel::StandardLine))
                .then(|| x.weights.as_ref().map_or(CurveWeights::Auto, |w| w.value)),
            x_name: Some(x.x_name.clone()),
            x_unit: (!x.x_unit.is_empty()).then(|| x.x_unit.clone()),
            row_word: (shape.kind == XyKind::Line).then_some(row_word),
            rows_word: (shape.kind == XyKind::Line).then_some(rows_word),
        }),
        survival: None,
        counts: None,
        as_groups: None,
    })
}

/// The figure's name under it: "Viability by dose", "HbA1c by mean
/// glucose", "Standard curve".
pub fn figure_label(facts: &MeasureFacts) -> String {
    let Some(x) = facts.xy.as_ref() else {
        return String::new();
    };
    let y = facts
        .values_name
        .as_ref()
        .map_or("Y".to_string(), |v| v.value.clone());
    match (x.kind, x.x_is.as_ref().map(|k| k.value)) {
        (XyKind::Standard, _) => "Standard curve".into(),
        (_, Some(XIs::Dose)) => format!("{y} by dose"),
        (_, Some(XIs::Time)) => format!("{y} by time"),
        _ => format!("{y} by {}", lower_first(&x.x_name)),
    }
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match (c.next(), s.chars().nth(1)) {
        (Some(f), Some(n)) if !n.is_uppercase() => f.to_lowercase().chain(c).collect(),
        _ => s.to_string(),
    }
}

/// XyFacts for a table picked as X and Y (New Table… or the layout card).
pub fn picked() -> XyFacts {
    XyFacts {
        picked: true,
        ..XyFacts::default()
    }
}

#[cfg(test)]
mod tests {
    use super::super::kept;
    use super::*;
    use crate::quick::measure::made_up::{
        DOCETAXEL, ENZA_DOSE, FLAT_BCA, FLAT_ELISA, HBA1C, IL6_ELISA, MYC_ACTD,
    };

    fn grid(text: &str) -> Grid {
        let mut g = Grid::new(3, 5);
        g.paste(text);
        g
    }

    #[test]
    fn the_drawings_tables_read_as_x_and_y() {
        // Docetaxel: the series over their repeats, X in the rows' names.
        let g = grid(DOCETAXEL);
        let s = shape(&g, false).expect("X and Y");
        // Pasted, X lands in the first column of numbers.
        assert!(s.two_lines && !s.x_in_names);
        assert_eq!(s.x_heading, "Docetaxel (nM)");
        assert_eq!(s.series.len(), 2);
        assert_eq!(s.series[1].name, "DU145");
        assert_eq!(s.series[1].cols, [4, 5, 6]);
        assert_eq!(guess_x(&g, &s), XIs::Dose);
        assert_eq!(suggest(&g, &s, XIs::Dose), CurveModel::Dose4);
        assert_eq!(guess_repeat(&s), XyRepeat::Experiment);
        // One series, X in the rows' names.
        let g = grid(ENZA_DOSE);
        let s = shape(&g, false).unwrap();
        assert!(
            !s.two_lines && s.series.len() == 1 && s.series[0].reps == ["Exp 1", "Exp 2", "Exp 3"]
        );
        // A time from 0 that falls: a decay, its start each experiment's 100.
        let g = grid(MYC_ACTD);
        let s = shape(&g, false).unwrap();
        assert_eq!(guess_x(&g, &s), XIs::Time);
        assert_eq!(suggest(&g, &s, XIs::Time), CurveModel::Decay);
        // A standard curve: samples without an X; the S suggests four numbers.
        let g = grid(IL6_ELISA);
        let s = shape(&g, false).unwrap();
        assert_eq!(s.kind, XyKind::Standard);
        assert_eq!(suggest(&g, &s, XIs::Standard), CurveModel::Standard4);
        assert_eq!(guess_repeat(&s), XyRepeat::Wells);
        // Change… says why the line is suggested: scatter lies on none.
        let straight = FLAT_BCA
            .replace("0.094\t0.100", "0.900\t0.900")
            .replace("0.098\t0.101", "0.700\t0.700")
            .replace("0.102\t0.107", "0.500\t0.500")
            .replace("0.093\t0.093", "0.300\t0.300")
            .replace("0.101\t0.108", "0.200\t0.200");
        for (table, line, why) in [
            (
                IL6_ELISA,
                false,
                "lie on no straight line and span 30-fold or more",
            ),
            (
                FLAT_ELISA,
                false,
                "lie on no straight line and span 30-fold or more",
            ),
            (
                FLAT_BCA,
                true,
                "span less than 30-fold, too little for an S",
            ),
            (&straight, true, "The standards lie on a straight line"),
        ] {
            let g = grid(table);
            let s = shape(&g, false).unwrap();
            let suggested = suggest(&g, &s, XIs::Standard) == CurveModel::StandardLine;
            assert_eq!(suggested, line, "{table}");
            assert!(suggested_why(&g, &s).contains(why), "{table}");
        }
        // Two measures are X and Y only when picked; groups side by side
        // never are.
        let g = grid(HBA1C);
        assert!(shape(&g, false).is_none());
        assert_eq!(shape(&g, true).unwrap().kind, XyKind::Line);
        let side = grid("\tVehicle\tR1881\nExp 1\t1\t2\nExp 2\t3\t4\nExp 3\t2\t5");
        assert!(shape(&side, false).is_none());
    }

    #[test]
    fn the_curve_waits_for_each_repeat_then_asks_the_engine() {
        let mut g = grid(DOCETAXEL);
        let mut f = MeasureFacts::new(Vec::new(), true, true);
        assert!(follow(&mut f, &g));
        let x = f.xy.clone().unwrap();
        assert_eq!((x.x_name.as_str(), x.x_unit.as_str()), ("Docetaxel", "nM"));
        assert_eq!(x.series_name, "Cell line");
        assert_eq!(f.groups.value, ["PC-3", "DU145"]);
        assert_eq!(waiting(&f, &g), Some(Waiting::XyRepeat));
        f.xy.as_mut().unwrap().repeat_is = Some(Known::told(XyRepeat::Experiment));
        assert_eq!(waiting(&f, &g), None);
        let spec = compare_spec("tables/docetaxel.tsv", &f, &g, "0.1.0").unwrap();
        let xy = spec.xy.unwrap();
        assert_eq!((xy.header_lines, xy.x_column), (2, 1));
        assert_eq!(xy.series[1].columns, [5, 6, 7]);
        assert_eq!(xy.model, Some(CurveModel::Dose4));
        // A value left out is keyed as the engine reads it.
        assert!(kept::leave_out(
            &mut f,
            &mut g,
            Pos::new(2, 5),
            "bubble".into()
        ));
        let left = kept::asked(&f, &g)[0].clone();
        assert_eq!(
            (left.row.as_str(), left.group.as_str()),
            ("0.1", "DU145 · Exp 1")
        );
        // MYC: the start fixed at 100, as every experiment reads it at 0.
        let g = grid(MYC_ACTD);
        let mut f = MeasureFacts::new(Vec::new(), true, true);
        follow(&mut f, &g);
        f.xy.as_mut().unwrap().repeat_is = Some(Known::told(XyRepeat::Experiment));
        let spec = compare_spec("tables/myc.tsv", &f, &g, "0.1.0").unwrap();
        assert_eq!(spec.xy.unwrap().fix_top, Some(100.0));
    }

    #[test]
    fn a_line_asks_what_one_row_is_and_a_standard_curve_its_wells() {
        let g = grid(HBA1C);
        let mut f = MeasureFacts::new(Vec::new(), true, true);
        f.xy = Some(picked());
        follow(&mut f, &g);
        assert_eq!(f.xy.as_ref().unwrap().kind, XyKind::Line);
        assert_eq!(waiting(&f, &g), Some(Waiting::OneRow));
        f.one_row_is = Some(Known::told(OneRowIs::Sample));
        let spec = compare_spec("tables/hba1c.tsv", &f, &g, "0.1.0").unwrap();
        let xy = spec.xy.unwrap();
        assert_eq!((xy.x_column, xy.names_column), (1, Some(0)));
        assert_eq!(xy.rows_word.as_deref(), Some("people"));
        let g = grid(IL6_ELISA);
        let mut f = MeasureFacts::new(Vec::new(), true, true);
        follow(&mut f, &g);
        assert_eq!(waiting(&f, &g), Some(Waiting::XyRepeat));
        f.xy.as_mut().unwrap().repeat_is = Some(Known::told(XyRepeat::Separate));
        assert_eq!(waiting(&f, &g), Some(Waiting::XyPlates));
        f.xy.as_mut().unwrap().repeat_is = Some(Known::told(XyRepeat::Wells));
        f.xy.as_mut().unwrap().dilution = Some(2.0);
        let spec = compare_spec("tables/il6.tsv", &f, &g, "0.1.0").unwrap();
        assert_eq!(spec.xy.unwrap().dilution, Some(2.0));
    }
}

#[cfg(test)]
mod reply_tests {
    use super::super::made_up;
    use sandhill_proto::{CurveModel, GroupResult};

    /// The engine's own answers on the drawings' tables read into the
    /// app's result: the curve's numbers, the line's, the standard
    /// curve's samples.
    #[test]
    fn the_engines_replies_read_into_the_result() {
        let read = |r: sandhill_proto::QuickResult| -> GroupResult {
            serde_json::from_value(r.facts).expect("a result")
        };
        let d = read(made_up::docetaxel_reply()).xy.unwrap();
        assert_eq!(d.model, Some(CurveModel::Dose4));
        assert_eq!(d.guesses, ["DU145"]);
        assert!((d.comparisons[0].ratio.unwrap() - 12.5).abs() < 1.0);
        let e = read(made_up::enza_dose_reply()).xy.unwrap();
        assert!(e.comparisons.is_empty());
        let ic = e.params.iter().find(|p| p.parameter == "ic50").unwrap();
        assert!((ic.estimate.unwrap() - 2.3).abs() < 0.1);
        let l = read(made_up::hba1c_reply()).xy.unwrap().line.unwrap();
        assert!((l.slope.unwrap() - 0.64).abs() < 0.01 && l.n == Some(24));
        let s = read(made_up::il6_elisa_reply()).xy.unwrap();
        assert_eq!(s.unknowns.len(), 8);
        assert_eq!(s.suggested, Some(CurveModel::Standard4));
        assert_eq!(
            s.unknowns.iter().filter(|u| u.status == "inside").count(),
            6
        );
        let m = read(made_up::myc_actd_reply()).xy.unwrap();
        let hl = m
            .params
            .iter()
            .find(|p| p.parameter == "half_life")
            .unwrap();
        assert!((hl.estimate.unwrap() - 22.0).abs() < 1.0);
    }
}
