//! Several measures in one table, as drawn and approved (Q1129–Q1132):
//! Your numbers (`p1b-measures-table`): the table as it is, its columns
//! of words never marked, What is one row? with the experiment's column;
//! and Compare groups (`p1b-measures-results`): a sentence for each
//! measure, one figure with a panel for each, the overall line and one
//! comparisons table with a Measure column and the p adjusted across the
//! measures.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{CompareAs, CompareWith, OneRowIs, QuickFrom, SeveralMeasures};

use super::{
    Actions, PageData, asks_one_row, beside_notes, check, choice, dimmed, figure_cell_wide,
    grid_column, notes, prose, tag, title,
};
use crate::guide::figures;
use crate::look;
use crate::quick::guided::view::{bold, column, t};
use crate::quick::measure::grid::Grid;
use crate::quick::measure::several::{self as model, blocks, groups, row_words};
use crate::quick::measure::spec::{self, Waiting};
use crate::quick::measure::{MeasureUi, Outcome, words};
use crate::quick::view::{gp, line, small_button};
use crate::welcome::widgets::Kind;

fn several(d: &PageData) -> &SeveralMeasures {
    d.facts
        .several
        .as_ref()
        .expect("several measures' pages for a table of several measures")
}

/// How many numbers each measure's column holds, and the table's rows.
fn counts(grid: &Grid, s: &SeveralMeasures) -> (usize, usize) {
    let numbers = s
        .measures
        .iter()
        .filter_map(|m| model::grid_col(grid, m).filter(|c| *c > 0))
        .map(|c| {
            (0..grid.rows())
                .filter(|&r| grid.cells[r][c - 1].number().is_some())
                .count()
        })
        .sum();
    (numbers, grid.used_rows().len())
}

/// Your numbers' first line (`p1b-measures-table`).
fn numbers_prose(d: &PageData, grid: &Grid, s: &SeveralMeasures, marks: usize) -> String {
    let (numbers, rows) = counts(grid, s);
    let source = if !d.facts.typed {
        "read from its file"
    } else if grid.pasted {
        "pasted from Excel"
    } else {
        "typed in Sandhill"
    };
    let columns = match &s.block_column {
        Some(_) => "a column saying its group and one saying its experiment",
        None => "a column saying its group",
    };
    let m = s.measures.len();
    let shape = format!(
        "{}, each one sample, {columns}, and {} of numbers, each a measure",
        words::plural(rows, "row", "rows"),
        words::plural(m, "column", "columns")
    );
    if marks > 0 {
        return format!(
            "{} cells {source}: {shape}. {} {}; {marks} {} not, and Sandhill does not guess what they mean. Each is marked here and said in the notes.",
            numbers + marks,
            numbers,
            if numbers == 1 {
                "is a number"
            } else {
                "are numbers"
            },
            if marks == 1 { "is" } else { "are" },
        );
    }
    let tail = if !d.facts.typed {
        " The file stays where it is: Edit a Copy to change a number."
    } else {
        " Click a cell to change it; every change can be undone."
    };
    format!(
        "{} {source}: {shape}.{tail}",
        words::plural(numbers, "number", "numbers")
    )
}

/// What is one row?, for a table of several measures: a separate sample
/// each time, or one sample of an experiment that has every group (when
/// a column names the experiment).
fn one_row_box(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    let s = several(d).clone();
    let known = d.facts.one_row_is.clone();
    let guessed = known
        .as_ref()
        .is_some_and(|k| k.from == QuickFrom::Suggested);
    let picked = known.as_ref().map(|k| k.value);
    let (rows, experiments) = ui
        .grid
        .with_untracked(|g| (g.used_rows().len(), blocks(g, &s).len()));
    let mut q = view()
        .gap(px(look::GAP_6))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .bg(p.chrome)
        .max_w(px(720.0))
        .test_id("measure-one-row")
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(bold("What is one row?"))
                .child(guessed.then(|| tag("Guess"))),
        );
    let block = s.block_column.clone();
    let mut answers = vec![(
        OneRowIs::Sample,
        "A separate sample each time, nothing shared".to_string(),
        match &block {
            Some(b) => format!("The column {b} is left out: the {rows} samples share nothing."),
            None => {
                format!("The {rows} samples share nothing: different animals, people or cultures.")
            }
        },
    )];
    if let Some(b) = &block {
        answers.push((
            OneRowIs::Experiment,
            "One sample of an experiment that has every group".into(),
            format!(
                "The column {b} says which: the test compares the groups inside each of the {experiments} experiments."
            ),
        ));
    }
    for (answer, title, detail) in answers {
        let pick = a.one_row.clone();
        q = q.child(choice(
            picked == Some(answer),
            &title,
            &detail,
            Some(Rc::new(move || pick(answer))),
            &format!("measure-one-row-{answer:?}").to_lowercase(),
        ));
    }
    if guessed && let Some(guess) = picked {
        let why = match (&block, guess) {
            (Some(b), OneRowIs::Experiment) => format!(
                "Sandhill guesses the second because the column is named {b} and each holds every group once."
            ),
            (Some(b), _) => format!(
                "Sandhill guesses the first because the column {b} doesn’t hold every group once in each."
            ),
            _ => "Sandhill guesses the first because no column names an experiment.".into(),
        };
        let confirm = a.one_row.clone();
        q = q.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(line(why, p.muted).flex_1().min_w(px(0.0)))
                .child(
                    small_button("That Is Right", Kind::Primary, true, move || confirm(guess))
                        .test_id("measure-that-is-right"),
                ),
        );
    }
    q
}

