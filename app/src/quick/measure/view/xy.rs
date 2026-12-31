//! X and Y, as drawn and approved (Q1173–Q1180): Your numbers
//! (`p3-xy-table`): the layout cards with X and Y picked, the grid, and
//! what each repeat (or one row) is, asked as always; Fit a curve (the
//! first round's `dose-response`, `p3-two-curves`, `p3-decay`), Fit a line
//! (`p3-line`) and Read off a standard curve (`p3-standard-curve`), each
//! with the sentence, the figure beside the grid, the numbers in a table
//! and the checks; and Change… (`p3-curve-choose`).

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    CurveModel, CurveWeights, OneRowIs, QuickFrom, XIs, XyComparison, XyFacts, XyKind, XyParam,
    XyRepeat, XyResult,
};

use super::table::{Width::*, table};
use super::{
    Actions, PageData, beside_notes, check, choice, dimmed, figure_cell_wide, grid_column, left,
    note, notes, prose, tag, title, track,
};
use crate::guide::figures;
use crate::look;
use crate::quick::guided::view::{bold, column, t};
use crate::quick::measure::grid::Grid;
use crate::quick::measure::spec::{self, Waiting};
use crate::quick::measure::two_way;
use crate::quick::measure::xy as model;
use crate::quick::measure::{ChooseDraft, MeasureUi, Outcome, Panel, XyDraft, words};
use crate::quick::view::{field, gp, line, pill, small_button};
use crate::welcome::widgets::Kind;

fn xy(d: &PageData) -> XyFacts {
    d.facts.xy.clone().unwrap_or_default()
}

fn x_is(x: &XyFacts) -> XIs {
    x.x_is.as_ref().map_or(XIs::Measure, |k| k.value)
}

/// "doses", "times", "standards", "values of X".
fn x_words(x: &XyFacts) -> (&'static str, &'static str) {
    match x_is(x) {
        XIs::Dose => ("dose", "doses"),
        XIs::Time => ("time", "times"),
        XIs::Standard => ("standard", "standards"),
        XIs::Measure => ("value", "values"),
    }
}

/// A number as the Guides write it, two significant digits kept (0.70).
fn num(v: f64) -> String {
    words::num(v)
}

/// `d` significant digits, a trailing zero kept (2.9, 0.70, 13; 99.5,
/// 0.610), as the drawings write them.
fn sig(v: f64, d: i32) -> String {
    if !v.is_finite() {
        return "—".into();
    }
    words::sig_kept(v, d)
}

fn sig2(v: f64) -> String {
    sig(v, 2)
}

// ---- Your numbers ---------------------------------------------------------------

/// Your numbers' first line: "48 numbers: 8 doses in the first column,
/// then 2 cell lines, each with 3 repeats side by side."
fn numbers_prose(x: &XyFacts, grid: &Grid, facts: &sandhill_proto::MeasureFacts) -> String {
    let Some(shape) = model::read(grid, x) else {
        return "Type or paste X in the first column, then each series' values beside it.".into();
    };
    let values = model::values(grid, facts).len();
    let rows = model::x_values(grid, &shape).len();
    let (one, many) = x_words(x);
    match shape.kind {
        XyKind::Line => format!(
            "{}: {}, each with {} and {}. A straight line says how much one changes with the other; the correlation, how closely they go together.",
            words::plural(values + rows, "number", "numbers"),
            words::plural(rows, "row", "rows"),
            x.x_name.to_lowercase(),
            facts
                .values_name
                .as_ref()
                .map_or("Y".to_string(), |v| v.value.clone())
        ),
        XyKind::Standard => {
            let c = model::counts(grid, facts).unwrap_or_default();
            format!(
                "{} with their concentration, {} without one: the samples, read off the standards’ curve. Each has {} side by side.",
                words::plural(c.xs, "standard", "standards"),
                words::plural(c.unknowns, "row", "rows"),
                words::plural(shape.series[0].cols.len(), "well", "wells")
            )
        }
        XyKind::Curve => {
            let xs = model::x_values(grid, &shape).len();
            let series = shape.series.len();
            let reps = shape.series.iter().map(|s| s.cols.len()).max().unwrap_or(0);
            let then = if series > 1 {
                let thing = if x.series_name.is_empty() {
                    ("series".to_string(), "series".to_string())
                } else {
                    (
                        x.series_name.to_lowercase(),
                        words::lower_plural(&x.series_name),
                    )
                };
                format!(
                    "then {}, each with {} side by side",
                    words::plural(series, &thing.0, &thing.1),
                    words::plural(reps, "repeat", "repeats")
                )
            } else {
                format!(
                    "then {} side by side",
                    words::plural(reps, "repeat", "repeats")
                )
            };
            format!(
                "{}: {} in the first column, {then}. A column of Y alone, with no repeats, is one series.",
                words::plural(values, "number", "numbers"),
                words::plural(xs, one, many)
            )
        }
    }
}

/// What each repeat is (a curve's or a standard curve's), or what one row
/// is (a line's): the answers the engine can take, the guess waiting.
fn question_box(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> Option<View> {
    let p = gp();
    let x = xy(d);
    let grid = ui.grid.get_untracked();
    let shape = model::read(&grid, &x)?;
    let mut q = view()
        .gap(px(look::GAP_6))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .bg(look::liquid::washed(p.chrome))
        .max_w(px(780.0))
        .test_id("measure-xy-question");
    if shape.kind == XyKind::Line {
        let known = d.facts.one_row_is.clone();
        let guessed = known
            .as_ref()
            .is_none_or(|k| k.from == QuickFrom::Suggested);
        let picked = known.as_ref().map(|k| k.value);
        let (row_word, rows_word) = {
            let first = model::data_rows(&grid)
                .first()
                .map(|&r| grid.names[r].to_lowercase())
                .unwrap_or_default();
            if first.starts_with("person") || first.starts_with("patient") {
                ("person", "people")
            } else {
                ("sample", "samples")
            }
        };
        q = q.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(bold("What is one row?"))
                .child(guessed.then(|| tag("Guess"))),
        );
        for (answer, title_, detail) in [
            (
                OneRowIs::Sample,
                format!("A separate {row_word} each time"),
                format!("Each row counts once: the line and the correlation use the {} as they are.", rows_word),
            ),
            (
                OneRowIs::Repeat,
                "The same one again, in several rows".to_string(),
                "Each must be one row: the same one twice would count twice. Average each one's rows first.".to_string(),
            ),
        ] {
            let pick = a.one_row.clone();
            q = q.child(choice(
                picked == Some(answer),
                &title_,
                &detail,
                Some(Rc::new(move || pick(answer))),
                &format!("measure-xy-row-{answer:?}").to_lowercase(),
            ));
        }
        if guessed && let Some(guess) = picked {
            let confirm = a.one_row.clone();
            q = q.child(confirm_row(
                "Sandhill guesses the first because each row has its own name.".into(),
                Rc::new(move || confirm(guess)),
            ));
        }
        return Some(q);
    }
    let known = x.repeat_is.clone();
    let guessed = known
        .as_ref()
        .is_none_or(|k| k.from == QuickFrom::Suggested);
    let picked = known.as_ref().map(|k| k.value);
    q = q.child(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_6))
            .child(bold("What is each repeat?"))
            .child(guessed.then(|| tag("Guess"))),
    );
    let reps: Vec<String> = {
        let mut out: Vec<String> = Vec::new();
        for r in shape.series.iter().flat_map(|s| s.reps.iter()) {
            if !out.contains(r) {
                out.push(r.clone());
            }
        }
        out
    };
    let series = shape.series.len();
    let all = words::every_series(series, &x.series_name);
    let thing = if x.series_name.is_empty() {
        "series".to_string()
    } else {
        words::lower_plural(&x.series_name)
    };
    let answers: Vec<(XyRepeat, String, String)> = if shape.kind == XyKind::Standard {
        vec![
            (
                XyRepeat::Wells,
                "A well of the same plate".into(),
                "Each row's wells are averaged, then read off the plate's own standards.".into(),
            ),
            (
                XyRepeat::Separate,
                "A separate plate or run".into(),
                "Each plate needs its own standards: make a table for each plate.".into(),
            ),
        ]
    } else {
        vec![
            (
                XyRepeat::Experiment,
                if series > 1 {
                    format!("One experiment, with {all} in it")
                } else {
                    "One experiment".to_string()
                },
                format!(
                    "{} say which: a curve is fitted to each experiment, then the {} put together, so n is {}.{}",
                    words::span(&reps),
                    words::plural(reps.len(), "experiment", "experiments")
                        .split_once(' ')
                        .map_or(String::new(), |(n, _)| n.to_string()),
                    reps.len(),
                    if series > 1 {
                        format!(" The {thing} are compared inside each experiment.")
                    } else {
                        String::new()
                    }
                ),
            ),
            (
                XyRepeat::Separate,
                "A separate experiment each time, nothing shared".into(),
                format!(
                    "Each column its own experiment: curves fitted and put together the same way{}.",
                    if series > 1 {
                        format!(", the {thing} compared as separate experiments")
                    } else {
                        String::new()
                    }
                ),
            ),
            (
                XyRepeat::Wells,
                "Wells of one experiment".into(),
                format!(
                    "Averaged at each {}: one curve{}, from one experiment. Its interval then says how well the curve fits, not whether it comes back.",
                    x_words(&x).0,
                    if series > 1 { " for each" } else { "" }
                ),
            ),
        ]
    };
    for (answer, title_, detail) in answers {
        let pick = a.xy_repeat.clone();
        q = q.child(choice(
            picked == Some(answer),
            &title_,
            &detail,
            Some(Rc::new(move || pick(answer))),
            &format!("measure-xy-repeat-{answer:?}").to_lowercase(),
        ));
    }
    if guessed && let Some(guess) = picked {
        let why = match (shape.kind, guess) {
            (XyKind::Standard, _) => {
                "Sandhill guesses the first because the columns are named as wells.".to_string()
            }
            (_, XyRepeat::Experiment) => format!(
                "Sandhill guesses the first because the repeats are named {}{}.",
                words::span(&reps),
                if series > 1 {
                    format!(" under {all}")
                } else {
                    String::new()
                }
            ),
            (_, XyRepeat::Wells) => {
                "Sandhill guesses the third because the repeats are named as wells.".into()
            }
            _ => "Sandhill guesses the second because the repeats' names say nothing else.".into(),
        };
        let confirm = a.xy_repeat.clone();
        q = q.child(confirm_row(why, Rc::new(move || confirm(guess))));
    }
    Some(q)
}

