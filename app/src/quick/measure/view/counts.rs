//! Counts, as drawn and approved (Q1197–Q1200): Your numbers
//! (`p4-counts-table`): the layout cards with Counts picked, the grid, and
//! what each count is, asked as always (Q1197), with a table of each
//! sample's share made when cells were counted; Test the counts
//! (`p4-counts-result`, `p4-counts-larger`): the sentence leading with the
//! shares (Q1198), the bars beside the grid, the shares, and the
//! difference, risk ratio and odds ratio of a two-by-two table or each
//! pair of a larger one (Q1199); and Change….

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{CountIs, CountsFacts, CountsTest, QuickFrom};

use super::table::{Width::*, table};
use super::{
    Actions, PageData, check, choice, dimmed, figure_cell_wide, grid_column, layout_cards, note,
    notes, prose, stop, tag, title, track,
};
use crate::guide::figures;
use crate::look;
use crate::quick::guided::view::{beside_notes, bold, column, t};
use crate::quick::measure::counts as model;
use crate::quick::measure::grid::Grid;
use crate::quick::measure::spec::{self, Waiting};
use crate::quick::measure::{CountsDraft, MeasureUi, Outcome, Panel, words};
use crate::quick::view::{gp, line, pill, small_button};
use crate::welcome::widgets::Kind;

fn facts(d: &PageData) -> CountsFacts {
    d.facts.counts.clone().unwrap_or_default()
}

fn pct(v: f64) -> String {
    format!("{}%", (100.0 * v).round() as i64)
}

fn sig2(v: f64) -> String {
    words::sig(v, 2)
}

/// "Did not respond" shortened for a narrow table: "Did not".
fn short(head: &str) -> String {
    let w: Vec<&str> = head.split(' ').collect();
    if w.len() > 2 && w[0].eq_ignore_ascii_case("did") && w[1] == "not" {
        "Did not".into()
    } else {
        head.to_string()
    }
}

fn lower_first(s: &str) -> String {
    model::in_sentence(s)
}

fn upper_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| {
        f.to_uppercase().collect::<String>() + c.as_str()
    })
}

/// The table's counts with its rows' and columns' names.
/// "respond" from "responded"; else "have" before it ("have Ki67").
fn infinitive(outcome: &str) -> String {
    match outcome.strip_suffix("ed") {
        Some(stem) if !outcome.contains(' ') => stem.to_string(),
        _ => format!("have {outcome}"),
    }
}

/// "responding" from "responded"; "dying" from "died".
fn gerund(outcome: &str) -> String {
    if outcome.contains(' ') {
        return outcome.to_string();
    }
    if let Some(stem) = outcome.strip_suffix("ied") {
        format!("{stem}ying")
    } else if let Some(stem) = outcome.strip_suffix("ed") {
        format!("{stem}ing")
    } else {
        outcome.to_string()
    }
}

/// A counts table: its rows' and columns' names, and the counts.
type Read = (Vec<String>, Vec<String>, Vec<Vec<f64>>);

fn read(grid: &Grid, c: &CountsFacts) -> Option<Read> {
    let shape = model::shape(grid, c.picked)?;
    let (rows, cols) = model::names(grid, &shape);
    Some((rows, cols, model::table(grid, &shape)))
}

// ---- Your numbers ---------------------------------------------------------------

fn numbers_prose(d: &PageData, grid: &Grid) -> String {
    let c = facts(d);
    let (count_word, _) = model::count_words(&d.facts);
    let Some((rows, cols, counts)) = read(grid, &c) else {
        return "How many fell in each box: a row for each group (KRAS wild-type, KRAS mutant), a column for each outcome (Responded, Did not respond).".into();
    };
    let n = counts.iter().flatten().count();
    let by = if c.rows_name.is_empty() {
        String::new()
    } else {
        format!(", by {}", c.rows_name)
    };
    // "how many organoid lines responded or not" when the first column is
    // a verb; else how many fell in each box.
    let verb = lower_first(&cols[0]);
    let what = if cols.len() == 2 && verb.ends_with("ed") && !verb.contains(' ') {
        format!("how many {count_word} {verb} or not{by}")
    } else {
        format!("how many {count_word} fell in each box{by}")
    };
    format!(
        "{n} counts in {} rows and {} columns: {what}. A table of one row a person, with a word in each column, is counted for you.",
        rows.len(),
        cols.len()
    )
}

