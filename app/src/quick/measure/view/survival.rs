//! Time to an event, as drawn and approved (Q1194–Q1200): Your numbers
//! (`p4-survival-table`): the layout cards with Time to an event picked,
//! the grid, and which value of the event column means it happened, asked
//! as always (Q1194); Compare survival (`p4-survival-curves`): the
//! sentence, the curves beside the grid, the medians and the hazard ratio
//! (each pair's with three groups or more); and Change…
//! (`p4-survival-choose`).

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{HazardMethod, QuickFrom, SurvivalFacts, SurvivalLayout, SurvivalTest};

use super::table::{Width::Least, table};
use super::{
    Actions, PageData, check, choice, dimmed, figure_cell_wide, grid_column, layout_cards, left,
    note, notes, prose, tag, title, track,
};
use crate::guide::figures;
use crate::look;
use crate::quick::guided::view::{beside_notes, bold, column, t};
use crate::quick::measure::grid::Grid;
use crate::quick::measure::spec::{self, Waiting};
use crate::quick::measure::survival as model;
use crate::quick::measure::{MeasureUi, Outcome, Panel, SurvivalDraft, words};
use crate::quick::view::{gp, line, pill, small_button};
use crate::welcome::widgets::Kind;

fn facts(d: &PageData) -> SurvivalFacts {
    d.facts.survival.clone().unwrap_or_default()
}

fn num(v: f64) -> String {
    words::num(v)
}

/// "still in remission" from "were still in remission": what a tick is,
/// after its person.
fn tick_words(without: &str) -> String {
    without
        .strip_prefix("were ")
        .or_else(|| without.strip_prefix("had "))
        .unwrap_or(without)
        .to_string()
}

/// What the log-rank test, or one of the times alone (`dropped`), does with
/// the `n` people who were last seen without the event.
fn last_seen(n: usize, w: &model::EventWords, dropped: bool) -> String {
    let tick = tick_words(&w.without);
    let people = words::plural(n, "person", "people");
    match (n, dropped) {
        (0, false) => format!(
            "Everyone {}: no one was {tick} when last seen, so every time counts in full.",
            w.happened
        ),
        (0, true) => {
            format!("It drops or miscounts anyone {tick} when last seen; here there is no one.")
        }
        (_, false) => format!(
            "{people} {tick} when last seen {} until then; nobody is dropped.",
            if n == 1 { "counts" } else { "count" }
        ),
        (_, true) => format!("It drops or miscounts the {people} {tick} when last seen."),
    }
}

/// "weeks" or "" as a time's unit for the words.
fn unit_after(unit: &str) -> String {
    if unit.is_empty() {
        String::new()
    } else {
        format!(" {unit}")
    }
}

// ---- Your numbers ---------------------------------------------------------------

fn numbers_prose(s: &SurvivalFacts, grid: &Grid) -> String {
    let Some(shape) = model::shape(grid, s.picked) else {
        return "One row a person: the time each was followed, whether the event happened (1 or 0), and the group.".into();
    };
    let w = model::event_words(&s.event_name);
    let n = model::data_rows(grid).len();
    let time = s.time_name.to_lowercase();
    match shape.layout {
        SurvivalLayout::Prism => format!(
            "{n} rows in Prism’s layout: the {time} each person was followed, then a column for each group holding 1 or 0. Read as one row a person."
        ),
        SurvivalLayout::Rows => {
            let group = shape
                .group
                .map(|g| {
                    format!(
                        ", and the {} they had",
                        model::heading(grid, g).to_lowercase()
                    )
                })
                .unwrap_or_default();
            format!(
                "{n} rows, one person each: the {time} each was followed, whether they {}{group}.",
                w.happened
            )
        }
    }
}