/// A table opened from a Guide (`p2-explore-from-guide`, Q1150): where it
/// came from, that the Guide's own result is not touched, and Open the Guide.
fn guide_band(d: &PageData) -> Option<View> {
    let g = d.facts.from_guide.as_ref()?;
    let p = gp();
    let folder = g.folder.clone();
    Some(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_12))
            .p(px(look::GAP_6))
            .rounded(px(look::CONTROL_RADIUS))
            .border(px(look::HAIRLINE))
            .border_color(p.line)
            .bg(p.ink(look::ROW_HOVER / 2.0))
            .max_w(px(1000.0))
            .test_id("measure-from-guide")
            .child(
                column()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(bold(format!("From {} · Compare groups", g.project)))
                    .child(line(
                        format!(
                            "The Guide’s samples, one column for each measure, read from {}. What you change here stays here: the Guide’s own result is not touched.",
                            d.file
                        ),
                        p.muted,
                    )),
            )
            .child(
                small_button("Open the Guide", Kind::Plain, true, move || {
                    crate::shell::open_project(sandhill_link::LOCAL, &folder)
                })
                .test_id("measure-open-guide"),
            ),
    )
}

pub(super) fn numbers_body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let pd = d.clone();
    let head = column()
        .gap(px(look::GAP_4))
        .children(guide_band(d))
        .child(title("Your numbers"))
        .child(dynamic(move || {
            let s = several(&pd);
            let marks = ui.grid.with(|g| spec::open_marks(&pd.facts, g));
            prose(ui.grid.with(|g| numbers_prose(&pd, g, s, marks)))
        }));
    let mut results = column()
        .gap(px(look::GAP_8))
        .pt(px(look::GAP_6))
        .child(grid_column(d, a, ui));
    if asks_one_row(d) && !ui.grid.with_untracked(Grid::no_values) {
        results = results.child(one_row_box(d, a, ui));
    }
    let (nd, na) = (d.clone(), a.clone());
    let notes_view = view().child(dynamic(move || numbers_notes(&nd, &na, ui)));
    beside_notes(d.beside, head, results, notes_view)
}

/// The cell's place in words: "Exp 1, LPS + Dex, IL-6".
fn cell_words(grid: &Grid, s: &SeveralMeasures, row: usize, measure: &str) -> String {
    format!("{}, {measure}", row_words(grid, s, row))
}

/// A value left out, by the line its key names.
fn left_words(grid: &Grid, s: &SeveralMeasures, l: &sandhill_proto::LeftOut) -> String {
    let row = l.row.parse::<usize>().unwrap_or(1).saturating_sub(1);
    cell_words(grid, s, row, l.measure.as_deref().unwrap_or(""))
}