/// The question: what each count is (Q1197), and with cells said, what
/// to do instead.
fn question_box(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> Option<View> {
    let p = gp();
    let c = facts(d);
    let known = c.each_is.clone()?;
    let guessed = known.from != QuickFrom::Told;
    let grid = ui.grid.get_untracked();
    let (_, _, counts) = read(&grid, &c)?;
    let total: f64 = counts.iter().flatten().sum();
    let (count_word, _) = model::count_words(&d.facts);
    let mut q = view()
        .gap(px(look::GAP_6))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .bg(p.chrome)
        .max_w(px(780.0))
        .test_id("measure-counts-question")
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(bold("What is each count?"))
                .child(guessed.then(|| tag("Guess"))),
        );
    for (answer, title_, detail) in [
        (
            CountIs::Person,
            "A separate person or sample, each counted once".to_string(),
            format!(
                "{} {count_word}, each its own: Fisher’s exact test (or chi-square) compares them as they are.",
                words::num(total)
            ),
        ),
        (
            CountIs::Cells,
            "Cells, fields or wells from a few samples".to_string(),
            "Then the counts are not separate: 400 cells from two cultures are two cultures, not 400. Sandhill makes a table of each sample’s share for Groups side by side instead, and tests the samples.".to_string(),
        ),
    ] {
        let pick = a.each_count.clone();
        q = q.child(choice(
            known.value == answer,
            &title_,
            &detail,
            Some(Rc::new(move || pick(answer))),
            &format!("measure-each-count-{answer:?}").to_lowercase(),
        ));
    }
    if guessed {
        let why = match known.value {
            CountIs::Person => {
                "Sandhill guesses the first because the numbers are small and the rows are named as groups, not as samples. Only you know what was counted."
            }
            CountIs::Cells => {
                "Sandhill guesses the second because the counts run to hundreds, or a column is named for cells. Only you know what was counted."
            }
        };
        let confirm = a.each_count.clone();
        let value = known.value;
        q = q.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(line(why, p.muted).flex_1().min_w(px(0.0)))
                .child(
                    small_button("That Is Right", Kind::Primary, true, move || confirm(value))
                        .test_id("measure-that-is-right"),
                ),
        );
    }
    Some(q)
}

/// Counts of cells said (Q1197): a table of each sample's share, made a
/// press away, or what the table needs for one.
fn shares_box(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let made = ui.grid.with_untracked(|g| model::shares(g, &d.facts));
    match made {
        Some((grid, first)) => {
            let make = a.make_shares.clone();
            let groups = words::list(&grid.groups);
            column()
                .gap(px(look::GAP_6))
                .max_w(px(780.0))
                .child(stop(
                    "Tested as samples, not as counts".into(),
                    format!(
                        "Each row is a sample: Sandhill makes a table of each sample’s share of {} (in per cent) with a column for each group ({groups}), for Groups side by side, which tests the samples.",
                        lower_first(&first)
                    ),
                ))
                .child(
                    view().flex_row().child(
                        small_button("Make a Table of Shares", Kind::Primary, true, move || make())
                            .test_id("measure-make-shares"),
                    ),
                )
        }
        None => stop(
            "Give each sample its own row".into(),
            "Counts of cells from a few samples are tested as the samples’ shares. Put each sample in a row of its own, named with its group and a number (Ctrl 1, Ctrl 2, siKD 1, siKD 2), at least two in each group.".into(),
        ),
    }
}

pub(super) fn numbers_body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let pd = d.clone();
    let head = column()
        .gap(px(look::GAP_4))
        .child(title("Your numbers"))
        .child(ui.grid.with_untracked(|g| layout_cards(a, &d.facts, g)))
        .child(dynamic(move || {
            prose(ui.grid.with(|g| numbers_prose(&pd, g)))
        }));
    let mut results = column()
        .gap(px(look::GAP_8))
        .pt(px(look::GAP_6))
        .child(grid_column(d, a, ui));
    let waiting = ui.grid.with_untracked(|g| spec::waiting(&d.facts, g));
    // Counts or measurements first (Q1212), then what each count is.
    if matches!(waiting, Some(Waiting::Numbers)) {
        results = results.children(super::numbers_box(d, a, ui));
    } else if d.asking || matches!(waiting, Some(Waiting::EachCount)) {
        results = results.children(question_box(d, a, ui));
    }
    if matches!(waiting, Some(Waiting::Cells)) {
        results = results.child(shares_box(d, a, ui));
    }
    let nd = d.clone();
    let notes_view = view().child(dynamic(move || numbers_notes(&nd, ui)));
    beside_notes(d.beside, head, results, notes_view)
}