fn confirm_row(why: String, confirm: Rc<dyn Fn()>) -> View {
    let p = gp();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .child(line(why, p.muted).flex_1().min_w(px(0.0)))
        .child(
            small_button("That Is Right", Kind::Primary, true, move || confirm())
                .test_id("measure-that-is-right"),
        )
}

fn asks(d: &PageData, grid: &Grid) -> bool {
    if d.asking {
        return true;
    }
    matches!(
        spec::waiting(&d.facts, grid),
        Some(Waiting::XyRepeat | Waiting::OneRow | Waiting::XyRows | Waiting::XyPlates)
    )
}

pub(super) fn numbers_body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let pd = d.clone();
    let head = column()
        .gap(px(look::GAP_4))
        .child(title("Your numbers"))
        .child(
            ui.grid
                .with_untracked(|g| super::layout_cards(a, &d.facts, g)),
        )
        .child(dynamic(move || {
            let x = xy(&pd);
            prose(ui.grid.with(|g| numbers_prose(&x, g, &pd.facts)))
        }));
    let mut results = column()
        .gap(px(look::GAP_8))
        .pt(px(look::GAP_6))
        .child(grid_column(d, a, ui));
    if ui.grid.with_untracked(|g| !g.no_values() && asks(d, g)) {
        results = results.children(question_box(d, a, ui));
    }
    let (nd, na) = (d.clone(), a.clone());
    let notes_view = view().child(dynamic(move || numbers_notes(&nd, &na, ui)));
    beside_notes(d.beside, head, results, notes_view)
}

fn numbers_notes(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let x = xy(d);
    let (waiting, values, missing, no_x, not_x, xs, kind) = ui.grid.with(|g| {
        let shape = model::read(g, &x);
        (
            spec::waiting(&d.facts, g),
            model::values(g, &d.facts).len(),
            shape.as_ref().map_or(0, |s| model::missing(g, s)),
            shape.as_ref().and_then(|s| model::no_x(g, s)),
            shape.as_ref().and_then(|s| model::not_x(g, s)),
            shape
                .as_ref()
                .map(|s| model::x_values(g, s))
                .unwrap_or_default(),
            shape.map_or(XyKind::Curve, |s| s.kind),
        )
    });
    let mut warnings = Vec::new();
    match waiting {
        Some(Waiting::XyRepeat) => warnings.push(check(
            if kind == XyKind::Standard {
                "What each well is decides how the samples are read, and only you know it. Answer it under the table."
            } else {
                "What each repeat is decides what n is and how the series are compared, and only you know it. Answer it under the table."
            },
            true,
        )),
        Some(Waiting::OneRow) => warnings.push(check(
            "What one row is decides what each value counts for, and only you know it. Answer it under the table.",
            true,
        )),
        Some(ref w @ (Waiting::XyRows | Waiting::XyPlates)) => {
            warnings.push(check(words::waiting_footer(w), true))
        }
        _ => {}
    }
    warnings.extend(not_x.map(|said| check(said, true)));
    if let Some(said) = no_x {
        let samples = match kind {
            XyKind::Line => {
                " Samples to read off a standard curve have none: Change… has that curve."
            }
            _ => "",
        };
        warnings.push(check(format!("{said}{samples}"), true));
    }
    let mut oks = vec![check(
        format!("{}.", words::read_and_missing(values, missing)),
        false,
    )];
    let lo = xs.iter().cloned().fold(f64::INFINITY, f64::min);
    let hi = xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let unit = if x.x_unit.is_empty() {
        String::new()
    } else {
        format!(" {}", x.x_unit)
    };
    let curve = model::curve(&d.facts).map_or("", |c| c.label());
    match x_is(&x) {
        XIs::Dose => oks.push(check(
            format!(
                "X goes up in tenfold steps ({} to {}{unit}): a dose, drawn on a tenfold axis. {} is the curve suggested; Change… has the others.",
                num(lo),
                num(hi),
                curve.split(" (").next().unwrap_or(curve)
            ),
            false,
        )),
        XIs::Time => oks.push(check(
            format!(
                "X is a time ({} to {}{unit}): {} is the curve suggested; Change… has the others.",
                num(lo),
                num(hi),
                curve.to_lowercase()
            ),
            false,
        )),
        XIs::Standard => oks.push(check(
            format!(
                "The standards run from {} to {}{unit}; {} is suggested from them (Change… has the other).",
                num(lo.max(0.0)),
                num(hi),
                curve.to_lowercase()
            ),
            false,
        )),
        XIs::Measure => oks.push(check(
            "X is another measure of the same rows: a straight line and the correlation.",
            false,
        )),
    }
    if let Some(v) = d.facts.values_name.as_ref() {
        oks.push(check(
            format!(
                "Y is {}{}.",
                v.value.to_lowercase(),
                d.facts
                    .unit
                    .as_ref()
                    .filter(|u| !u.is_empty())
                    .map_or(String::new(), |u| format!(", {u}"))
            ),
            false,
        ));
    }
    oks.extend(ui.grid.with(|g| left::left_notes(&d.facts, g, a)));
    let look_at = match kind {
        XyKind::Curve => "the first column. Sandhill takes it as X because it has no series over it and its numbers only go up. A time in the first column (0, 15, 30 minutes) suggests a rise or decay instead.".to_string(),
        XyKind::Line => "the two columns. The first is X; the line says how much the second changes with it.".to_string(),
        XyKind::Standard => "the rows with no concentration: they are the samples, read off the standards' curve.".to_string(),
    };
    notes(warnings, oks, Some(look_at))
}

// ---- The result ---------------------------------------------------------------------

/// A dose curve's ends that its doses do not reach: the series, its top or
/// bottom, and whether that is at the highest doses. A result from before 29
/// December 2026 says only which series. Of a saturating curve, a half-maximal X
/// beyond the highest X and the plateau with it.
fn guessed(r: &XyResult) -> Vec<(&str, &str, bool)> {
    let said = r.params.iter().filter(|p| !p.guess.is_empty());
    let said: Vec<_> = said
        .map(|p| {
            let highest = p.guess == "highest";
            (p.series.as_str(), p.parameter.as_str(), highest)
        })
        .collect();
    if said.is_empty() {
        let before = r.guesses.iter();
        before.map(|s| (s.as_str(), "bottom", true)).collect()
    } else {
        said
    }
}