fn numbers_notes(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let facts = &d.facts;
    let s = several(d);
    let grid = ui.grid.get();
    let waiting = spec::waiting(facts, &grid);
    let mut warnings = Vec::new();
    let mut oks = Vec::new();
    if waiting == Some(Waiting::OneRow) {
        warnings.push(check(
            "What one row is decides the test, and only you know it. Answer it under the table.",
            true,
        ));
    }
    let open: Vec<_> = grid
        .marks()
        .into_iter()
        .filter(|(pos, _, _)| {
            grid.groups.get(pos.col - 1).is_some_and(|m| {
                s.measures.contains(m) && model::left_out(facts, pos.row - 1, m).is_none()
            })
        })
        .collect();
    for (pos, text, mark) in &open {
        let at = cell_words(&grid, s, pos.row - 1, &grid.groups[pos.col - 1]);
        warnings.push(check(words::mark_note(&at, text, mark), true));
    }
    if let Some(w @ (Waiting::NotPositive(..) | Waiting::Few(_) | Waiting::OneGroup)) = &waiting {
        warnings.push(check(words::waiting_footer(w), true));
    }
    for l in &facts.left_out {
        let back = a.put_back.clone();
        let (row, group, measure) = (l.row.clone(), l.group.clone(), l.measure.clone());
        oks.push(
            view()
                .gap(px(look::GAP_2))
                .child(check(
                    format!("{} is left out: {}.", left_words(&grid, s, l), l.reason),
                    false,
                ))
                .child(
                    view()
                        .pl(px(look::GAP_12 + look::GAP_4))
                        .child(small_button("Put Back", Kind::Plain, true, move || {
                            back(row.clone(), group.clone(), measure.clone())
                        })),
                ),
        );
    }
    let (numbers, _) = counts(&grid, s);
    let m = s.measures.len();
    oks.push(check(
        if open.is_empty() {
            format!(
                "{} read, none missing, none turned into a date or text.",
                words::plural(numbers, "number", "numbers")
            )
        } else {
            format!("The other {numbers} read as numbers.")
        },
        false,
    ));
    oks.push(check(
        format!(
            "{m} measures, each a column of its own: each is compared on its own, and its figure is a panel of one figure."
        ),
        false,
    ));
    let gs = groups(&grid, s);
    let per: Vec<usize> = gs
        .iter()
        .map(|g| {
            model::values(&grid, s, facts, &s.measures[0])
                .iter()
                .filter(|(_, vg, _)| vg == g)
                .count()
        })
        .collect();
    if let Some(&n) = per.first()
        && per.iter().all(|&x| x == n)
    {
        let each = if s.block_column.is_some() && model::complete_blocks(&grid, s) {
            ", one in each experiment"
        } else {
            ""
        };
        oks.push(check(
            format!(
                "Every group has {} in each measure{each}.",
                words::plural(n, "value", "values")
            ),
            false,
        ));
    }
    if let Some(c) = model::control_note(facts, &gs, s) {
        oks.push(check(c, false));
    }
    let look_at = if open.is_empty() {
        "the columns Sandhill took for what. A column of numbers is a measure; one of words says the group; one named Experiment, Donor or Mouse says which rows belong together.".to_string()
    } else {
        "the marked cells. Nothing is turned into a number by itself: a value left out stays in the table, struck through, and the methods say which and why.".to_string()
    };
    notes(warnings, oks, Some(look_at))
}

// ---- Compare groups ------------------------------------------------------------

/// The measures, in the result's order.
fn measures_of(outcome: &Outcome) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in &outcome.result.comparisons {
        if let Some(m) = &c.measure
            && !out.contains(m)
        {
            out.push(m.clone());
        }
    }
    if out.is_empty() {
        out = outcome.spec.measures.clone();
    }
    out
}

/// "Holm’s", or "Benjamini and Hochberg’s" from ten measures (Q1130).
fn across_name(n: usize) -> &'static str {
    if n >= 10 {
        "Benjamini and Hochberg’s"
    } else {
        "Holm’s"
    }
}

/// The result's first line: "Each group with Vehicle, inside each
/// experiment, for each of the 3 measures. Compared as ratios."
fn result_prose(outcome: &Outcome) -> String {
    let spec = &outcome.spec;
    let what = match spec.compare {
        CompareWith::Control => format!(
            "Each group with {}",
            spec.control.as_deref().unwrap_or("the first group")
        ),
        CompareWith::EveryPair => "Every pair of groups".into(),
        CompareWith::Pairs => "The chosen pairs".into(),
    };
    let inside = match spec.one_row_is {
        OneRowIs::Experiment => ", inside each experiment",
        _ => "",
    };
    format!(
        "{what}{inside}, for each of the {} measures. Compared {}.",
        measures_of(outcome).len(),
        match spec.compare_as {
            CompareAs::Ratios => "as ratios",
            CompareAs::Differences => "as measured",
        }
    )
}