/// The question: which value means the event happened (Q1194).
fn question_box(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> Option<View> {
    let p = gp();
    let s = facts(d);
    let grid = ui.grid.get_untracked();
    let shape = model::shape(&grid, s.picked)?;
    let values = model::event_values(&grid, &shape);
    if values.len() > 2 {
        return None;
    }
    let known = s.event_value.clone()?;
    let guessed = known.from != QuickFrom::Told;
    let guess = model::guess_event(&values, &s.event_name);
    let other = model::other_value(&values, &guess);
    let w = model::event_words(&s.event_name);
    let tick = tick_words(&w.without);
    let unit = if s.time_unit.is_empty() {
        "that long".to_string()
    } else {
        format!("that many {}", s.time_unit)
    };
    let mut q = view()
        .gap(px(look::GAP_6))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .bg(look::liquid::washed(p.chrome))
        .max_w(px(780.0))
        .test_id("measure-survival-question")
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(bold(format!("What does {} say?", s.event_name)))
                .child(guessed.then(|| tag("Guess"))),
        );
    for (i, (value, title_, detail)) in [
        (
            guess.clone(),
            format!("{guess}: {}. {other}: {tick} when last seen", w.happened),
            format!(
                "{} is a person followed for {unit} without it: they count until then, then drop out of the curve (a tick on it).",
                crate::quick::guided::reads::pipeline::words::capital(&sandhill_proto::with_article(&other))
            ),
        ),
        (
            other.clone(),
            format!("{guess}: {tick} when last seen. {other}: {}", w.happened),
            "The other way round, as some trials write it.".to_string(),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let pick = a.event_value.clone();
        let v = value.clone();
        q = q.child(choice(
            known.value == value,
            &title_,
            &detail,
            Some(Rc::new(move || pick(v.clone()))),
            &format!("measure-event-{i}"),
        ));
    }
    if guessed {
        let mut sorted = values.clone();
        sorted.sort();
        let why = match sorted.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
            ["0", "1"] => "Sandhill guesses the first because the column is named for the event and holds only 1 and 0. Only you know which way your table writes it, and the other way round turns the answer over.".to_string(),
            ["1", "2"] => "Sandhill guesses the first because a column of 1 and 2 usually writes the event as 2 (as R’s survival package reads it). Only you know which way your table writes it.".to_string(),
            _ => format!(
                "Sandhill guesses the first because “{guess}” names the event. Only you know which way your table writes it."
            ),
        };
        let confirm = a.event_value.clone();
        let g = guess.clone();
        q = q.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(line(why, p.muted).flex_1().min_w(px(0.0)))
                .child(
                    small_button("That Is Right", Kind::Primary, true, move || {
                        confirm(g.clone())
                    })
                    .test_id("measure-that-is-right"),
                ),
        );
    }
    Some(q)
}

pub(super) fn numbers_body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let pd = d.clone();
    let head = column()
        .gap(px(look::GAP_4))
        .child(title("Your numbers"))
        .child(ui.grid.with_untracked(|g| layout_cards(a, &d.facts, g)))
        .child(dynamic(move || {
            let s = facts(&pd);
            prose(ui.grid.with(|g| numbers_prose(&s, g)))
        }));
    let mut results = column()
        .gap(px(look::GAP_8))
        .pt(px(look::GAP_6))
        .child(grid_column(d, a, ui));
    let asks = d.asking
        || ui
            .grid
            .with_untracked(|g| matches!(spec::waiting(&d.facts, g), Some(Waiting::EventValue(_))));
    if asks {
        results = results.children(question_box(d, a, ui));
    }
    let nd = d.clone();
    let na = a.clone();
    let notes_view = view().child(dynamic(move || numbers_notes(&nd, &na, ui)));
    beside_notes(d.beside, head, results, notes_view)
}