fn numbers_notes(d: &Rc<PageData>, ui: MeasureUi) -> View {
    let c = facts(d);
    let (count_word, _) = model::count_words(&d.facts);
    let (waiting, read) = ui.grid.with(|g| (spec::waiting(&d.facts, g), read(g, &c)));
    let mut warnings = Vec::new();
    match &waiting {
        Some(Waiting::Numbers) => warnings.push(check(super::NUMBERS_NOTE, true)),
        Some(Waiting::EachCount) => warnings.push(check(
            "What each count is decides whether the counts can be tested as they are, and only you know it. Answer it under the table.",
            true,
        )),
        Some(w @ (Waiting::Cells | Waiting::NotCount(..) | Waiting::Few(_) | Waiting::OneGroup)) => {
            warnings.push(check(words::waiting_footer(w), true))
        }
        _ => {}
    }
    let mut oks = Vec::new();
    let mut look_at = None;
    if let Some((rows, cols, counts)) = read {
        let total: f64 = counts.iter().flatten().sum();
        oks.push(check(
            format!(
                "{} whole numbers, {} in all.",
                counts.iter().flatten().count(),
                words::num(total)
            ),
            false,
        ));
        oks.push(check(
            if rows.len() == 2 && cols.len() == 2 {
                "Two rows and two columns: Fisher’s exact test, which needs no large counts.".to_string()
            } else {
                format!(
                    "{} rows and {} columns: chi-square, or Fisher’s exact test when a box expects fewer than 5; then each pair of rows.",
                    rows.len(),
                    cols.len()
                )
            },
            false,
        ));
        let totals: Vec<f64> = counts.iter().map(|r| r.iter().sum()).collect();
        let cells = model::each_is(&d.facts) == Some(CountIs::Cells);
        let large = totals.iter().all(|t| *t >= 100.0);
        if cells {
            look_at = Some(format!(
                "the samples: {} rows, each a sample. In the table of shares each counts once, however many cells it holds.",
                rows.len()
            ));
        } else if large {
            look_at = Some(
                "the shares, not only the p-value: with large counts a small difference can have a small p."
                    .to_string(),
            );
        } else if let Some((i, &n)) = totals
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(b.1))
            .filter(|(_, n)| **n > 0.0)
        {
            let x = counts[i][0];
            look_at = Some(format!(
                "the totals of each row ({}). Shares from a handful move a lot: {} of {} is {}, and one more would make it {}.",
                words::list(&totals.iter().map(|t| words::num(*t)).collect::<Vec<_>>()),
                words::num(x),
                words::num(n),
                pct(x / n),
                pct((x + 1.0).min(n) / n)
            ));
        }
        let _ = count_word;
    }
    notes(warnings, oks, look_at)
}

// ---- The result ---------------------------------------------------------------------

fn test_name(t: Option<CountsTest>) -> &'static str {
    match t {
        Some(CountsTest::Chisq) => "Chi-square",
        Some(CountsTest::Trend) => "Test for trend (Cochran–Armitage)",
        _ => "Fisher’s exact test",
    }
}

fn result_prose(outcome: &Outcome) -> String {
    let Some(ct) = outcome.spec.counts.as_ref() else {
        return String::new();
    };
    let n = outcome.result.counts.as_ref().map_or(0.0, |r| r.n);
    let cw = ct.count_word.clone().unwrap_or_else(|| "samples".into());
    let by = ct
        .rows_name
        .as_deref()
        .map_or_else(|| "row".to_string(), lower_first);
    let what = ct
        .outcome
        .as_deref()
        .map_or_else(|| "column".to_string(), |o| format!("whether they {o}"));
    if ct.rows.len() == 2 && ct.columns.len() == 2 {
        format!(
            "{} {cw}, each counted once, by {by} and by {what}. The two shares are compared by Fisher’s exact test.",
            words::num(n)
        )
    } else {
        format!(
            "{} {cw}, each counted once, by {by} and by {what}. {} rows: one test across them{}.",
            words::num(n),
            words::number_word_cap(ct.rows.len()),
            // R pairs three rows or more; two are compared by the one test.
            if ct.rows.len() < 3 || ct.three.as_deref() == Some("all") {
                ""
            } else {
                ", then each pair"
            }
        )
    }
}

