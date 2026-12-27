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

use sandhill_proto::{
    CompareAs, CompareFigure, CompareSpec, CompareWith, CurveModel, Known, MeasureFacts, OneRowIs,
    QuickFrom, XIs, XyFacts, XyKind, XyRepeat, XySeries, XySpec,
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
/// was picked: a curve. Rows named in words, X in the first column of
/// numbers and some rows without one: a standard curve. Two measures of
/// the same rows are X and Y only when picked.
pub fn shape(grid: &Grid, picked: bool) -> Option<Shape> {
    if grid.cols() < 1 || grid.no_values() {
        return None;
    }
    let two = two_lines(grid);
    let rows = data_rows(grid);
    if rows.is_empty() {
        return None;
    }
    let names_x: Vec<f64> = rows
        .iter()
        .filter_map(|&r| number(&grid.names[r]))
        .collect();
    let unnamed = rows.iter().all(|&r| grid.names[r].trim().is_empty());
    let col0_x: Vec<f64> = rows
        .iter()
        .filter_map(|&r| grid.cells[r].first().and_then(|c| c.number()))
        .collect();
    let x_in_names = names_x.len() == rows.len() && names_x.len() >= 3;
    let x_in_col0 = !x_in_names
        && unnamed
        && grid.cols() >= 2
        && col0_x.len() == rows.len()
        && col0_x.len() >= 3;
    if x_in_names || x_in_col0 {
        let xs = if x_in_names { &names_x } else { &col0_x };
        let up = xs.windows(2).all(|w| w[1] > w[0]);
        let down = xs.windows(2).all(|w| w[1] < w[0]);
        if !picked && (!(up || down) || xs.len() < 4) {
            return None;
        }
        let from = usize::from(x_in_col0);
        let used: Vec<usize> = (from..grid.cols())
            .filter(|&c| {
                rows.iter()
                    .any(|&r| !grid.cells[r][c].text.trim().is_empty())
            })
            .collect();
        let series = if two {
            let names = carried(grid, from);
            let mut out: Vec<Series> = Vec::new();
            for &c in &used {
                let name = names[c].clone();
                let rep = grid.cells[0][c].text.trim().to_string();
                match out.iter_mut().find(|s| s.name == name) {
                    Some(s) => {
                        s.cols.push(c);
                        s.reps.push(rep);
                    }
                    None => out.push(Series {
                        name,
                        cols: vec![c],
                        reps: vec![rep],
                    }),
                }
            }
            out
        } else {
            vec![Series {
                name: String::new(),
                cols: used.clone(),
                reps: used
                    .iter()
                    .map(|&c| grid.groups[c].trim().to_string())
                    .collect(),
            }]
        };
        let x_heading = match (two, x_in_names) {
            (true, true) => grid.names[0].trim().to_string(),
            (true, false) => grid.cells[0][0].text.trim().to_string(),
            (false, true) => grid.names_head.trim().to_string(),
            (false, false) => grid.groups[0].trim().to_string(),
        };
        return Some(Shape {
            two_lines: two,
            x_in_names,
            x_heading,
            series,
            kind: XyKind::Curve,
        });
    }
    if grid.cols() < 2 || two {
        return None;
    }
    let with_x = rows
        .iter()
        .filter(|&&r| grid.cells[r][0].number().is_some())
        .count();
    let without_x = rows
        .iter()
        .filter(|&&r| {
            grid.cells[r][0].text.trim().is_empty()
                && grid.cells[r][1..].iter().any(|c| !c.text.trim().is_empty())
        })
        .count();
    let standard = with_x >= 4 && without_x >= 1;
    if !picked && !standard {
        return None;
    }
    let used: Vec<usize> = (1..grid.cols())
        .filter(|&c| {
            rows.iter()
                .any(|&r| !grid.cells[r][c].text.trim().is_empty())
        })
        .collect();
    Some(Shape {
        two_lines: false,
        x_in_names: false,
        x_heading: grid.groups[0].trim().to_string(),
        series: vec![Series {
            name: String::new(),
            cols: used.clone(),
            reps: used
                .iter()
                .map(|&c| grid.groups[c].trim().to_string())
                .collect(),
        }],
        kind: if standard {
            XyKind::Standard
        } else {
            XyKind::Line
        },
    })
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

/// What X is: a standard curve's standards; a time when its heading says
/// so or it starts at 0 in even steps; a dose when it goes up in steps of
/// at least twice over 30-fold or more; else another measure.
pub fn guess_x(grid: &Grid, shape: &Shape) -> XIs {
    match shape.kind {
        XyKind::Standard => return XIs::Standard,
        XyKind::Line => return XIs::Measure,
        XyKind::Curve => {}
    }
    let (_, unit) = heading(&shape.x_heading);
    if ["min", "h", "days", "s", "sec", "hours", "minutes"].contains(&unit.as_str()) {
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
            let n = s.len() as f64;
            if n < 3.0 {
                return CurveModel::Standard4;
            }
            let mx = s.iter().map(|p| p.0).sum::<f64>() / n;
            let my = s.iter().map(|p| p.1).sum::<f64>() / n;
            let sxy: f64 = s.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
            let sxx: f64 = s.iter().map(|p| (p.0 - mx).powi(2)).sum();
            let syy: f64 = s.iter().map(|p| (p.1 - my).powi(2)).sum();
            let r2 = if sxx > 0.0 && syy > 0.0 {
                sxy * sxy / (sxx * syy)
            } else {
                0.0
            };
            let pos: Vec<f64> = s.iter().map(|p| p.0).filter(|&x| x > 0.0).collect();
            let span = pos.iter().cloned().fold(f64::MIN, f64::max)
                / pos.iter().cloned().fold(f64::MAX, f64::min);
            if r2 >= 0.995 || span < 30.0 {
                CurveModel::StandardLine
            } else {
                CurveModel::Standard4
            }
        }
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
    let Some(shape) = shape(grid, x.picked) else {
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

/// Cells among the numbers that aren't numbers and aren't left out.
pub fn open_marks(grid: &Grid) -> usize {
    let first = if two_lines(grid) { 2 } else { 1 };
    grid.marks()
        .iter()
        .filter(|(pos, _, _)| pos.row >= first && grid.left_out(*pos).is_none())
        .count()
}

/// The empty cells where a row has a place for a number: under each repeat,
/// and X of two measures (a standard curve's samples have none).
pub fn missing(grid: &Grid, shape: &Shape) -> usize {
    let x = (shape.kind == XyKind::Line).then_some(0);
    let y = shape.series.iter().flat_map(|s| s.cols.iter().copied());
    let places: Vec<usize> = x.into_iter().chain(y).collect();
    let empty = |r: usize| places.iter().filter(move |&&c| grid.cells[r][c].is_empty());
    data_rows(grid).into_iter().map(|r| empty(r).count()).sum()
}

/// The values the request reads: (row, X if any, series, repeat, Y).
pub fn values(
    grid: &Grid,
    facts: &MeasureFacts,
) -> Vec<(String, Option<f64>, String, String, f64)> {
    let Some(shape) = shape(grid, facts.xy.as_ref().is_some_and(|x| x.picked)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for r in data_rows(grid) {
        let x = x_at(grid, &shape, r);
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
    let Some(shape) = shape(grid, x.picked) else {
        return Some(Waiting::Empty);
    };
    let v = values(grid, facts);
    if v.is_empty() {
        return Some(Waiting::Empty);
    }
    let marks = open_marks(grid);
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
    let Some(shape) = shape(grid, facts.xy.as_ref().is_some_and(|x| x.picked)) else {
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
/// curve's samples) and every row.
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
    let shape = shape(grid, x.picked)?;
    let all_x = x_values(grid, &shape);
    let rows = data_rows(grid).len();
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
            rows.saturating_sub(all_x.len())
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
            "One experiment, with {} {} in it",
            if series.len() == 2 { "both" } else { "every" },
            if thing.is_empty() {
                "series".to_string()
            } else {
                super::words::lower_plural(thing)
            }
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
    let shape = shape(grid, x.picked)?;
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
    use crate::quick::measure::made_up::{DOCETAXEL, ENZA_DOSE, HBA1C, IL6_ELISA, MYC_ACTD};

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