/// The comparisons as one table: the measure on each block's first row,
/// the p inside the measure, and the p across the measures.
fn comparisons_table(outcome: &Outcome) -> View {
    let p = gp();
    let n = measures_of(outcome).len();
    let [_, estimate, interval, within] = words::comparison_headers(&outcome.spec, outcome);
    let across = format!("p, {n} measures ({})", across_name(n));
    let widths = [90.0, 0.0, 100.0, 120.0, 110.0, 170.0];
    let cell = |s: String, i: usize, head: bool| {
        let mut x = t(s).number_of_lines(1);
        if head {
            x = x.font_weight(FontWeight::SEMIBOLD);
        }
        if i == 1 {
            view().flex_1().min_w(px(0.0)).child(x)
        } else if i == 0 {
            view().w(px(widths[0])).flex_none().child(x)
        } else {
            view()
                .w(px(widths[i]))
                .flex_none()
                .items_end()
                .child(x.tabular_nums())
        }
    };
    let row_of = |cells: [String; 6], head: bool| {
        let mut r = view()
            .flex_row()
            .items_center()
            .px(px(look::GAP_6))
            .h(move || px(look::row()));
        for (i, c) in cells.into_iter().enumerate() {
            r = r.child(cell(c, i, head));
        }
        if head {
            r.bg(p.ink(look::ROW_HOVER))
        } else {
            r.border_t(px(look::HAIRLINE)).border_t_color(p.line)
        }
    };
    let mut table = view()
        .w_full()
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .overflow_hidden()
        .test_id("measure-comparisons")
        .child(row_of(
            [
                "Measure".into(),
                "Comparison".into(),
                estimate,
                interval,
                within,
                across,
            ],
            true,
        ));
    let mut last: Option<String> = None;
    for c in &outcome.result.comparisons {
        let [name, est, ci, pw] = words::comparison_row(&outcome.spec, c);
        let m = c.measure.clone().unwrap_or_default();
        let shown = if last.as_ref() == Some(&m) {
            String::new()
        } else {
            m.clone()
        };
        last = Some(m);
        let pa = c.p_across.map_or("—".into(), words::p_value);
        table = table.child(row_of([shown, name, est, ci, pw, pa], false));
    }
    table
}

pub(super) fn result_body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    let head = column()
        .gap(px(look::GAP_4))
        .children(guide_band(d))
        .child(title("Compare groups"))
        .child(dynamic(move || {
            let outcome = ui.outcome.get()?;
            let dim = dimmed(ui);
            let mut col = column()
                .gap(px(look::GAP_4))
                .child(prose(result_prose(&outcome)));
            // A sentence for each measure, with the p across the measures.
            for m in measures_of(&outcome) {
                let said: Vec<String> = outcome
                    .result
                    .comparisons
                    .iter()
                    .filter(|c| c.measure.as_deref() == Some(m.as_str()))
                    .map(|c| words::typographic(&c.sentence))
                    .collect();
                col = col.child(
                    t(format!("{m}: {}", said.join(" ")))
                        .text_color(if dim { p.muted } else { p.text })
                        .w_full()
                        .max_w(|| px(look::reading_measure()))
                        .test_id("measure-sentence"),
                );
            }
            Some(
                col.child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(look::GAP_8))
                        .child(t("Test").text_color(p.muted))
                        .child(bold(words::typographic(&outcome.result.test)))
                        .child(
                            small_button("Change…", Kind::Plain, true, move || {
                                super::open_choose(ui)
                            })
                            .test_id("measure-change-test"),
                        ),
                ),
            )
        }));
    // The figure as wide as the panels want, at most the middle column.
    let n = several(d).measures.len() as f32;
    let width = (220.0 * n + 60.0)
        .min(d.middle.max(figures::FIGURE_MAX_WIDTH * 0.75))
        .max(figures::FIGURE_MAX_WIDTH * 0.75);
    let results = column()
        .gap(px(look::GAP_8))
        .pt(px(look::GAP_6))
        .child(figure_cell_wide(d, a, ui, width))
        .child(dynamic(move || {
            let outcome = ui.outcome.get()?;
            let dim = dimmed(ui);
            Some(
                column()
                    .gap(px(look::GAP_6))
                    .opacity(if dim { 0.45 } else { 1.0 })
                    .child(prose(words::overall(&outcome)))
                    .child(comparisons_table(&outcome)),
            )
        }));
    let (nd, na) = (d.clone(), a.clone());
    let notes_view = view().child(dynamic(move || result_notes(&nd, &na, ui)));
    beside_notes(d.beside, head, results, notes_view)
}