fn shares_table(outcome: &Outcome) -> Option<View> {
    let ct = outcome.spec.counts.as_ref()?;
    let r = outcome.result.counts.as_ref()?;
    let first = ct.columns.first()?.clone();
    let mut head = vec![String::new()];
    head.extend(ct.columns.iter().map(|c| short(c)));
    head.push(format!("Share {}", lower_first(&short(&first))));
    head.push("95% interval".into());
    let rows = ct
        .rows
        .iter()
        .map(|row| {
            let cells: Vec<&sandhill_proto::CountsCell> =
                r.rows.iter().filter(|c| &c.row == row).collect();
            let mut out = vec![row.clone()];
            out.extend(cells.iter().map(|c| words::num(c.count)));
            let lead = cells.first();
            out.push(lead.and_then(|c| c.share).map_or("—".into(), pct));
            out.push(match lead.map(|c| (c.low, c.high)) {
                Some((Some(lo), Some(hi))) => format!("{} to {}", pct(lo), pct(hi)),
                _ => "—".into(),
            });
            out
        })
        .collect();
    let mut widths = vec![Least(130.0)];
    widths.extend(ct.columns.iter().map(|_| Least(90.0)));
    widths.extend([Least(130.0), Least(130.0)]);
    Some(table(head, rows, &widths, "measure-counts-shares"))
}

fn measures_table(outcome: &Outcome) -> Option<View> {
    let ct = outcome.spec.counts.as_ref()?;
    let r = outcome.result.counts.as_ref()?;
    if r.measures.is_empty() {
        return None;
    }
    let outcome_word = ct
        .outcome
        .clone()
        .unwrap_or_else(|| "the first column".into());
    let find = |m: &str| r.measures.iter().find(|x| x.measure == m);
    let d = find("difference")?;
    let shortname = |s: &str| {
        let both = ct.rows.iter().all(|r| r.contains(' '))
            && ct
                .rows
                .iter()
                .map(|r| r.split(' ').next())
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == 1;
        if both {
            s.split_once(' ')
                .map_or(s.to_string(), |(_, rest)| rest.to_string())
        } else {
            s.to_string()
        }
    };
    let head = format!(
        "{} against {}",
        upper_first(&shortname(&d.of)),
        shortname(&d.against)
    );
    let fmt_points = |v: f64| {
        let p = (100.0 * v).round() as i64;
        if p < 0 {
            format!("−{}", -p)
        } else {
            p.to_string()
        }
    };
    let interval = |lo: Option<f64>, hi: Option<f64>, f: &dyn Fn(f64) -> String| match (lo, hi) {
        (Some(a), Some(b)) => format!("{} to {}", f(a), f(b)),
        _ => "—".into(),
    };
    let ratio = |v: f64| {
        if v.is_finite() {
            sig2(v)
        } else {
            "no end".into()
        }
    };
    let mut rows = vec![vec![
        "Difference in shares".to_string(),
        d.estimate
            .map_or("—".into(), |v| format!("{} points", fmt_points(v))),
        interval(d.low, d.high, &fmt_points),
        String::new(),
        format!(
            "how many more (here {}) of every 100 {outcome_word}",
            if d.estimate.is_some_and(|v| v < 0.0) {
                "fewer"
            } else {
                "more"
            }
        )
        .replace("more (here more)", "more"),
    ]];
    if let Some(rr) = find("risk_ratio") {
        rows.push(vec![
            "Risk ratio".into(),
            rr.estimate
                .map_or("—".into(), |v| format!("{} times", ratio(v))),
            interval(rr.low, rr.high, &ratio),
            String::new(),
            format!("how many times as likely to {}", infinitive(&outcome_word)),
        ]);
    }
    if let Some(o) = find("odds_ratio") {
        rows.push(vec![
            "Odds ratio".into(),
            o.estimate.map_or("—".into(), ratio),
            interval(o.low, o.high, &ratio),
            String::new(),
            format!(
                "the odds of {}, times; Fisher’s {}",
                gerund(&outcome_word),
                o.p.map_or("p = NA".into(), words::p_words)
            ),
        ]);
    }
    Some(table(
        vec![
            head,
            "Value".into(),
            "95% interval".into(),
            String::new(),
            "What it is".into(),
        ],
        rows,
        &[
            Least(170.0),
            Least(100.0),
            Least(120.0),
            Least(8.0),
            Sentence,
        ],
        "measure-counts-measures",
    ))
}