/// What each number of a curve is, for its table; `rises`: its top is at the
/// highest doses.
fn what_it_is(
    p: &XyParam,
    x: &XyFacts,
    y_unit: &str,
    rises: bool,
    model: Option<CurveModel>,
) -> String {
    let each = if p.each.contains(',') {
        format!(
            "; {} in the {}",
            p.each,
            if p.each.matches(',').count() == 2 {
                "three"
            } else {
                "experiments"
            }
        )
    } else {
        String::new()
    };
    let end = match p.parameter.as_str() {
        "top" if rises => "bottom",
        "bottom" if rises => "top",
        other => other,
    };
    let unit = if y_unit.is_empty() {
        String::new()
    } else {
        format!(", {y_unit}")
    };
    match (end, model) {
        ("top", Some(CurveModel::Rise | CurveModel::Saturating)) => {
            return format!("where it levels off{unit}");
        }
        ("bottom", Some(CurveModel::Rise)) => return format!("at time 0{unit}"),
        ("half_life", Some(CurveModel::Rise)) => {
            return format!("the time to rise halfway to the plateau{each}");
        }
        ("slope", Some(CurveModel::Line)) => return "how much Y changes with 1 more of X".into(),
        ("slope", Some(CurveModel::LineLog)) => {
            return "how much Y changes with 10 times the dose".into();
        }
        ("intercept", Some(CurveModel::LineLog)) => return "the line at a dose of 1".into(),
        _ => {}
    }
    match end {
        "top" if x_is(x) == XIs::Time && p.fixed => "time 0, each experiment’s own 100".into(),
        "top" if x_is(x) == XIs::Time => format!("at time 0{unit}"),
        "top" => format!("with no {} at all{unit}", x_words(x).0),
        "bottom" if x_is(x) == XIs::Time => "what is left once the fall is over".into(),
        "bottom" => format!("at the highest {}{unit}", x_words(x).1),
        "ic50" => format!("the {} halfway between top and bottom{each}", x_words(x).0),
        "slope" => "how steep it is; 1 is the usual".into(),
        "asym" => "how much steeper one side is; 1 is the same on both".into(),
        "half_life" => format!("the time to fall halfway to the floor{each}"),
        "half" => format!("the X where it reaches half its plateau{each}"),
        "intercept" => "the line at X = 0".into(),
        _ => String::new(),
    }
}

/// A curve's number's name: a decay starts at its top and falls to a
/// floor; a rise starts at its bottom and rises to a plateau.
fn param_name(p: &str, model: Option<CurveModel>) -> &'static str {
    match (p, model) {
        ("top", Some(CurveModel::Decay)) => "Start",
        ("bottom", Some(CurveModel::Decay)) => "Floor",
        ("top", Some(CurveModel::Rise)) => "Plateau",
        ("bottom", Some(CurveModel::Rise)) => "Start",
        ("top", Some(CurveModel::Saturating)) => "Plateau",
        ("top", _) => "Top",
        ("bottom", _) => "Bottom",
        ("ic50", _) => "IC50",
        ("slope", _) => "Slope",
        ("asym", _) => "Asymmetry",
        ("half_life", _) => "Half-life",
        ("half", _) => "Half-maximal X",
        ("intercept", _) => "Intercept",
        _ => "",
    }
}

/// A number of the curve as the drawings write it: IC50s and half-lives
/// to two digits with X's unit, the ends to three (a decay's to two) with
/// Y's per cent, the slope to three.
fn value_of(p: &XyParam, unit: &str, y_unit: &str, model: Option<CurveModel>) -> String {
    let v = p.estimate.unwrap_or(f64::NAN);
    let per = if y_unit.starts_with('%') { "%" } else { "" };
    let ends = if matches!(model, Some(CurveModel::Decay | CurveModel::Rise)) {
        2
    } else {
        3
    };
    match p.parameter.as_str() {
        "ic50" | "half_life" | "half" => format!("{}{unit}", sig2(v)),
        "top" | "bottom" if p.fixed => format!("{}{per}", words::num(v)),
        "top" | "bottom" => format!("{}{per}", sig(v, ends)),
        _ => sig(v, 3),
    }
}

fn interval_of(p: &XyParam, model: Option<CurveModel>) -> String {
    let ends = if matches!(model, Some(CurveModel::Decay | CurveModel::Rise)) {
        2
    } else {
        3
    };
    match (p.low, p.high, p.fixed) {
        (_, _, true) => "fixed".into(),
        (Some(lo), Some(hi), _) => match p.parameter.as_str() {
            "ic50" | "half_life" | "half" => format!("{} to {}", sig2(lo), sig2(hi)),
            "top" | "bottom" => format!("{} to {}", sig(lo, ends), sig(hi, ends)),
            _ => format!("{} to {}", sig(lo, 3), sig(hi, 3)),
        },
        _ => String::new(),
    }
}

/// In place of an IC50 or a half-life that the values don't tell.
const NOT_GIVEN: &str = "not given";

/// A curve's numbers: one column of values for one series (with what each
/// is), or a value and an interval for each series.
fn params_table(outcome: &Outcome, x: &XyFacts) -> Option<View> {
    // A line's numbers and a standard curve's samples have their own
    // tables (`p3-line`, `p3-standard-curve`).
    let model = outcome
        .spec
        .xy
        .as_ref()
        .filter(|s| s.kind == XyKind::Curve)?
        .model;
    let r = outcome.result.xy.as_ref()?;
    let saturates = model == Some(CurveModel::Saturating);
    let silent = |s: &str| r.no_response.iter().any(|n| n.series == s);
    let series: Vec<String> = {
        let mut out: Vec<String> = Vec::new();
        for p in &r.params {
            if !out.contains(&p.series) {
                out.push(p.series.clone());
            }
        }
        // Those whose values tell no such number stand in their place.
        if !r.no_response.is_empty() {
            let all = outcome.spec.xy.iter().flat_map(|s| &s.series);
            let shown = |s: &&String| silent(s) || out.contains(*s);
            out = all.map(|s| &s.name).filter(shown).cloned().collect();
        }
        out
    };
    let xu = if x.x_unit.is_empty() {
        String::new()
    } else {
        format!(" {}", x.x_unit)
    };
    let y_unit = outcome.spec.unit.clone().unwrap_or_default();
    let names: Vec<String> = {
        let mut out: Vec<String> = Vec::new();
        for p in &r.params {
            if !out.contains(&p.parameter) {
                out.push(p.parameter.clone());
            }
        }
        if out.is_empty() && !r.no_response.is_empty() {
            out.push(told(model).0.to_string());
        }
        out
    };
    let unit_for = |p: &str| {
        if matches!(p, "ic50" | "half_life" | "half") {
            xu.clone()
        } else {
            String::new()
        }
    };
    if series.len() <= 1 {
        let not_given = none_told(outcome).then(|| {
            let p = XyParam {
                parameter: told(model).0.into(),
                ..Default::default()
            };
            vec![
                param_name(&p.parameter, model).to_string(),
                NOT_GIVEN.into(),
                String::new(),
                what_it_is(&p, x, &y_unit, false, model),
            ]
        });
        let rows = r
            .params
            .iter()
            .map(|p| {
                vec![
                    param_name(&p.parameter, model).to_string(),
                    format!(
                        "{}{}",
                        value_of(p, &unit_for(&p.parameter), &y_unit, model),
                        if saturates && !p.guess.is_empty() {
                            " (a guess)"
                        } else {
                            ""
                        }
                    ),
                    interval_of(p, model),
                    what_it_is(p, x, &y_unit, r.rising.contains(&p.series), model),
                ]
            })
            .chain(not_given)
            .collect();
        return Some(table(
            vec![
                String::new(),
                "Value".into(),
                "95% interval".into(),
                "What it is".into(),
            ],
            rows,
            &[Least(90.0), Least(100.0), Least(130.0), Sentence],
            "measure-xy-params",
        ));
    }
    let mut head = vec![String::new()];
    for s in &series {
        head.push(s.clone());
        head.push("95% interval".into());
    }
    let rows = names
        .iter()
        .map(|n| {
            let mut row = vec![param_name(n, model).to_string()];
            for s in &series {
                match r
                    .params
                    .iter()
                    .find(|p| &p.parameter == n && &p.series == s)
                {
                    Some(p) => {
                        // An end never reached is a guess (Q1174).
                        let guess = guessed(r).iter().any(|g| (g.0, g.1) == (s, n));
                        row.push(format!(
                            "{}{}",
                            value_of(p, &unit_for(n), &y_unit, model),
                            if guess { " (a guess)" } else { "" }
                        ));
                        row.push(interval_of(p, model));
                    }
                    None => {
                        let main = silent(s) && n == told(model).0;
                        row.push(if main { NOT_GIVEN } else { "" }.into());
                        row.push(String::new());
                    }
                }
            }
            row
        })
        .collect();
    // The names take what is left; each number sits right, under its
    // heading.
    let mut widths = vec![Names];
    for _ in &series {
        widths.extend([Least(140.0), Least(140.0)]);
    }
    Some(table(head, rows, &widths, "measure-xy-params"))
}