fn numbers_notes(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let s = facts(d);
    let w = model::event_words(&s.event_name);
    let (waiting, people, shape, rows, times, group_sizes, ticks) = ui.grid.with(|g| {
        let shape = model::shape(g, s.picked);
        let rows = model::data_rows(g);
        let times: Vec<f64> = shape
            .as_ref()
            .map(|sh| {
                rows.iter()
                    .filter_map(|&r| model::text(g, sh.time, r).parse::<f64>().ok())
                    .collect()
            })
            .unwrap_or_default();
        let sizes: Vec<(String, usize)> = shape
            .as_ref()
            .map(|sh| {
                model::groups(g, sh)
                    .into_iter()
                    .map(|name| {
                        let n = match (sh.layout, sh.group) {
                            (SurvivalLayout::Prism, _) => {
                                let c = sh
                                    .groups
                                    .iter()
                                    .copied()
                                    .find(|&c| model::heading(g, c) == name);
                                c.map_or(0, |c| {
                                    rows.iter()
                                        .filter(|&&r| !model::text(g, c, r).is_empty())
                                        .count()
                                })
                            }
                            (_, Some(c)) => rows
                                .iter()
                                .filter(|&&r| model::text(g, c, r) == name)
                                .count(),
                            _ => 0,
                        };
                        (name, n)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let ticks = shape.as_ref().map(|sh| {
            let values = model::event_values(g, sh);
            let event = s.event_value.as_ref().map_or_else(
                || model::guess_event(&values, &s.event_name),
                |k| k.value.clone(),
            );
            let other = model::other_value(&values, &event);
            (other, model::last_seen(g, sh, &event))
        });
        (
            spec::waiting(&d.facts, g),
            shape.as_ref().map(|sh| {
                let event = sh.event.map(|e| model::heading(g, e));
                (
                    model::lacks(g, sh),
                    words::uncounted(&model::uncounted(g, sh), event.as_deref()),
                    words::at_zero(&model::at_zero(g, sh)),
                    model::uncounted(g, sh).len(),
                )
            }),
            shape,
            rows.len(),
            times,
            sizes,
            ticks,
        )
    });
    let mut warnings = Vec::new();
    match &waiting {
        Some(Waiting::EventValue(name)) => warnings.push(check(
            format!(
                "Which value of {name} means it happened decides the whole answer, and only you know it. Answer it under the table."
            ),
            true,
        )),
        Some(w @ (Waiting::Marks(_) | Waiting::EventValues(_))) => {
            warnings.push(check(words::waiting_footer(w), true))
        }
        _ => {}
    }
    let (lacks, uncounted, at_zero, nobody) = people.unwrap_or_default();
    let complete = lacks.is_none() && !matches!(waiting, Some(Waiting::Marks(_)));
    warnings.extend(lacks.map(|l| check(words::lacks(&l, words::MOST_ROWS), true)));
    warnings.extend(uncounted.map(|said| check(said, true)));
    let mut oks = Vec::new();
    oks.extend(ui.grid.with(|g| left::left_notes(&d.facts, g, a)));
    if complete {
        let people = words::plural(rows - nobody, "person", "people");
        let or_group = if group_sizes.len() > 1 {
            " or a group"
        } else {
            ""
        };
        oks.push(check(
            format!("{people}, none missing a time{or_group}."),
            false,
        ));
    }
    oks.extend(at_zero.map(|said| check(said, false)));
    if let (Some(lo), Some(hi)) = (
        times.iter().cloned().reduce(f64::min),
        times.iter().cloned().reduce(f64::max),
    ) {
        let whole = times.iter().all(|t| t.fract() == 0.0);
        oks.push(check(
            format!(
                "{} is the time: every value {}{}, {} to {}.",
                s.time_name,
                if whole {
                    "is a whole number"
                } else {
                    "is a number"
                },
                if s.time_unit.is_empty() {
                    String::new()
                } else {
                    format!(" of {}", s.time_unit)
                },
                num(lo),
                num(hi)
            ),
            false,
        ));
    }
    match group_sizes.as_slice() {
        [] | [_] => oks.push(check(
            "No groups: one curve for everyone, with its median.",
            false,
        )),
        sizes => {
            let same = sizes.iter().all(|(_, n)| *n == sizes[0].1);
            let head = shape
                .as_ref()
                .and_then(|sh| sh.group)
                .map(|c| ui.grid.with(|g| model::heading(g, c)))
                .unwrap_or_else(|| "The table".into());
            oks.push(check(
                if same {
                    format!(
                        "{head} has {} groups, {} each.",
                        words::number_word(sizes.len()),
                        words::plural(sizes[0].1, "person", "people")
                    )
                } else {
                    format!(
                        "{head} has {} groups: {}.",
                        sizes.len(),
                        words::list(
                            &sizes
                                .iter()
                                .map(|(g, n)| format!("{g} {n}"))
                                .collect::<Vec<_>>()
                        )
                    )
                },
                false,
            ));
        }
    }
    let look_at = ticks.filter(|(_, n)| *n > 0).map(|(o, n)| {
        format!(
            "the {} with {}. They {} when last seen, not cured: the curve counts them until then, which a test of the {} alone cannot do.",
            if n == 1 { "person" } else { "people" },
            sandhill_proto::with_article(&o),
            w.without,
            if s.time_unit.is_empty() { "times".to_string() } else { s.time_unit.clone() }
        )
    });
    notes(warnings, oks, look_at)
}

// ---- The result ---------------------------------------------------------------------

fn result_prose(outcome: &Outcome) -> String {
    let Some(sv) = outcome.spec.survival.as_ref() else {
        return String::new();
    };
    let r = outcome.result.survival.as_ref();
    let people: u32 = r.map_or(0, |r| r.groups.iter().map(|g| g.n).sum());
    let people = words::plural(people as usize, "person", "people");
    let k = r.map_or(0, |r| r.groups.len());
    let test = test_name(sv.test).to_lowercase();
    let test = test
        .replace("gehan", "Gehan")
        .replace("breslow", "Breslow")
        .replace("wilcoxon", "Wilcoxon");
    let by = sv
        .group_name
        .as_deref()
        .map(str::to_lowercase)
        .unwrap_or_else(|| "group".into());
    match k {
        0 | 1 => {
            format!("{people}, one row each. One Kaplan–Meier curve for everyone, with its median.")
        }
        // Matched (Q1213): compared inside each pair or block.
        2 if sv.test == SurvivalTest::Stratified => {
            let word = sv.strata_name.as_deref().unwrap_or("pair").to_lowercase();
            format!(
                "{people}, one row each, by {by}, matched by {word}. A Kaplan–Meier curve for each {by}; the two are compared inside each {word}: the log-rank test stratified by {word}, and Cox’s model by {word}."
            )
        }
        2 => format!(
            "{people}, one row each, by {by}. A Kaplan–Meier curve for each {by}, the two compared by the {test} test."
        ),
        _ => format!(
            "{people}, one row each, by {by}. A Kaplan–Meier curve for each {by}; all compared at once by the {test} test{}.",
            if sv.three.as_deref() == Some("all") {
                ""
            } else {
                ", then each pair"
            }
        ),
    }
}

fn test_name(t: SurvivalTest) -> &'static str {
    match t {
        SurvivalTest::Logrank => "Log-rank",
        SurvivalTest::Gehan => "Gehan–Breslow–Wilcoxon",
        SurvivalTest::Stratified => "Log-rank, stratified",
        SurvivalTest::Trend => "Log-rank for trend",
    }
}

fn medians_table(outcome: &Outcome) -> Option<View> {
    let sv = outcome.spec.survival.as_ref()?;
    let r = outcome.result.survival.as_ref()?;
    let unit = sv.time_unit.clone().unwrap_or_default();
    let event = sv.event_name.clone().unwrap_or_else(|| "Events".into());
    let tick = sv
        .y_name
        .clone()
        .unwrap_or_else(|| "Without the event".into());
    let reached = |v: Option<f64>| v.map_or("not reached".to_string(), num);
    let rows = r
        .groups
        .iter()
        .map(|g| {
            vec![
                if r.groups.len() > 1 {
                    g.group.clone()
                } else {
                    "Everyone".into()
                },
                g.n.to_string(),
                g.events.to_string(),
                g.censored.to_string(),
                reached(g.median),
                if g.median.is_some() {
                    format!("{} to {}", reached(g.low), reached(g.high))
                } else {
                    "—".into()
                },
            ]
        })
        .collect();
    Some(table(
        vec![
            String::new(),
            "People".into(),
            event,
            tick,
            if unit.is_empty() {
                "Median".into()
            } else {
                format!("Median {unit}")
            },
            "95% interval".into(),
        ],
        rows,
        &[110.0, 64.0, 80.0, 130.0, 110.0, 130.0].map(Least),
        "measure-survival-medians",
    ))
}

fn hazard_table(outcome: &Outcome) -> Option<View> {
    let sv = outcome.spec.survival.as_ref()?;
    let r = outcome.result.survival.as_ref()?;
    let test = test_name(sv.test);
    let strata = (sv.test == SurvivalTest::Stratified)
        .then(|| sv.strata_name.as_deref().unwrap_or("pair").to_lowercase());
    let p_head = match &strata {
        Some(word) => format!("p (log-rank, by {word})"),
        None => format!(
            "p ({})",
            test.to_lowercase()
                .replace("gehan–breslow–wilcoxon", "Gehan–Breslow–Wilcoxon")
        ),
    };
    let interval = |lo: Option<f64>, hi: Option<f64>| match (lo, hi) {
        (Some(a), Some(b)) => format!("{} to {}", words::sig(a, 3), words::sig(b, 3)),
        _ => "—".into(),
    };
    let value = |v: Option<f64>| v.map_or("—".into(), |v| words::sig(v, 3));
    let mh = sv.hazard == HazardMethod::MantelHaenszel;
    if r.pairs.len() == 1 {
        let pr = &r.pairs[0];
        let mut rows = vec![vec![
            if mh {
                "Hazard ratio (Mantel–Haenszel)".into()
            } else {
                "Hazard ratio".into()
            },
            value(pr.hazard_ratio),
            interval(pr.low, pr.high),
            pr.p.map_or("—".into(), words::p_value),
        ]];
        if mh {
            rows.push(vec![
                "Hazard ratio (Cox’s model)".into(),
                value(pr.cox),
                String::new(),
                String::new(),
            ]);
        }
        return Some(table(
            vec![
                match &strata {
                    Some(word) => format!("Compared, inside each {word}"),
                    None => "Compared".into(),
                },
                format!("{} against {}", pr.group, pr.against),
                "95% interval".into(),
                p_head,
            ],
            rows,
            &if strata.is_some() {
                [190.0, 150.0, 120.0, 150.0]
            } else {
                [if mh { 230.0 } else { 110.0 }, 170.0, 130.0, 150.0]
            }
            .map(Least),
            "measure-survival-hazard",
        ));
    }
    if r.pairs.is_empty() {
        return None;
    }
    let m = r.pairs.len();
    let rows = r
        .pairs
        .iter()
        .map(|pr| {
            vec![
                format!("{} against {}", pr.group, pr.against),
                value(pr.hazard_ratio),
                interval(pr.low, pr.high),
                pr.p.map_or("—".into(), words::p_value),
                pr.p_adjusted.map_or("—".into(), words::p_value),
            ]
        })
        .collect();
    Some(table(
        vec![
            "Compared".into(),
            "Hazard ratio".into(),
            "95% interval".into(),
            p_head,
            format!("p, {m} pairs (Holm’s)"),
        ],
        rows,
        &[210.0, 110.0, 120.0, 130.0, 150.0].map(Least),
        "measure-survival-pairs",
    ))
}

pub(super) fn result_body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    let pairs = d.facts.pairs.clone();
    let head = column()
        .gap(px(look::GAP_4))
        .child(title("Compare survival"))
        .child(dynamic(move || {
            let outcome = ui.outcome.get()?;
            let dim = dimmed(ui);
            let sv = outcome.spec.survival.clone()?;
            let k = outcome
                .result
                .survival
                .as_ref()
                .map_or(0, |r| r.groups.len());
            let rated = outcome
                .result
                .survival
                .as_ref()
                .is_some_and(|r| r.pairs.iter().any(|pair| pair.hazard_ratio.is_some()));
            Some(
                column()
                    .gap(px(look::GAP_4))
                    .child(prose(result_prose(&outcome)))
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
                            .child(t("Test").text_color(p.muted))
                            .child(bold(match (sv.test, sv.strata_name.as_deref()) {
                                (SurvivalTest::Stratified, Some(w)) => {
                                    format!("Log-rank, stratified by {}", w.to_lowercase())
                                }
                                (t, _) => test_name(t).to_string(),
                            }))
                            .child(
                                t(
                                    match (k < 2, sv.hazard, sv.test == SurvivalTest::Stratified) {
                                        (true, ..) => "the median from the curve".to_string(),
                                        _ if !rated => "without a hazard ratio".to_string(),
                                        (_, HazardMethod::Cox, true) => format!(
                                            "the hazard ratio from Cox’s model by {}",
                                            sv.strata_name
                                                .as_deref()
                                                .unwrap_or("pair")
                                                .to_lowercase()
                                        ),
                                        (_, HazardMethod::Cox, false) => {
                                            "the hazard ratio from Cox’s model".to_string()
                                        }
                                        (_, _, true) => format!(
                                            "the hazard ratio by Mantel–Haenszel, by {}",
                                            sv.strata_name
                                                .as_deref()
                                                .unwrap_or("pair")
                                                .to_lowercase()
                                        ),
                                        _ => "the hazard ratio by Mantel–Haenszel".to_string(),
                                    },
                                )
                                .text_color(p.muted),
                            )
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
    let width =
        (figures::FIGURE_MAX_WIDTH * 0.85).min(d.middle.max(figures::FIGURE_MAX_WIDTH * 0.75));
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
                    .children(medians_table(&outcome))
                    .children(hazard_table(&outcome)),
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
        .map(|c| super::result_check(c, &outcome.result))
        .collect();
    let mut oks: Vec<View> = checks
        .iter()
        .filter(|c| c.level == "ok")
        .map(|c| check(words::typographic(&c.text), false))
        .collect();
    oks.extend(left::left_line(&outcome, "person", "people").map(|l| check(l, false)));
    let unit = outcome
        .spec
        .survival
        .as_ref()
        .and_then(|s| s.time_unit.clone())
        .unwrap_or_default();
    // In matched pairs (Q1213): the interval, as only the order inside
    // each pair counts.
    let paired = outcome
        .spec
        .survival
        .as_ref()
        .filter(|s| s.test == SurvivalTest::Stratified)
        .and_then(|s| s.strata_name.clone())
        .zip(
            outcome
                .result
                .survival
                .as_ref()
                .and_then(|r| r.pairs.first().cloned()),
        )
        .filter(|_| {
            outcome
                .result
                .survival
                .as_ref()
                .is_some_and(|r| r.pairs.len() == 1)
        });
    let look_at = match (paired, outcome.result.survival.as_ref().and_then(|r| r.tail.clone())) {
        (Some((word, pr)), _) => format!(
            "the hazard ratio’s interval ({} to {}). Inside each {} only which one had the event first counts, not how much later, so it is wider than the one from every person’s {}.",
            pr.low.map_or("—".into(), |v| words::sig_kept(v, 2)),
            pr.high.map_or("—".into(), |v| words::sig_kept(v, 2)),
            word.to_lowercase(),
            if unit.is_empty() { "times".to_string() } else { unit.clone() }
        ),
        (None, Some(tail)) => format!(
            "the tail of {}’s curve. Few people are still followed there ({} at {}{}), so each step is large and the curve’s end is the least sure part.",
            model::in_words(&tail.group, outcome.spec.survival.as_ref()),
            tail.n,
            num(tail.at),
            unit_after(&unit)
        ),
        (None, None) if outcome.result.survival.as_ref().is_some_and(|r| {
            r.groups.iter().all(|g| g.censored == 0)
        }) => return Some(notes(warnings, oks, None)),
        (None, None) => "the ticks. Each is someone last seen without the event: many ticks early mean many people left before the end, and the curve after them rests on fewer people.".to_string(),
    };
    Some(notes(warnings, oks, Some(look_at)))
}

/// The footer's words for the result: "2 groups, 42 people, 30 relapses."
pub(super) fn result_footer(outcome: &Outcome) -> String {
    let Some(r) = outcome.result.survival.as_ref() else {
        return String::new();
    };
    let sv = outcome.spec.survival.as_ref();
    let events_word = sv
        .and_then(|s| s.events_word.clone())
        .unwrap_or_else(|| "events".into());
    let one_event = events_word
        .strip_suffix('s')
        .unwrap_or(&events_word)
        .to_string();
    let people: u32 = r.groups.iter().map(|g| g.n).sum();
    let events: u32 = r.groups.iter().map(|g| g.events).sum();
    let base = format!(
        "{}{}, {}.",
        if r.groups.len() > 1 {
            format!("{} groups, ", r.groups.len())
        } else {
            String::new()
        },
        words::plural(people as usize, "person", "people"),
        words::plural(events as usize, &one_event, &events_word)
    );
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
    let mut why: Vec<&str> = Vec::new();
    for kind in &warns {
        let said = match *kind {
            "events" => "few events",
            "cross" => "the curves cross",
            "hazard" => "no hazard ratio",
            "uncounted" => "a row that is not counted",
            "copies" => "rows that read the same",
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

fn draft(ui: MeasureUi) -> Option<SurvivalDraft> {
    ui.panel.with(|panel| match panel {
        Panel::Choose(c) => Some(c.survival.clone().unwrap_or_default()),
        _ => None,
    })
}

fn set(ui: MeasureUi, change: impl Fn(&mut SurvivalDraft)) {
    ui.panel.update(|panel| {
        if let Panel::Choose(c) = panel {
            let mut s = c.survival.clone().unwrap_or_default();
            change(&mut s);
            c.survival = Some(s);
        }
    });
}

pub(super) fn choose_body(d: &Rc<PageData>, _a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    let s = facts(d);
    let k = d.facts.groups.value.len();
    let w = model::event_words(&s.event_name);
    let censored = ui
        .outcome
        .with_untracked(|o| {
            o.as_ref()
                .and_then(|o| o.result.survival.as_ref())
                .map(|r| r.groups.iter().map(|g| g.censored).sum::<u32>())
        })
        .unwrap_or(0);
    let crossing = ui.outcome.with_untracked(|o| {
        o.as_ref()
            .and_then(|o| o.result.survival.as_ref())
            .is_some_and(|r| !r.crossing.is_empty())
    });
    let head = column()
        .gap(px(look::GAP_4))
        .child(title("Compare survival: the test"))
        .child(prose(
            "Sandhill picks the test from the groups and the event. The others that fit are under it, each with when to use it.",
        ));
    let label = move |s: &str| line(s.to_string(), gp().muted).w(px(140.0)).flex_none();
    let row = || {
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(look::GAP_6))
    };
    let unit = if s.time_unit.is_empty() {
        "times".to_string()
    } else {
        s.time_unit.clone()
    };
    let note_unit = unit.clone();
    let results = view().child(dynamic(move || {
        let dr = draft(ui)?;
        let mut col = column().gap(px(look::GAP_8));
        col = col
            .child(
                row()
                    .child(label("Hazard ratio"))
                    .child(
                        track()
                            .child(pill("From Cox’s model", dr.hazard == HazardMethod::Cox, move || {
                                set(ui, |d| d.hazard = HazardMethod::Cox)
                            }))
                            .child(pill("Mantel–Haenszel", dr.hazard == HazardMethod::MantelHaenszel, move || {
                                set(ui, |d| d.hazard = HazardMethod::MantelHaenszel)
                            })),
                    )
                    .child(line(
                        "Cox’s is R’s survival package’s; Mantel–Haenszel’s is what Prism shows first. They differ a little.",
                        p.muted,
                    )),
            )
            .child(
                row()
                    .child(label("Three or more"))
                    .child(
                        track()
                            .child(pill("All at once, then each pair (Holm’s)", !dr.all, move || {
                                set(ui, |d| d.all = false)
                            }))
                            .child(pill("All at once only", dr.all, move || {
                                set(ui, |d| d.all = true)
                            })),
                    )
                    .child(line(
                        if k < 3 {
                            format!("{} here: one test.", if k == 2 { "Two groups" } else { "One group" })
                        } else {
                            format!("{k} groups here.")
                        },
                        p.muted,
                    )),
            );
        // Matched by (Q1213): the stratified test suggested, the plain
        // one beside it.
        let (strata_word, pairs) = ui.grid.with_untracked(|g| match (s.strata_column, s.group_column) {
            (Some(c), Some(gc)) => {
                let (_, pairs) = model::strata_count(g, c, gc);
                (Some(model::heading(g, c).to_lowercase()), pairs)
            }
            _ => (None, false),
        });
        let suggested = if strata_word.is_some() { SurvivalTest::Stratified } else { SurvivalTest::Logrank };
        let sug_on = dr.test == suggested;
        let mut sug_card = view()
            .gap(px(look::GAP_4))
            .p(px(look::GAP_8))
            .rounded(px(look::RADIUS))
            .border(px(if sug_on { 1.0 } else { look::HAIRLINE }))
            .border_color(if sug_on { p.text } else { p.line })
            .max_w(px(780.0))
            .test_id("measure-survival-suggested")
            .on_press(move || set(ui, |d| d.test = suggested))
            .child(
                super::suggested_name(match &strata_word {
                        Some(w) => format!("Log-rank, stratified by {w}"),
                        None => "Log-rank".to_string(),
                    }),
            );
        let first = match &strata_word {
            Some(w) if pairs => format!(
                "Each {w} has one person in each group: the test compares them inside each {w}, as the people were matched."
            ),
            Some(w) => format!("The people were matched by {w}: the test compares the groups inside each {w}, then adds them up."),
            None => format!(
                "{}, each person in one: the log-rank test compares the whole curves, weighing every {} alike.",
                match k {
                    0 | 1 => "One group".to_string(),
                    2 => "Two groups".to_string(),
                    n => format!("{n} groups"),
                },
                unit.trim_end_matches('s')
            ),
        };
        for r in [
            first,
            if crossing {
                "The curves cross: the log-rank test can miss a difference that turns round (see the warning).".to_string()
            } else {
                "The curves do not cross, which is what the log-rank test and one hazard ratio assume.".to_string()
            },
            last_seen(censored as usize, &w, false),
        ] {
            sug_card = sug_card.child(line(format!("• {r}"), p.muted));
        }
        col = col.child(sug_card).child(bold("Other tests that fit"));
        if let Some(word) = &strata_word {
            col = col.child(choice(
                dr.test == SurvivalTest::Logrank,
                &format!("Log-rank, not by {word}"),
                &format!(
                    "Treats the people as unmatched. For a table whose {word} column only numbers the rows, not a matching made before treatment."
                ),
                Some(Rc::new(move || set(ui, |d| d.test = SurvivalTest::Logrank))),
                "measure-survival-plain",
            ));
        }
        col = col.child(choice(
            dr.test == SurvivalTest::Gehan,
            "Gehan–Breslow–Wilcoxon",
            "Weighs the early part more, when more people are still followed. For curves that part early and come together later.",
            Some(Rc::new(move || set(ui, |d| d.test = SurvivalTest::Gehan))),
            "measure-survival-gehan",
        ));
        if strata_word.is_none() {
            col = col.child(choice(
                false,
                "Log-rank, stratified",
                "For people matched in pairs or blocks (by hospital, by risk), compared inside each; needs a column that says the pair (Matched by, in What we know).",
                None,
                "measure-survival-stratified",
            ));
        }
        if k >= 3 {
            col = col.child(choice(
                dr.test == SurvivalTest::Trend,
                "Log-rank for trend",
                "For three groups or more in an order (doses, stages): whether survival rises or falls along the order.",
                Some(Rc::new(move || set(ui, |d| d.test = SurvivalTest::Trend))),
                "measure-survival-trend",
            ));
        }
        col = col.child(bold("Tests that do not fit, and why"));
        if k < 3 {
            col = col.child(choice(
                false,
                "Log-rank for trend",
                &format!(
                    "For three groups or more in an order (doses, stages); here {}.",
                    if k == 2 { "two groups" } else { "one group" }
                ),
                None,
                "measure-survival-misfit-trend",
            ));
        }
        col = col
            .child(choice(
                false,
                &format!("A t-test or Mann–Whitney on the {unit}"),
                &last_seen(censored as usize, &w, true),
                None,
                "measure-survival-misfit-t",
            ))
            .child(choice(
                false,
                &format!("Fisher’s exact test on who {}", w.happened),
                &format!(
                    "It ignores when: {} early and late count the same.",
                    if w.happened == "had the event" { "the event" } else { w.happened.as_str() }
                ),
                None,
                "measure-survival-misfit-fisher",
            ));
        Some(col)
    }));
    let notes = column()
        .gap(px(look::GAP_8))
        .child(note(
            "How Sandhill chose",
            if s.strata_column.is_some() {
                "From What we know: the time, the event and what it says, the groups, one row a person, and Matched by."
            } else {
                "From What we know: the time, the event and what it says, the groups, and one row a person."
            },
        ))
        .child(note(
            "Nothing to install",
            "The survival package comes in the Statistics kit.",
        ))
        .child(note(
            "The words",
            format!(
                "Hazard ratio: how many times as fast the event happens in one group as in the other, at any {}. Median: the {} by which half have had the event. A tick: someone still without it when last seen.",
                note_unit.trim_end_matches('s'),
                note_unit.trim_end_matches('s')
            ),
        ));
    beside_notes(d.beside, head, results, notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Those last seen without the event are said for no one, one person and
    /// two, whatever the event's words are.
    #[test]
    fn those_last_seen_without_the_event_are_said_by_how_many() {
        for (event, n, counts, dropped) in [
            (
                "Died",
                0,
                "Everyone died: no one was still alive when last seen, so every time counts in full.",
                "It drops or miscounts anyone still alive when last seen; here there is no one.",
            ),
            (
                "Died",
                1,
                "1 person still alive when last seen counts until then; nobody is dropped.",
                "It drops or miscounts the 1 person still alive when last seen.",
            ),
            (
                "Relapsed",
                2,
                "2 people still in remission when last seen count until then; nobody is dropped.",
                "It drops or miscounts the 2 people still in remission when last seen.",
            ),
            (
                "Progressed",
                1,
                "1 person not yet progressed when last seen counts until then; nobody is dropped.",
                "It drops or miscounts the 1 person not yet progressed when last seen.",
            ),
        ] {
            let w = model::event_words(event);
            assert_eq!(last_seen(n, &w, false), counts);
            assert_eq!(last_seen(n, &w, true), dropped);
        }
    }
}