fn pairs_table(outcome: &Outcome) -> Option<View> {
    let r = outcome.result.counts.as_ref()?;
    if r.pairs.is_empty() {
        return None;
    }
    let m = r.pairs.len();
    let rows = r
        .pairs
        .iter()
        .map(|pr| {
            vec![
                format!("{} against {}", pr.row, pr.against),
                match (pr.share, pr.share_against) {
                    (Some(a), Some(b)) => format!("{} against {}", pct(a), pct(b)),
                    _ => "—".into(),
                },
                pr.p.map_or("—".into(), words::p_value),
                pr.p_adjusted.map_or("—".into(), words::p_value),
            ]
        })
        .collect();
    Some(table(
        vec![
            "Compared".into(),
            "Shares".into(),
            "p (Fisher’s)".into(),
            format!("p, {m} pairs (Holm’s)"),
        ],
        rows,
        &[Least(210.0), Least(170.0), Least(120.0), Least(150.0)],
        "measure-counts-pairs",
    ))
}

fn test_detail(outcome: &Outcome) -> String {
    let r = outcome.result.counts.as_ref();
    let ct = outcome.spec.counts.as_ref();
    let two = ct.is_some_and(|c| c.rows.len() == 2 && c.columns.len() == 2);
    let small = r.and_then(|r| r.smallest_expected).is_some_and(|e| e < 5.0);
    match r.and_then(|r| r.test) {
        Some(CountsTest::Fisher) if two => "two-sided".into(),
        Some(CountsTest::Fisher) if small => {
            "in place of chi-square: a box expects fewer than 5".into()
        }
        Some(CountsTest::Fisher) => "exact, chosen in Change…".into(),
        Some(CountsTest::Chisq) => "every box expects 5 or more".into(),
        Some(CountsTest::Trend) => "the rows in their order".into(),
        None => String::new(),
    }
}