/// The curves compared with the first (Q1175). With several tests each p
/// is also given after Holm's adjustment, as the methods say; with several
/// curves each pair is named in its row.
fn comparisons_table(outcome: &Outcome) -> Option<View> {
    let r = outcome.result.xy.as_ref()?;
    let first: &XyComparison = r.comparisons.first()?;
    // One curve for each series gives a ratio and nothing to test it by.
    let tested: Vec<&XyComparison> = r.comparisons.iter().filter(|c| c.p.is_some()).collect();
    let paired = tested.iter().filter(|c| c.paired).count();
    let how = match paired {
        0 => "separate",
        n if n == tested.len() => "paired",
        _ => "paired or separate",
    };
    let n = two_way::fewest_and_most(tested.iter().filter_map(|c| c.n).map(|n| n as usize));
    let pairs = r.comparisons.iter().any(|c| c.series != first.series);
    let adjusted = tested.len() > 1;
    let mut last = "";
    let rows = r
        .comparisons
        .iter()
        .map(|c| {
            let est = match (c.ratio, c.difference) {
                (Some(ratio), _) => format!("{} times", sig2(ratio)),
                (_, Some(d)) => format!("{}{}", if d > 0.0 { "+" } else { "" }, num(d)),
                _ => String::new(),
            };
            let ci = match (c.low, c.high, c.ratio.is_some()) {
                (Some(lo), Some(hi), true) => format!("{} to {}", sig2(lo), sig2(hi)),
                (Some(lo), Some(hi), false) => format!("{} to {}", num(lo), num(hi)),
                _ => "—".into(),
            };
            let model = outcome.spec.xy.as_ref().and_then(|s| s.model);
            let mut row = vec![param_name(&c.parameter, model).to_string(), est, ci];
            if pairs {
                let named = last == c.series;
                last = &c.series;
                row.insert(0, if named { String::new() } else { against(c) });
            }
            row.push(c.p.map_or("—".into(), words::p_value));
            if adjusted {
                row.push(c.p_adjusted.map_or("—".into(), words::p_value));
            }
            row
        })
        .collect();
    let mut head = if pairs {
        let ratios = r.comparisons.iter().all(|c| c.ratio.is_some());
        let estimate = if ratios {
            "Ratio"
        } else {
            "Ratio or difference"
        };
        vec!["Compared".into(), String::new(), estimate.into()]
    } else {
        vec!["Compared".into(), against(first)]
    };
    let mut widths = if pairs {
        vec![Least(150.0), Names, Least(110.0)]
    } else {
        vec![Names, Least(170.0)]
    };
    head.push("95% interval".into());
    head.push(if tested.is_empty() {
        "p (no test)".into()
    } else {
        format!("p ({how}, {} experiments)", two_way::range_words(n))
    });
    widths.extend([Least(140.0), Least(190.0)]);
    if adjusted {
        head.push(format!("p, {} comparisons (Holm’s)", tested.len()));
        widths.push(Least(170.0));
    }
    Some(table(head, rows, &widths, "measure-xy-comparisons"))
}

/// "DU145 against PC-3".
fn against(c: &XyComparison) -> String {
    format!("{} against {}", c.series, c.against)
}

/// A line's numbers (Q1176).
fn line_table(outcome: &Outcome, x: &XyFacts) -> Option<View> {
    let r = outcome.result.xy.as_ref()?;
    let l = r.line.as_ref()?;
    let y = outcome
        .spec
        .values_name
        .clone()
        .unwrap_or_else(|| "Y".into());
    let per = if x.x_unit.is_empty() {
        String::new()
    } else {
        format!(" per {}", x.x_unit)
    };
    let points = if outcome.spec.unit.as_deref() == Some("%") {
        " points"
    } else {
        ""
    };
    let f2 = |v: Option<f64>| v.map_or(String::new(), sig2);
    let spearman = r.correlation.as_deref() == Some("spearman");
    let mut rows = vec![
        vec![
            "Slope".into(),
            format!("{}{points}{per}", f2(l.slope)),
            format!("{} to {}", f2(l.slope_low), f2(l.slope_high)),
            format!(
                "how much {y} changes for each 1{}",
                if x.x_unit.is_empty() {
                    String::new()
                } else {
                    format!(" {}", x.x_unit)
                }
            ),
        ],
        vec![
            "Intercept".into(),
            format!(
                "{}{}",
                f2(l.intercept),
                outcome
                    .spec
                    .unit
                    .as_deref()
                    .map_or(String::new(), |u| format!(" {u}"))
            ),
            format!("{} to {}", f2(l.intercept_low), f2(l.intercept_high)),
            format!(
                "the line at 0{}, outside your values",
                if x.x_unit.is_empty() {
                    String::new()
                } else {
                    format!(" {}", x.x_unit)
                }
            ),
        ],
        vec![
            "R²".into(),
            l.r_squared.map_or(String::new(), |v| words::fixed(v, 2)),
            String::new(),
            format!("the share of {y}’s spread the line accounts for"),
        ],
    ];
    if spearman {
        rows.push(vec![
            "Spearman’s ρ".into(),
            l.spearman.map_or(String::new(), |v| words::fixed(v, 2)),
            String::new(),
            format!(
                "how closely their ranks go together; {}",
                l.spearman_p.map_or(String::new(), words::p_words)
            ),
        ]);
    } else {
        rows.push(vec![
            "Pearson’s r".into(),
            l.r.map_or(String::new(), |v| words::fixed(v, 2)),
            match (l.r_low, l.r_high) {
                (Some(a), Some(b)) => format!("{} to {}", words::fixed(a, 2), words::fixed(b, 2)),
                _ => String::new(),
            },
            format!(
                "how close the dots lie to a line; {}",
                l.p.map_or(String::new(), words::p_words)
            ),
        ]);
    }
    Some(table(
        vec![
            String::new(),
            "Value".into(),
            "95% interval".into(),
            "What it is".into(),
        ],
        rows,
        &[Least(100.0), Least(150.0), Least(130.0), Sentence],
        "measure-xy-line",
    ))
}

/// An amount's 95% range, two digits each; an end outside the standards
/// (`ends`) is said as that: "5.9 to 19", "<3.125 to 22".
fn range(low: f64, high: f64, ends: (f64, f64)) -> String {
    let low = if low < ends.0 {
        format!("<{}", words::sig(ends.0, 6))
    } else {
        words::sig(low, 2)
    };
    let high = if high > ends.1 {
        format!(">{}", words::sig(ends.1, 6))
    } else {
        words::sig(high, 2)
    };
    format!("{low} to {high}")
}

/// A standard curve's samples, read off or said outside (Q1178).
fn unknowns_table(outcome: &Outcome, x: &XyFacts) -> Option<View> {
    let r = outcome.result.xy.as_ref()?;
    if r.unknowns.is_empty() {
        return None;
    }
    let dil = r.dilution.unwrap_or(1.0);
    let lowest = r.lowest.unwrap_or(f64::NAN);
    let highest = r.highest.unwrap_or(f64::NAN);
    let wells = outcome
        .spec
        .xy
        .as_ref()
        .map_or(1, |s| s.series.first().map_or(1, |s| s.columns.len()));
    let rows = r
        .unknowns
        .iter()
        .map(|u| {
            // The standards' ends as typed (3.125, not 3.13), as drawn.
            let ends = |v: f64| words::sig(v, 6);
            let (plate, sample) = match u.status.as_str() {
                "below" => (
                    format!("below {}", ends(lowest)),
                    format!("under {}", ends(lowest * dil)),
                ),
                "above" => (
                    format!("above {}", ends(highest)),
                    format!("over {}: dilute more", ends(highest * dil)),
                ),
                "inside" => (
                    u.plate.map_or(String::new(), num),
                    u.sample.map_or(String::new(), |v| {
                        let amount = match (u.low, u.high) {
                            (Some(a), Some(b)) => {
                                let ends = (lowest * dil, highest * dil);
                                format!("{} ({})", num(v), range(a, b, ends))
                            }
                            _ => num(v),
                        };
                        let blank = if u.like_blank { ", like the blank" } else { "" };
                        amount + blank
                    }),
                ),
                // Standards that can't tell a low amount from a high one.
                other => (other.to_string(), other.to_string()),
            };
            vec![
                u.row.clone(),
                u.mean.map_or(String::new(), |m| words::fixed(m, 3)),
                u.cv.map_or(String::new(), |c| format!("{}%", words::fixed(c, 0))),
                plate,
                sample,
            ]
        })
        .collect();
    let unit = if x.x_unit.is_empty() {
        String::new()
    } else {
        format!(" ({})", x.x_unit)
    };
    Some(table(
        vec![
            "Sample".into(),
            format!(
                "{}, mean of {wells}",
                outcome
                    .spec
                    .values_name
                    .as_deref()
                    .map_or("Y", |v| v.split(" at ").next().unwrap_or(v))
            ),
            "Wells differ".into(),
            format!("On the plate{unit}"),
            format!("In the sample (× {})", num(dil)),
        ],
        rows,
        &[
            Names,
            Least(190.0),
            Least(110.0),
            Least(170.0),
            Least(190.0),
        ],
        "measure-xy-unknowns",
    ))
}

fn result_title(kind: XyKind) -> &'static str {
    match kind {
        XyKind::Curve => "Fit a curve",
        XyKind::Line => "Fit a line",
        XyKind::Standard => "Read off a standard curve",
    }
}