fn result_notes(d: &Rc<PageData>, _a: &Actions, ui: MeasureUi) -> Option<View> {
    let outcome = ui.outcome.get()?;
    let s = several(d);
    let n = measures_of(&outcome).len();
    let m = outcome.result.comparisons.len();
    let warnings: Vec<View> = outcome
        .result
        .checks
        .iter()
        .filter(|c| c.level == "warn")
        .map(|c| check(words::typographic(&c.text), true))
        .collect();
    let mut oks = Vec::new();
    // Opened from a Guide (`p2-explore-from-guide`): its design came along.
    let from = d.facts.from_guide.as_ref();
    if from.is_some() {
        oks.push(check(
            format!(
                "Opened from the Guide with its design: the groups, what one row is, the control and {}. Change any of them in What we know; the Guide keeps its own.",
                match outcome.spec.compare_as {
                    CompareAs::Ratios => "ratios",
                    CompareAs::Differences => "differences",
                }
            ),
            false,
        ));
    }
    let how = match outcome.spec.compare_as {
        CompareAs::Ratios => "as ratios",
        CompareAs::Differences => "as measured",
    };
    let inside = match outcome.spec.one_row_is {
        OneRowIs::Experiment => format!(
            "inside each of the {} experiments",
            ui.grid.with(|g| blocks(g, s).len())
        ),
        _ => "as separate samples".into(),
    };
    oks.push(check(
        format!("{n} measures, each compared on its own, the same way: {how}, {inside}."),
        false,
    ));
    let within = outcome
        .result
        .comparisons
        .first()
        .and_then(|c| match c.correction.as_str() {
            "dunnett" => {
                Some("Dunnett’s test keeps the chance of a false alarm at 5% inside a measure; ")
            }
            "tukey" => {
                Some("Tukey’s test keeps the chance of a false alarm at 5% inside a measure; ")
            }
            _ => None,
        })
        .unwrap_or("");
    oks.push(check(
        format!(
            "{m} comparisons, {} in each measure. {within}{} adjustment keeps it at 5% across the {} measures, as the RT-qPCR Guide does across its targets. From 10 measures it is Benjamini and Hochberg’s, which holds the share of false alarms instead.",
            m / n.max(1),
            across_name(n),
            n
        ),
        false,
    ));
    let most = outcome.groups.iter().map(|g| g.n).max().unwrap_or(0);
    if most > 0 && most < 8 {
        oks.push(check(
            format!(
                "{most} values in a group are too few for a test of their shape to tell anything; the dots show no value far from the rest."
            ),
            false,
        ));
    }
    let left = d.facts.left_out.len();
    oks.push(check(
        if left == 0 {
            "No value left out.".to_string()
        } else {
            format!(
                "{} left out, said in the methods.",
                words::plural(left, "value", "values")
            )
        },
        false,
    ));
    let control = outcome
        .spec
        .control
        .clone()
        .unwrap_or_else(|| "the control".into());
    let not_told = outcome
        .result
        .comparisons
        .iter()
        .filter(|c| c.p_across.is_some_and(|p| p >= 0.05))
        .count();
    if from.is_some() {
        let mut names: Vec<String> = Vec::new();
        for g in &outcome.groups {
            if !names.contains(&g.group) {
                names.push(g.group.clone());
            }
        }
        oks.push(check(
            format!(
                "The colours are the Guide’s project’s: {} look the same here as in the Guide’s figures.",
                words::list(&names)
            ),
            false,
        ));
    }
    let look_at = if from.is_some() {
        "Change…: a rank test, every pair, or another figure, without touching the Guide. Save Session… keeps this session inside the Guide’s project folder, beside its results.".to_string()
    } else {
        format!(
            "each panel’s own axis: the measures can differ a hundredfold, so each is drawn on its own scale. {not_told} of the {m} comparisons cannot be told from {control} once the {n} measures are counted."
        )
    };
    Some(notes(warnings, oks, Some(look_at)))
}

/// The footer's words for the result: "6 comparisons with Vehicle across
/// 3 measures."
pub(super) fn result_footer(outcome: &Outcome) -> String {
    let m = outcome.result.comparisons.len();
    let n = measures_of(outcome).len();
    let whom = match outcome.spec.compare {
        CompareWith::Control => format!(
            " with {}",
            outcome.spec.control.as_deref().unwrap_or("the control")
        ),
        CompareWith::EveryPair => ", every pair,".into(),
        CompareWith::Pairs => ", the chosen pairs,".into(),
    };
    format!(
        "{}{whom} across {n} measures.",
        words::plural(m, "comparison", "comparisons")
    )
}