pub(super) fn result_body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    let pairs = d.facts.pairs.clone();
    let head = column()
        .gap(px(look::GAP_4))
        .child(title("Test the counts"))
        .child(dynamic(move || {
            let outcome = ui.outcome.get()?;
            let dim = dimmed(ui);
            Some(
                column()
                    .gap(px(look::GAP_4))
                    .child(prose(result_prose(&outcome)))
                    .child(
                        t(words::typographic(&outcome.sentence))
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
                            .child(t("Test").text_color(p.muted))
                            .child(bold(
                                test_name(outcome.result.counts.as_ref().and_then(|r| r.test))
                                    .to_string(),
                            ))
                            .child(t(test_detail(&outcome)).text_color(p.muted))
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
    let width = figures::FIGURE_MAX_WIDTH * 0.7;
    let fits = d.middle >= width + look::GAP_12 + 360.0;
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
    let mut results = column()
        .gap(px(look::GAP_8))
        .pt(px(look::GAP_6))
        .child(figure_and_grid)
        .child(dynamic(move || {
            let outcome = ui.outcome.get()?;
            Some(
                column()
                    .gap(px(look::GAP_6))
                    .opacity(if dimmed(ui) { 0.45 } else { 1.0 })
                    .children(shares_table(&outcome))
                    .children(measures_table(&outcome))
                    .children(pairs_table(&outcome)),
            )
        }));
    if !fits {
        results = results.child(grid_column(d, a, ui));
    }
    let notes_view = view().child(dynamic(move || result_notes(ui)));
    beside_notes(d.beside, head, results, notes_view)
}

fn result_notes(ui: MeasureUi) -> Option<View> {
    let outcome = ui.outcome.get()?;
    let checks = &outcome.result.checks;
    let warnings: Vec<View> = checks
        .iter()
        .filter(|c| c.level == "warn")
        .map(|c| check(words::typographic(&c.text), true))
        .collect();
    let oks: Vec<View> = checks
        .iter()
        .filter(|c| c.level == "ok")
        .map(|c| check(words::typographic(&c.text), false))
        .collect();
    let r = outcome.result.counts.as_ref()?;
    let ct = outcome.spec.counts.as_ref()?;
    let cw = ct.count_word.clone().unwrap_or_else(|| "samples".into());
    let look_at = if !r.measures.is_empty() {
        let fewest = r
            .rows
            .iter()
            .filter(|c| Some(&c.column) == ct.columns.first())
            .map(|c| c.count)
            .fold(f64::INFINITY, f64::min);
        format!(
            "the difference in shares and its interval, before the odds ratio. With {} in one row, the odds ratio is small and unsure; the shares are what a reader can picture.",
            words::num(fewest)
        )
    } else if !r.pairs.is_empty() {
        // A row that differs from none of the others.
        let none = ct.rows.iter().find(|row| {
            r.pairs
                .iter()
                .filter(|pr| pr.row == **row || pr.against == **row)
                .all(|pr| pr.p_adjusted.is_some_and(|p| p >= 0.05))
        });
        let totals: Vec<f64> = ct
            .rows
            .iter()
            .filter_map(|row| r.rows.iter().find(|c| &c.row == row).map(|c| c.total))
            .collect();
        let lo = totals.iter().cloned().fold(f64::INFINITY, f64::min);
        let hi = totals.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        match none {
            Some(row) => format!(
                "{}. It differs from none of the others: with {} to {} {cw} {}, only the largest gaps show.",
                lower_first(row),
                words::num(lo),
                words::num(hi),
                sandhill_proto::with_article(ct.rows_word.as_deref().unwrap_or("row"))
            ),
            None => "each pair’s interval of shares: with a few in each row, only large gaps show."
                .into(),
        }
    } else {
        "the shares, not only the p-value: with large counts a small difference can have a small p."
            .into()
    };
    Some(notes(warnings, oks, Some(look_at)))
}

/// The footer's words for the result: "2 by 2, 30 organoid lines:
/// Fisher’s exact test."
pub(super) fn result_footer(outcome: &Outcome) -> String {
    let (Some(ct), Some(r)) = (outcome.spec.counts.as_ref(), outcome.result.counts.as_ref()) else {
        return String::new();
    };
    let cw = ct.count_word.clone().unwrap_or_else(|| "samples".into());
    let base = format!(
        "{} by {}, {} {cw}",
        ct.rows.len(),
        ct.columns.len(),
        words::num(r.n)
    );
    let warns: Vec<&str> = outcome
        .result
        .checks
        .iter()
        .filter(|c| c.level == "warn")
        .map(|c| c.kind.as_str())
        .collect();
    if warns.is_empty() {
        return format!("{base}: {}.", test_name(r.test));
    }
    let said = if warns.contains(&"expected") {
        ": a box expects fewer than 5"
    } else {
        ""
    };
    format!(
        "{base}. {}{said}.",
        words::plural(warns.len(), "warning", "warnings")
    )
}

// ---- Change… ------------------------------------------------------------------------

fn draft(ui: MeasureUi) -> Option<CountsDraft> {
    ui.panel.with(|panel| match panel {
        Panel::Choose(c) => Some(c.counts.clone().unwrap_or_default()),
        _ => None,
    })
}

fn set(ui: MeasureUi, change: impl Fn(&mut CountsDraft)) {
    ui.panel.update(|panel| {
        if let Panel::Choose(c) = panel {
            let mut x = c.counts.clone().unwrap_or_default();
            change(&mut x);
            c.counts = Some(x);
        }
    });
}

pub(super) fn choose_body(d: &Rc<PageData>, _a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    let (rows, cols, small) = ui
        .outcome
        .with_untracked(|o| {
            o.as_ref().and_then(|o| {
                let ct = o.spec.counts.as_ref()?;
                let small = o
                    .result
                    .counts
                    .as_ref()
                    .and_then(|r| r.smallest_expected)
                    .is_some_and(|e| e < 5.0);
                Some((ct.rows.len(), ct.columns.len(), small))
            })
        })
        .unwrap_or((2, 2, false));
    let two = rows == 2 && cols == 2;
    let head = column()
        .gap(px(look::GAP_4))
        .child(title("Test the counts: the test"))
        .child(prose(
            "Sandhill picks the test from the table’s size and its counts. The others that fit are under it, each with when to use it.",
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
        let dr = draft(ui)?;
        let mut col = column().gap(px(look::GAP_8));
        if rows > 2 {
            col = col
                .child(
                    row()
                        .child(label("Three or more"))
                        .child(
                            track()
                                .child(pill("Across the table, then each pair (Holm’s)", !dr.all, move || {
                                    set(ui, |d| d.all = false)
                                }))
                                .child(pill("Across the table only", dr.all, move || {
                                    set(ui, |d| d.all = true)
                                })),
                        ),
                )
                .child(
                    row()
                        .child(label("The rows"))
                        .child(
                            track()
                                .child(pill("In an order", dr.ordered, move || set(ui, |d| d.ordered = true)))
                                .child(pill("Not in an order", !dr.ordered, move || {
                                    set(ui, |d| {
                                        d.ordered = false;
                                        if d.test == Some(CountsTest::Trend) {
                                            d.test = None;
                                        }
                                    })
                                })),
                        )
                        .child(line(
                            "Stages, grades and doses are in an order; other rows may not be.",
                            p.muted,
                        )),
                );
        }
        let sug = if two || small { CountsTest::Fisher } else { CountsTest::Chisq };
        let sug_on = dr.test.is_none() || dr.test == Some(sug);
        let reasons: Vec<String> = if two {
            vec![
                "Two rows and two columns: Fisher’s exact test works out p exactly, whatever the counts.".into(),
                "Each count is a separate person or sample (you said).".into(),
            ]
        } else if small {
            vec![
                format!("{rows} rows and {cols} columns, and a box expects fewer than 5: chi-square is then too rough, so Fisher’s exact test."),
                "Each count is a separate person or sample (you said).".into(),
            ]
        } else {
            vec![
                format!("{rows} rows and {cols} columns, every box expecting 5 or more: chi-square fits."),
                "Each count is a separate person or sample (you said).".into(),
            ]
        };
        let mut sug_card = view()
            .gap(px(look::GAP_4))
            .p(px(look::GAP_8))
            .rounded(px(look::RADIUS))
            .border(px(if sug_on { 1.0 } else { look::HAIRLINE }))
            .border_color(if sug_on { p.text } else { p.line })
            .max_w(px(780.0))
            .test_id("measure-counts-suggested")
            .on_press(move || set(ui, |d| d.test = None))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_6))
                    .child(bold(test_name(Some(sug))))
                    .child(tag("Suggested")),
            );
        for r in reasons {
            sug_card = sug_card.child(line(format!("• {r}"), p.muted));
        }
        col = col.child(sug_card).child(bold("Other tests that fit"));
        let other = if sug == CountsTest::Fisher { CountsTest::Chisq } else { CountsTest::Fisher };
        let when = match other {
            CountsTest::Chisq => "For large counts, every box expecting 5 or more: the usual test then, and nearly the same p.",
            _ => "Exact, for any counts; slower for a large table, where chi-square gives nearly the same p.",
        };
        col = col.child(choice(
            dr.test == Some(other),
            test_name(Some(other)),
            when,
            Some(Rc::new(move || set(ui, |d| d.test = Some(other)))),
            "measure-counts-other",
        ));
        let trend_fits = rows >= 3 && cols == 2 && dr.ordered;
        col = col.child(choice(
            dr.test == Some(CountsTest::Trend),
            test_name(Some(CountsTest::Trend)),
            if trend_fits {
                "For rows in an order (stages, doses): whether the share rises or falls along them, one test with more power than the test across the table."
            } else if rows < 3 {
                "For three rows or more in an order; here two rows."
            } else {
                "For rows in an order and two columns: say the rows are in an order first."
            },
            trend_fits.then(|| Rc::new(move || set(ui, |d| d.test = Some(CountsTest::Trend))) as Rc<dyn Fn()>),
            "measure-counts-trend",
        ));
        col = col
            .child(bold("Tests that do not fit, and why"))
            .child(choice(
                false,
                "A t-test on the shares",
                "The counts are people or samples, not measurements: their shares are compared as counts.",
                None,
                "measure-counts-misfit-t",
            ))
            .child(choice(
                false,
                "McNemar’s test",
                "For the same people counted twice (before and after); here each is counted once.",
                None,
                "measure-counts-misfit-mcnemar",
            ));
        Some(col)
    }));
    let notes = column()
        .gap(px(look::GAP_8))
        .child(note(
            "How Sandhill chose",
            "From What we know: the table’s rows and columns, what each count is, and how many each box would expect if the rows did not differ.",
        ))
        .child(note("Nothing to install", "Fisher’s exact test, chi-square and the test for trend are R’s own."))
        .child(note(
            "The words",
            "Share: how many of a row’s fell in the first column. Risk ratio: how many times as likely. Odds ratio: the odds, times; unsure with small counts.",
        ));
    beside_notes(d.beside, head, results, notes)
}