/// What was measured, for the prose.
fn spec_value(outcome: &Outcome) -> String {
    let name = outcome.spec.values_name.as_deref();
    name.map_or("value".into(), |v| v.to_lowercase())
}

/// Whether the standards can't tell a low amount from a high one, so that no
/// sample was read off.
pub(super) fn flat(outcome: &Outcome) -> bool {
    outcome.result.checks.iter().any(|c| c.kind == "flat")
}

/// A curve's number that is given only where the values tell it: the IC50, a
/// decay's and a rise's half-life, or a saturating curve's half-maximal X.
fn told(model: Option<CurveModel>) -> (&'static str, &'static str) {
    match model {
        Some(CurveModel::Decay | CurveModel::Rise) => ("half_life", "half-life"),
        Some(CurveModel::Saturating) => ("half", "half-maximal X"),
        _ => ("ic50", "IC50"),
    }
}

/// Whether no series has that number: the figure has only the dots.
fn none_told(outcome: &Outcome) -> bool {
    let r = outcome.result.xy.as_ref();
    r.is_some_and(|r| !r.no_response.is_empty() && r.params.is_empty())
}

/// What an older Sandhill gave and this one doesn't, for the box over the page: the
/// samples' amounts, or some series' IC50, half-life or half-maximal X.
pub(super) fn gave_before(outcome: &Outcome) -> Option<(String, String)> {
    if flat(outcome) {
        let title = "The result made before gave amounts";
        return Some((title.into(), words::GAVE_AMOUNTS.into()));
    }
    let r = outcome.result.xy.as_ref()?;
    let none: Vec<String> = r.no_response.iter().map(|n| n.series.clone()).collect();
    let compared = r.comparisons.iter().any(|c| c.p.is_some());
    let name = match r.model {
        Some(CurveModel::Saturating) => "plateau and a half-maximal X",
        model => told(model).1,
    };
    (!none.is_empty()).then(|| words::gave_number(name, &none, !r.params.is_empty(), compared))
}

/// The result's first line, as drawn.
fn result_prose(outcome: &Outcome, x: &XyFacts) -> String {
    let Some(spec) = outcome.spec.xy.as_ref() else {
        return String::new();
    };
    match spec.kind {
        XyKind::Line => format!(
            "{}, one row each: how {} goes with {}. A straight line says how much one changes with the other; the correlation says how closely they go together.",
            words::plural(
                outcome
                    .result
                    .xy
                    .as_ref()
                    .and_then(|r| r.line.as_ref())
                    .and_then(|l| l.n)
                    .unwrap_or(0) as usize,
                spec.row_word.as_deref().unwrap_or("row"),
                spec.rows_word.as_deref().unwrap_or("rows")
            ),
            outcome.spec.values_name.as_deref().unwrap_or("Y"),
            x.x_name.to_lowercase()
        ),
        XyKind::Standard => {
            let weights = outcome.result.xy.as_ref().and_then(|r| r.weights);
            let line = if spec.model == Some(CurveModel::StandardLine) {
                "A straight line".to_string()
            } else if let Some(by) = weights.and_then(CurveWeights::said) {
                format!("A four-number curve, weighted by {by},")
            } else {
                "A four-number curve".to_string()
            };
            let value = spec_value(outcome);
            if flat(outcome) {
                format!(
                    "{line} through the standards. No sample's {value} is read off it. Rows with no {} are the samples.",
                    x.x_name
                )
            } else {
                format!(
                    "{line} through the standards, then each sample's {value} read off it and multiplied by its dilution. Rows with no {} are the samples; each sample's wells are averaged first.",
                    x.x_name
                )
            }
        }
        XyKind::Curve => {
            let n = outcome.result.xy.as_ref().and_then(|r| r.n).unwrap_or(0);
            let what = if spec.model == Some(CurveModel::Decay) {
                "A decay to a plateau"
            } else if spec.model == Some(CurveModel::Rise) {
                "A rise to a plateau"
            } else {
                "A curve"
            };
            if none_told(outcome) {
                let told = told(spec.model).1;
                return format!(
                    "{what} was fitted, and it tells no {told}: the figure has the values alone."
                );
            }
            let (one, all) = if x.series_name.is_empty() {
                ("series".to_string(), "series".to_string())
            } else {
                (
                    x.series_name.to_lowercase(),
                    words::lower_plural(&x.series_name),
                )
            };
            match (spec.repeat_is, spec.series.len()) {
                (Some(XyRepeat::Wells), _) => format!(
                    "{what} through the wells' averages: one experiment, so its interval is about the fit."
                ),
                (_, 1) if n > 1 => format!(
                    "{what} for each experiment, then the {} put together. One column is one experiment, so n is {n}.",
                    words::number_word(n as usize)
                ),
                (_, 1) => format!("{what} through the values."),
                _ if n <= 1 => format!(
                    "{what} for each {one}, through all of its values: one curve each, so nothing tests how they differ."
                ),
                _ => {
                    // As R compared them: paired where two series have the
                    // same experiments, unless each repeat is separate.
                    let pairs = outcome.result.xy.iter().flat_map(|r| &r.comparisons);
                    let paired: Vec<bool> = pairs.map(|c| c.paired).collect();
                    let compared = match (paired.contains(&true), paired.contains(&false)) {
                        (true, false) => format!("; the {all} compared inside each experiment"),
                        (false, true) => format!("; the {all} compared as separate experiments"),
                        (true, true) => format!(
                            "; the {all} compared inside each experiment where they share them, else as separate experiments"
                        ),
                        (false, false) => String::new(),
                    };
                    format!(
                        "{what} for each {one} in each experiment, then each {one}'s {} put together{compared}. One column is one experiment, so n is {n}.",
                        words::number_word(n as usize)
                    )
                }
            }
        }
    }
}

/// The curve's words beside its name: "top, bottom, IC50, slope".
fn curve_parts(model: Option<CurveModel>) -> &'static str {
    match model {
        Some(CurveModel::Dose4) => "top, bottom, IC50, slope",
        Some(CurveModel::Dose3) => "top, bottom, IC50",
        Some(CurveModel::Dose5) => "top, bottom, IC50, slope, asymmetry",
        Some(CurveModel::Decay) => "start, floor, half-life",
        Some(CurveModel::Rise) => "start, plateau, half-life",
        Some(CurveModel::Standard4) => "the ELISA kit’s own shape",
        Some(CurveModel::Saturating) => "plateau, half-maximal X",
        _ => "",
    }
}

pub(super) fn result_body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    let x = xy(d);
    let kind = x.kind;
    let td = d.clone();
    let pairs = d.facts.pairs.clone();
    let head = column()
        .gap(px(look::GAP_4))
        .child(title(result_title(kind)))
        .child(dynamic(move || {
            let outcome = ui.outcome.get()?;
            let x = xy(&td);
            let dim = dimmed(ui);
            let label = match outcome.spec.xy.as_ref().map(|s| s.kind) {
                Some(XyKind::Line) => "Line",
                _ => "Curve",
            };
            let model_ = outcome.spec.xy.as_ref().and_then(|s| s.model);
            Some(
                column()
                    .gap(px(look::GAP_4))
                    .child(prose(result_prose(&outcome, &x)))
                    .child(
                        t(words::sentence(&outcome.sentence))
                            .text_color(if dim { p.muted } else { p.text })
                            .w_full()
                            .max_w(|| px(look::reading_measure()))
                            .test_id("measure-sentence"),
                    )
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(px(look::GAP_8))
                            .child(t(label).text_color(p.muted))
                            .child(bold(words::typographic(&outcome.result.test)))
                            .child(t(curve_parts(model_)).text_color(p.muted))
                            .child({
                                let pairs = pairs.clone();
                                small_button("Change…", Kind::Plain, true, move || {
                                    super::open_choose(pairs.clone(), ui)
                                })
                                .test_id("measure-change-test")
                            }),
                    ),
            )
        }));
    let width = if kind == XyKind::Curve && x.series_name.is_empty() {
        figures::FIGURE_MAX_WIDTH * 0.75
    } else {
        (figures::FIGURE_MAX_WIDTH * 0.85).min(d.middle.max(figures::FIGURE_MAX_WIDTH * 0.75))
    };
    let fits = d.middle >= width + look::GAP_12 + 420.0;
    let figure_and_grid = if fits {
        view()
            .flex_row()
            .items_start()
            .gap(px(look::GAP_12))
            .child(figure_cell_wide(d, a, ui, width))
            .child(grid_column(d, a, ui))
    } else {
        column()
            .gap(px(look::GAP_8))
            .child(figure_cell_wide(d, a, ui, width))
    };
    let td = d.clone();
    let mut results = column()
        .gap(px(look::GAP_8))
        .pt(px(look::GAP_6))
        .child(figure_and_grid)
        .child(dynamic(move || {
            let outcome = ui.outcome.get()?;
            let x = xy(&td);
            Some(
                column()
                    .gap(px(look::GAP_6))
                    .opacity(if dimmed(ui) { 0.45 } else { 1.0 })
                    .children(params_table(&outcome, &x))
                    .children(comparisons_table(&outcome))
                    .children(line_table(&outcome, &x))
                    .children(unknowns_table(&outcome, &x)),
            )
        }));
    if !fits {
        results = results.child(grid_column(d, a, ui));
    }
    let nd = d.clone();
    let notes_view = view().child(dynamic(move || result_notes(&nd, ui)));
    beside_notes(d.beside, head, results, notes_view)
}

fn result_notes(d: &Rc<PageData>, ui: MeasureUi) -> Option<View> {
    let outcome = ui.outcome.get()?;
    let x = xy(d);
    let warnings: Vec<View> = outcome
        .result
        .checks
        .iter()
        .filter(|c| c.level == "warn")
        .map(|c| super::result_check(c, &outcome.result))
        .collect();
    let mut oks: Vec<View> = outcome
        .result
        .checks
        .iter()
        .filter(|c| c.level == "ok" && c.kind != "why")
        .map(|c| check(words::typographic(&c.text), false))
        .collect();
    oks.extend(left::left_line(&outcome, "value", "values").map(|l| check(l, false)));
    let r = outcome.result.xy.as_ref();
    let spec = outcome.spec.xy.as_ref();
    let saturates = spec.is_some_and(|s| s.model == Some(CurveModel::Saturating));
    let look_at = match spec.map(|s| s.kind) {
        Some(XyKind::Line) => "the slope, not only r. r says how close the dots lie to a line, not how much Y changes; and one far point can make a strong r out of a cloud (Anscombe’s fourth set), which is why each row is left out in turn.".to_string(),
        Some(XyKind::Standard) if flat(&outcome) => "the standards, not the samples: an amount can be read off only where their values change steadily from the lowest standard to the highest, by much more than one well differs from the next.".to_string(),
        Some(XyKind::Standard) => "the samples near the dashed lines. Near the ends the curve flattens, so a small change in the reading is a large change in what is read off: values there are the least sure.".to_string(),
        Some(XyKind::Curve) if none_told(&outcome) && saturates => "the dots, from the lowest X to the highest: a half-maximal X can be told only where the curve through them, which starts at 0, rises by much more than a dot lies from it.".to_string(),
        _ if none_told(&outcome) && r.is_some_and(|r| r.no_response.iter().any(|n| n.why == "one wrong way")) => "the experiment that goes the other way, beside the others: a half-life can be told only where each of them goes the same way.".to_string(),
        _ if none_told(&outcome) => match x_is(&x) {
            XIs::Time => "the dots, from the first time to the last: a half-life can be told only where they go one way, and by much more than one dot differs from the next.".to_string(),
            _ => format!("the dots, from the lowest {0} to the highest: an IC50 can be told only where they change by much more than one dot differs from the next.", x_words(&x).0),
        },
        _ if saturates => match r.and_then(|r| guessed(r).first().copied()) {
            Some((g, ..)) => format!("the right end of {g}’s curve. It doesn’t level off inside your X: one more, higher X could move its plateau and its half-maximal X a lot."),
            None => "whether the dots level off towards the highest X. A curve that is still far from its plateau there has a half-maximal X that one more, higher X could move.".to_string(),
        },
        _ if spec.is_some_and(|s| matches!(s.model, Some(CurveModel::Line | CurveModel::LineLog))) => "whether the dots lie along the line from one end to the other. Where they bend away from it, one slope doesn’t describe them.".to_string(),
        _ => match r.and_then(|r| guessed(r).first().copied()) {
            Some((g, end, highest)) => format!(
                "the {} end of {g}’s curve. With its {end} unmeasured, one more {} could move its IC50 a lot{}.",
                if highest { "right" } else { "left" },
                x_words(&x).0,
                if outcome.spec.xy.as_ref().is_some_and(|s| s.series.len() > 1) { "; the others are held at both ends" } else { "" }
            ),
            None if x_is(&x) == XIs::Time => format!(
                "the first values. A treatment takes a few minutes to act, so an early point {} the curve is expected; a later one is not.",
                if spec.is_some_and(|s| s.model == Some(CurveModel::Rise)) { "below" } else { "above" }
            ),
            None => {
                let (going, end) = if r.is_some_and(|r| !r.rising.is_empty()) { ("rising", "top") } else { ("falling", "bottom") };
                format!("whether the dots flatten at both ends. A curve that is still {going} at the highest dose has no measured {end}, and its IC50 is then a guess with a wide interval.")
            }
        },
    };
    Some(notes(warnings, oks, Some(look_at)))
}

/// The footer's words for the result.
pub(super) fn result_footer(outcome: &Outcome, series_name: &str) -> String {
    let Some(spec) = outcome.spec.xy.as_ref() else {
        return String::new();
    };
    let r = outcome.result.xy.as_ref();
    let base = match spec.kind {
        XyKind::Line => format!(
            "A line and a correlation, {}.",
            words::plural(
                r.and_then(|r| r.line.as_ref())
                    .and_then(|l| l.n)
                    .unwrap_or(0) as usize,
                spec.row_word.as_deref().unwrap_or("row"),
                spec.rows_word.as_deref().unwrap_or("rows")
            )
        ),
        XyKind::Standard => {
            let all = r.map_or(0, |r| r.unknowns.len());
            let read = r.map_or(0, |r| {
                r.unknowns.iter().filter(|u| u.status == "inside").count()
            });
            format!(
                "{}, {read} read off.",
                words::plural(all, "sample", "samples")
            )
        }
        XyKind::Curve => {
            let n = r.and_then(|r| r.n).unwrap_or(0) as usize;
            let what = told(spec.model).1;
            let without = r.map_or(0, |r| r.no_response.len());
            if none_told(outcome) {
                format!("No {what} is given.")
            } else if spec.series.len() > 1 {
                let (one, many) = if series_name.is_empty() {
                    ("series".to_string(), "series".to_string())
                } else {
                    (series_name.to_lowercase(), words::lower_plural(series_name))
                };
                let left = if without > 0 {
                    format!("; {without} without {an} {what}", an = words::an(what))
                } else {
                    String::new()
                };
                format!(
                    "{}, {} each{left}.",
                    words::plural(spec.series.len(), &one, &many),
                    words::plural(n, "curve", "curves")
                )
            } else if n > 1 {
                format!(
                    "{}, one for each experiment, and their {what} together.",
                    words::plural(n, "curve", "curves")
                )
            } else {
                "1 curve.".to_string()
            }
        }
    };
    // The warnings, each kind said once: "1 warning: DU145’s bottom is
    // not reached." (`p3-two-curves`), "2 warnings: samples outside the
    // standards." (`p3-standard-curve`).
    let warns: Vec<&str> = outcome
        .result
        .checks
        .iter()
        .filter(|c| c.level == "warn")
        .map(|c| c.kind.as_str())
        .collect();
    if warns.is_empty() {
        return base;
    }
    let mut why: Vec<String> = Vec::new();
    for kind in &warns {
        let said = match *kind {
            // Its plateau and its half-maximal X stand together.
            "end" if spec.model == Some(CurveModel::Saturating) => {
                let ends = warns.iter().filter(|k| **k == "end").count();
                match r.and_then(|r| guessed(r).first().copied()) {
                    Some((one, ..)) if ends == 1 && spec.series.len() > 1 => {
                        format!("{one}’s plateau is not reached")
                    }
                    _ if ends == 1 => "the plateau is not reached".to_string(),
                    _ => "some plateaus are not reached".to_string(),
                }
            }
            "end" => match r.map(guessed).unwrap_or_default().as_slice() {
                [(one, end, _)] if spec.series.len() > 1 => format!("{one}’s {end} is not reached"),
                [(_, end, _)] => format!("the {end} is not reached"),
                [(one, ..), (two, ..)] if one == two => "neither end is reached".to_string(),
                [(_, end, _), more @ ..] if more.iter().all(|g| g.1 == *end) => {
                    format!("some {end}s are not reached")
                }
                _ => "some ends are not reached".to_string(),
            },
            "above" | "below" => "samples outside the standards".into(),
            "standards" => "a standard read back off its value".into(),
            "flat" => "the standards can’t tell a low amount from a high one".into(),
            "unchecked" => "too few standards to check the amounts by".into(),
            "copies" if spec.kind == XyKind::Curve => "experiments that read the same".into(),
            "copies" if spec.kind == XyKind::Line => "rows that read the same".into(),
            "copies" => "standards whose wells all read the same".into(),
            "sample_copies" => "samples whose wells all read the same".into(),
            "cv" => "wells that differ".into(),
            "blank" => "a blank that reads like a standard".into(),
            "weights" => "the curve could not be weighted".into(),
            "bend" => "the dots bend away from the line".into(),
            "spread" => "what is left over grows or shrinks along the line".into(),
            "one" => "one row moves the line".into(),
            "unit" => "wells of one experiment".into(),
            "fit" => "a curve that could not be fitted".into(),
            "no_response" => {
                let what = told(spec.model).1;
                format!("values that can’t tell {} {what}", words::an(what))
            }
            "no_x" => "a row without X".into(),
            "compare" => "no test between the curves".into(),
            _ => continue,
        };
        if !why.contains(&said) {
            why.push(said);
        }
    }
    let n = words::plural(warns.len(), "warning", "warnings");
    if why.is_empty() {
        format!("{base} {n}.")
    } else {
        format!("{base} {n}: {}.", why.join("; "))
    }
}

// ---- Change… ------------------------------------------------------------------------

fn draft(ui: MeasureUi) -> Option<(ChooseDraft, XyDraft)> {
    ui.panel.with(|panel| match panel {
        Panel::Choose(c) => Some((c.clone(), c.xy.clone().unwrap_or_default())),
        _ => None,
    })
}

fn set(ui: MeasureUi, change: impl Fn(&mut XyDraft)) {
    ui.panel.update(|panel| {
        if let Panel::Choose(c) = panel {
            let mut x = c.xy.clone().unwrap_or_default();
            change(&mut x);
            c.xy = Some(x);
        }
    });
}

/// A curve that does not fit, and why.
type Why = (&'static str, &'static str);

/// The curves for what X is that fit, each with when to use it, the one
/// suggested among them; then those that do not, with why.
/// Rows without an X may be a standard curve's samples or lack it: the one
/// that Sandhill didn't read is among the others (Juanjose, 2026-12-27).
fn curves_for(x_is: XIs, kind: XyKind, no_x: bool) -> (Vec<(CurveModel, &'static str)>, Vec<Why>) {
    match (kind, x_is) {
        (XyKind::Standard, _) => (
            vec![
                (
                    CurveModel::Standard4,
                    "For standards that make an S on the tenfold axis, as most ELISAs do.",
                ),
                (
                    CurveModel::StandardLine,
                    "For standards that lie on a straight line, as a BCA's or a Bradford's do.",
                ),
                (
                    CurveModel::Line,
                    "For two measures of the same rows, with their correlation: a row without X is then missing it, not a sample.",
                ),
            ],
            vec![(
                "Dose and response",
                "For a response to a dose; here the samples are read off the standards.",
            )],
        ),
        (XyKind::Line, _) => (
            [
                Some((CurveModel::Line, "For two measures of the same rows.")),
                no_x.then_some((
                    CurveModel::Standard4,
                    "For standards with a concentration in X: the rows without one are samples, read off their curve.",
                )),
            ]
            .into_iter()
            .flatten()
            .collect(),
            vec![(
                "A curve",
                "For a dose or a time in X; here X is another measure of the same rows.",
            )],
        ),
        (_, XIs::Dose) => (
            vec![
                (
                    CurveModel::Dose4,
                    "Top, bottom, the IC50 between them and how steep it is.",
                ),
                (
                    CurveModel::Dose3,
                    "For few doses, or a slope the data cannot pin down. It assumes the usual steepness.",
                ),
                (
                    CurveModel::Dose5,
                    "For curves that are not the same shape above and below the IC50. It needs many doses near both ends.",
                ),
                (
                    CurveModel::LineLog,
                    "For the steep middle part only, when the ends are not measured. It gives no IC50.",
                ),
            ],
            vec![
                (
                    "Rises to a plateau (Michaelis–Menten, binding)",
                    "For a response that starts at 0 and rises, on an even axis; here X is a dose in tenfold steps.",
                ),
                (
                    "Decay or rise to a plateau over time",
                    "For a time in X (0, 15, 30 minutes); here X is a dose.",
                ),
                (
                    "A straight line, and a correlation",
                    "For two measures that go together; these values follow an S, not a line.",
                ),
                (
                    "A standard curve, with unknowns read off",
                    "For rows of standards and rows with no X to read off; every row here has a dose.",
                ),
            ],
        ),
        (_, XIs::Time) => (
            vec![
                (
                    CurveModel::Decay,
                    "Falls from its start to a floor, halving in a fixed time.",
                ),
                (
                    CurveModel::Rise,
                    "Rises from its start to a plateau, halfway in a fixed time.",
                ),
                (CurveModel::Line, "For a change that goes on at one rate."),
            ],
            vec![(
                "Dose and response",
                "For a dose in X, in tenfold steps; here X is a time.",
            )],
        ),
        _ => (
            vec![
                (CurveModel::Line, "For a change that goes on at one rate."),
                (
                    CurveModel::Saturating,
                    "For a response that starts at 0 and rises to a plateau (Michaelis–Menten, binding).",
                ),
            ],
            vec![("Dose and response", "For a dose in X, in tenfold steps.")],
        ),
    }
}

pub(super) fn choose_body(d: &Rc<PageData>, _a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    let x = xy(d);
    let kind = x.kind;
    let series = d.facts.groups.value.len();
    let xi = x_is(&x);
    let suggested = ui
        .grid
        .with_untracked(|g| model::read(g, &x).map(|s| model::suggest(g, &s, xi)));
    let no_x = ui.grid.with_untracked(|g| {
        let shape = model::read(g, &x);
        shape.is_some_and(|s| model::x_values(g, &s).len() < model::data_rows(g).len())
    });
    let repeat = model::repeat_is(&d.facts);
    let head = column()
        .gap(px(look::GAP_4))
        .child(title(match kind {
            XyKind::Line => "Fit a line: the correlation",
            XyKind::Standard => "Read off a standard curve: the curve",
            XyKind::Curve => "Fit a curve: the curve",
        }))
        .child(prose(
            "Sandhill picks the curve from what X and Y are. The other curves that fit are under it, each with when to use it.",
        ));
    let label = move |s: &str| line(s.to_string(), gp().muted).w(px(140.0)).flex_none();
    let row = || {
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(look::GAP_6))
    };
    let results = view().child(dynamic(move || {
        let (_, dr) = draft(ui)?;
        let mut col = column().gap(px(look::GAP_8));
        let curve = dr.curve.or(suggested);
        if kind == XyKind::Curve {
            col = col.child(
                row().child(label("Fit")).child(
                    track()
                        .child(pill("Each experiment, then put together", dr.combine != "one", move || {
                            set(ui, |d| d.combine = "each".into())
                        }))
                        .child(pill("One curve through every value", dr.combine == "one", move || {
                            set(ui, |d| d.combine = "one".into())
                        })),
                ),
            );
            let fixed = !dr.bottom.is_empty() && dr.bottom != "0";
            let bottom_box = field(ui.fix_value, "a value").label("The bottom fixed at").w(px(70.0)).test_id("measure-xy-fix-at");
            col = col
                .child(
                    row()
                        .child(label(param_name("bottom", curve)))
                        .child(
                            track()
                                .child(pill("Fitted", dr.bottom.is_empty(), move || set(ui, |d| d.bottom.clear())))
                                .child(pill("Fixed at 0", dr.bottom == "0", move || set(ui, |d| d.bottom = "0".into())))
                                .child(pill("Fixed at…", fixed, move || {
                                    let v = ui.fix_value.get_untracked();
                                    set(ui, |d| d.bottom = if v.trim().is_empty() { "0".into() } else { v.trim().to_string() })
                                })),
                        )
                        .child(fixed.then_some(bottom_box))
                        .child(line(
                            "Fixing an end says something about the experiment (every cell dies at enough drug): only you know it.",
                            p.muted,
                        )),
                )
                .child(
                    row()
                        .child(label(param_name("top", curve)))
                        .child(
                            track()
                                .child(pill("Fitted", dr.top.is_empty(), move || set(ui, |d| d.top.clear())))
                                .child(pill("Fixed at 100", dr.top == "100", move || set(ui, |d| d.top = "100".into()))),
                        ),
                );
            // A straight line has no IC50 or half-life, and R compares nothing
            // of it.
            let straight = matches!(curve, Some(CurveModel::Line | CurveModel::LineLog));
            if series > 1 && !straight {
                col = col.child(
                    row().child(label("Compare")).child(
                        track()
                            .child(pill(
                                match curve {
                                    Some(CurveModel::Decay | CurveModel::Rise) => "The half-lives",
                                    Some(CurveModel::Saturating) => "The half-maximal X values",
                                    _ => "The IC50s",
                                },
                                dr.compare.is_empty() || dr.compare == "ic50",
                                move || set(ui, |d| d.compare = "ic50".into()),
                            ))
                            .child(pill("Every number", dr.compare == "all", move || set(ui, |d| d.compare = "all".into())))
                            .child(pill("Nothing", dr.compare == "none", move || set(ui, |d| d.compare = "none".into()))),
                    ),
                );
            }
        }
        if kind == XyKind::Line {
            col = col.child(
                row().child(label("Correlation")).child(
                    track()
                        .child(pill("Pearson’s r", dr.correlation != "spearman", move || {
                            set(ui, |d| d.correlation = "pearson".into())
                        }))
                        .child(pill("Spearman’s ρ", dr.correlation == "spearman", move || {
                            set(ui, |d| d.correlation = "spearman".into())
                        })),
                ),
            );
        }
        if kind == XyKind::Standard {
            col = col.child(
                row()
                    .child(label("Diluted"))
                    .child(field(ui.dilution, "1").label("Diluted").w(px(60.0)).test_id("measure-xy-dilution"))
                    .child(line("times: each sample's value read off is multiplied by it.", p.muted)),
            );
            if curve == Some(CurveModel::Standard4) {
                let weigh = |name: &str, by: CurveWeights| {
                    pill(name, dr.weights == by, move || set(ui, |d| d.weights = by))
                };
                let four = track()
                    .child(weigh("Automatic", CurveWeights::Auto))
                    .child(weigh("Every well the same (as before)", CurveWeights::Equal))
                    .child(weigh("1/Y", CurveWeights::OverY))
                    .child(weigh("1/Y²", CurveWeights::OverYSquared));
                col = col.child(row().child(label("Weights")).child(four)).child(
                    prose("Automatic: every well the same where the highest standard reads 10 or less, as absorbance does; 1/Y² above, as fluorescence and luminescence scatter more the higher they read. Absorbance in thousandths (2,500 for 2.5) reads above 10 too: pick Every well the same for it.")
                        .test_id("measure-weights-said"),
                );
            }
        }
        let (fit, misfit) = curves_for(xi, kind, no_x);
        let sug = suggested
            .filter(|s| fit.iter().any(|(m, _)| m == s))
            .or(fit.first().map(|(m, _)| *m));
        let sug_on = dr.curve.is_none() || dr.curve == sug;
        let theirs = match dr.compare.as_str() {
            "all" => "all their numbers",
            _ => "their IC50s",
        };
        // Wells are averaged whichever is picked, as R does.
        let wells = repeat == Some(XyRepeat::Wells);
        let one = dr.combine == "one" && !wells;
        let reasons: Vec<String> = match (kind, xi) {
            (XyKind::Line, _) => vec![
                "Two measures of the same rows: a straight line says how much one changes with the other.".into(),
                "Pearson’s r with its interval says how closely they go together; Spearman’s ρ uses only the ranks.".into(),
            ],
            (XyKind::Standard, _) => vec![
                "Rows with a concentration are the standards; rows without one are read off their curve.".into(),
                ui.grid
                    .with_untracked(|g| Some(model::suggested_why(g, &model::read(g, &x)?)))
                    .unwrap_or_default()
                    .into(),
                "Each standard is read back from the curve and held to 80 to 120% (75 to 125% at the lowest).".into(),
            ],
            (_, XIs::Dose) => vec![
                if sug == Some(CurveModel::Dose3) {
                    "X is a dose in tenfold steps, with too few doses to tell how steep the curve is: a top, a bottom and the IC50 between them, at the usual steepness."
                } else {
                    "X is a dose in tenfold steps, and Y goes from one flat end towards another: a top, a bottom, the IC50 between them and how steep it is."
                }
                .into(),
                match repeat {
                    _ if one => "One curve goes through every value of every experiment at once: its IC50 and the interval come from that one fit.".into(),
                    Some(XyRepeat::Wells) => "Each repeat is a well of one experiment, so the wells are averaged at each dose and one curve is fitted.".into(),
                    Some(XyRepeat::Separate) => "Each repeat is a separate experiment, so a curve is fitted to each and the IC50s are put together on the log scale.".into(),
                    _ => "Each repeat is one experiment, so a curve is fitted to each and the IC50s are put together on the log scale.".into(),
                },
                match (series > 1, repeat) {
                    (false, _) if one || wells => "One series: its IC50 with its interval from the fit.".into(),
                    (false, _) => "One series: its IC50 with its interval from the experiments.".into(),
                    (true, _) if dr.compare == "none" => "Nothing is compared: each series gives its own IC50 with its interval.".into(),
                    (true, _) if one => format!("One curve for each series, so {theirs} are compared without a test."),
                    (true, Some(XyRepeat::Experiment)) => format!("Every series in each experiment, so {theirs} are compared inside each experiment."),
                    (true, Some(XyRepeat::Wells)) => format!("One curve for each series, from one experiment, so {theirs} are compared without a test."),
                    (true, _) => format!("The series' experiments are separate, so {theirs} are compared as separate experiments."),
                },
            ],
            (_, XIs::Time) => vec![
                "X is a time, so the curve is a decay or a rise, not dose and response.".into(),
                if one {
                    "One curve goes through every value of every experiment at once: the half-life and its interval come from that one fit.".into()
                } else if repeat == Some(XyRepeat::Wells) {
                    "Each repeat is a well of one experiment: averaged at each time, one curve.".into()
                } else {
                    "Each experiment fitted on its own; the half-life put together on the log scale.".into()
                },
            ],
            _ => vec!["X is another measure: a straight line.".into()],
        };
        let mut sug_card = view()
            .gap(px(look::GAP_4))
            .p(px(look::GAP_8))
            .rounded(px(look::RADIUS))
            .border(px(if sug_on { 1.0 } else { look::HAIRLINE }))
            .border_color(if sug_on { p.text } else { p.line })
            .max_w(px(780.0))
            .test_id("measure-xy-suggested")
            .on_press(move || set(ui, |d| d.curve = sug))
            .child(
                super::suggested_name(match kind {
                        XyKind::Line => "A straight line, and Pearson’s correlation".to_string(),
                        _ => sug.map_or(String::new(), |m| m.label().to_string()),
                    }),
            );
        for r in reasons {
            sug_card = sug_card.child(line(format!("• {r}"), p.muted));
        }
        col = col.child(sug_card);
        let others: Vec<&(CurveModel, &str)> = fit.iter().filter(|(m, _)| Some(*m) != sug).collect();
        if !others.is_empty() {
            col = col.child(bold("Other curves that fit"));
            for (i, (m, when)) in others.into_iter().enumerate() {
                let m = *m;
                col = col.child(choice(
                    dr.curve == Some(m) && !sug_on,
                    m.label(),
                    when,
                    Some(Rc::new(move || set(ui, |d| d.curve = Some(m)))),
                    &format!("measure-xy-fit-{i}"),
                ));
            }
        }
        col = col.child(bold("Curves that do not fit, and why"));
        for (i, (name, why)) in misfit.into_iter().enumerate() {
            col = col.child(choice(false, name, why, None, &format!("measure-xy-misfit-{i}")));
        }
        Some(col)
    }));
    let notes = column()
        .gap(px(look::GAP_8))
        .child(note(
            "How Sandhill chose",
            "From What we know: what X is, what Y does, what each repeat is, and how many X there are.",
        ))
        .child(note(
            "Nothing to install",
            "Every curve here is fitted by R’s own nls, from starting values Sandhill works out from the table, so a fit does not fail for want of a guess.",
        ))
        .child(note(
            "The words",
            match (kind, xi) {
                (XyKind::Curve, XIs::Time) => "Half-life: the time to go halfway to where the curve levels off. Floor and plateau: where it levels off. Fixed: a number you give, not fitted.",
                (XyKind::Curve, XIs::Measure) => "Plateau: where the curve levels off. Half-maximal X: the X where it reaches half its plateau. Fixed: a number you give, not fitted.",
                _ => "IC50: the dose halfway between top and bottom. Slope: how steep it is; 1 is the usual. Fixed: a number you give, not fitted.",
            },
        ));
    beside_notes(d.beside, head, results, notes)
}

/// Change…'s draft from the request that ran.
pub(super) fn draft_of(spec: &sandhill_proto::CompareSpec) -> Option<XyDraft> {
    let x = spec.xy.as_ref()?;
    let text = |v: Option<f64>| v.map_or(String::new(), |v| format!("{v}"));
    Some(XyDraft {
        curve: x.model,
        combine: x.combine.clone().unwrap_or_else(|| "each".into()),
        bottom: text(x.fix_bottom),
        top: if x.model == Some(CurveModel::Decay) && x.fix_top == Some(100.0) {
            String::new()
        } else {
            text(x.fix_top)
        },
        compare: x.compare.clone().unwrap_or_else(|| "ic50".into()),
        correlation: x.correlation.clone().unwrap_or_else(|| "pearson".into()),
        dilution: text(x.dilution),
        weights: x.weights.unwrap_or_default(),
    })
}
