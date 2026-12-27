//! Two things varied, as drawn and approved (Q1146–Q1153): Your numbers
//! (`p2-two-way-table`): the layout cards with Two things varied picked,
//! the grid with the columns' levels over their repeats and the repeats'
//! names in its first row, and What is each repeat?; and Compare groups
//! (`p2-two-way-results`): the interplay first, the grouped dots, the
//! two-way ANOVA and the comparisons inside each row, each p also
//! adjusted across the rows (Q1151).

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{CompareAs, CompareWith, Inside, QuickFrom, RepeatIs, TwoWay};

use super::table::{Width::*, full_table};
use super::{
    Actions, PageData, beside_notes, check, choice, dimmed, figure_and_numbers, grid_column, left,
    notes, prose, tag, title,
};
use crate::guide::figures;
use crate::look;
use crate::quick::guided::view::{bold, column, t};
use crate::quick::measure::grid::Grid;
use crate::quick::measure::spec::{self, Waiting};
use crate::quick::measure::two_way as model;
use crate::quick::measure::words::ControlFrom;
use crate::quick::measure::{MeasureUi, Outcome, words};
use crate::quick::view::{gp, line, small_button};
use crate::welcome::widgets::Kind;

fn two_way(d: &PageData) -> TwoWay {
    d.facts.two_way.clone().unwrap_or_default()
}

/// The layout cards, Two things varied picked; on an empty table the
/// card lays the grid out for it.
fn layout_cards(a: &Actions) -> View {
    let p = gp();
    let mut cards = view()
        .flex_row()
        .flex_wrap()
        .items_stretch()
        .gap(px(look::GAP_8))
        .max_w(px(1000.0));
    for (name, detail, on) in [
        (
            "Groups side by side",
            "One column for each group, one row for each sample or experiment.",
            false,
        ),
        (
            "Two things varied",
            "Rows are one thing (the cell line), columns the other (the treatment), with repeats side by side.",
            true,
        ),
        ("X and Y", "Comes later.", false),
        ("Time to an event", "Comes later.", false),
        ("Counts", "Comes later.", false),
    ] {
        let card = view()
            .flex_1()
            .min_w(px(120.0))
            .gap(px(look::GAP_4))
            .p(px(look::GAP_8))
            .rounded(px(look::RADIUS));
        // KokonutUI's picked card (Juanjose, 2026-12-18, Q1490 A).
        let card = look::controls::option_card(card, on)
            .child(bold(name.to_string()))
            .child(line(detail.to_string(), p.muted));
        let card = if on {
            let pick = a.two_way_layout.clone();
            card.on_press(move || pick())
                .test_id("measure-layout-two-way")
        } else {
            card
        };
        cards = cards.child(card);
    }
    cards
}

/// Your numbers' first line: "18 numbers: 2 cell lines in the rows, 3
/// treatments in the columns, each with 3 repeats side by side."
fn numbers_prose(tw: &TwoWay, grid: &Grid) -> String {
    let values = model::values(grid).len();
    let rows = model::rows(grid).len();
    let groups = model::groups(grid).len();
    format!(
        "{}: {} in the rows, {} in the columns, each with {} side by side. Name the two things in What we know: they label the figure and the methods.",
        words::plural(values, "number", "numbers"),
        words::plural(
            rows,
            &tw.row_name.to_lowercase(),
            &words::lower_plural(&tw.row_name)
        ),
        words::plural(
            groups,
            &tw.column_name.to_lowercase(),
            &words::lower_plural(&tw.column_name)
        ),
        model::repeats_words(grid, None),
    )
}

/// What is each repeat? (`p2-two-way-table`): four answers, the guess
/// marked and waiting.
fn each_repeat_box(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    let tw = two_way(d);
    let known = tw.repeat_is.clone();
    let guessed = known
        .as_ref()
        .is_some_and(|k| k.from == QuickFrom::Suggested);
    let picked = known.as_ref().map(|k| k.value);
    let grid = ui.grid.get_untracked();
    let mut q = view()
        .gap(px(look::GAP_6))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .bg(p.chrome)
        .max_w(px(760.0))
        .test_id("measure-each-repeat")
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(bold("What is each repeat?"))
                .child(guessed.then(|| tag("Guess"))),
        );
    for answer in [
        RepeatIs::Sample,
        RepeatIs::Experiment,
        RepeatIs::Subject,
        RepeatIs::Repeat,
    ] {
        let (title, detail) = model::repeat_words(answer, &tw, &grid);
        let pick = a.each_repeat.clone();
        q = q.child(choice(
            picked == Some(answer),
            title,
            &detail,
            Some(Rc::new(move || pick(answer))),
            &format!("measure-each-repeat-{answer:?}").to_lowercase(),
        ));
    }
    if guessed && let Some(guess) = picked {
        let reps = model::repeats(&grid);
        let why = match guess {
            RepeatIs::Experiment => format!(
                "Sandhill guesses the second because the repeats are named {} under every {}.",
                words::span(&reps),
                tw.column_name.to_lowercase()
            ),
            RepeatIs::Subject => "Sandhill guesses the third because each column has repeats of its own, named as people.".into(),
            _ => "Sandhill guesses the first because the repeats’ names say nothing else.".into(),
        };
        let confirm = a.each_repeat.clone();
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

fn asks_each_repeat(d: &PageData) -> bool {
    d.asking
        || two_way(d)
            .repeat_is
            .is_none_or(|k| k.from == QuickFrom::Suggested || k.value == RepeatIs::Repeat)
}

pub(super) fn numbers_body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let pd = d.clone();
    let head = column()
        .gap(px(look::GAP_4))
        .child(title("Your numbers"))
        .child(layout_cards(a))
        .child(dynamic(move || {
            let tw = two_way(&pd);
            prose(ui.grid.with(|g| numbers_prose(&tw, g)))
        }));
    let mut results = column()
        .gap(px(look::GAP_8))
        .pt(px(look::GAP_6))
        .child(grid_column(d, a, ui));
    if asks_each_repeat(d) && !ui.grid.with_untracked(Grid::no_values) {
        results = results.child(each_repeat_box(d, a, ui));
    }
    let (nd, na) = (d.clone(), a.clone());
    let notes_view = view().child(dynamic(move || numbers_notes(&nd, &na, ui)));
    beside_notes(d.beside, head, results, notes_view)
}

fn numbers_notes(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let tw = two_way(d);
    let (waiting, values, missing, rows, groups, reps) = ui.grid.with(|g| {
        (
            spec::waiting(&d.facts, g),
            model::values(g).len(),
            model::missing(g),
            model::rows(g).len(),
            model::groups(g).len(),
            model::repeats_words(g, None),
        )
    });
    let mut warnings = Vec::new();
    if waiting == Some(Waiting::EachRepeat) {
        warnings.push(check(
            "What each repeat is decides the test, and only you know it. Answer it under the table.",
            true,
        ));
    }
    if let Some(
        w @ (Waiting::Marks(_)
        | Waiting::NoName(..)
        | Waiting::NotPositive(..)
        | Waiting::Few(_)
        | Waiting::NoValue(_)),
    ) = &waiting
    {
        warnings.push(check(words::waiting_footer(w), true));
    }
    let mut oks = vec![check(
        format!("{}.", words::read_and_missing(values, missing)),
        false,
    )];
    oks.push(check(
        format!(
            "{} {} × {} {}, {} in each: the test first asks whether the {} works the same in every {} (the interplay).",
            rows,
            words::lower_plural(&tw.row_name),
            groups,
            words::lower_plural(&tw.column_name),
            reps,
            tw.column_name.to_lowercase(),
            tw.row_name.to_lowercase()
        ),
        false,
    ));
    if d.facts.compare == CompareWith::Control
        && let Some((control, from)) = words::control_is(&d.facts, &d.facts.groups.value)
    {
        let named = crate::quick::measure::guess::says_control(&control);
        oks.push(check(
            format!(
                "{control} is taken as the {} the others are compared with: {}.",
                tw.column_name.to_lowercase(),
                match from {
                    ControlFrom::Told => "you said so",
                    ControlFrom::Named => "it is named so",
                    ControlFrom::First if named => "it is named so",
                    ControlFrom::First => "it comes first",
                    ControlFrom::Before => "the result before compared with it",
                }
            ),
            false,
        ));
    }
    if let Some(c) = words::compared_note(&d.facts, &d.facts.groups.value) {
        oks.push(check(c, false));
    }
    oks.extend(ui.grid.with(|g| left::left_notes(&d.facts, g, a)));
    let look_at = format!(
        "the two names. Sandhill reads the rows’ names as one thing varied (the {}) and the names over the columns as the other (the {}). Either can be the one compared inside the other: Change… after the first result.",
        tw.row_name.to_lowercase(),
        tw.column_name.to_lowercase()
    );
    notes(warnings, oks, Some(look_at))
}

/// The two-way ANOVA, a line for each term.
fn anova_table(outcome: &Outcome, tw: &TwoWay) -> View {
    let mut rows = Vec::new();
    for a in &outcome.result.anova {
        let name = match a.term.as_str() {
            "interplay" => format!(
                "Interplay: the {}’s effect depends on the {}",
                tw.column_name.to_lowercase(),
                tw.row_name.to_lowercase()
            ),
            "columns" => tw.column_name.clone(),
            "rows" => tw.row_name.clone(),
            _ => "Experiment (the block)".into(),
        };
        let df = match (a.df1, a.df2) {
            (Some(x), Some(y)) => format!("{}, {}", x as i64, y as i64),
            _ => "—".into(),
        };
        rows.push(vec![
            name,
            a.statistic.map_or("—".into(), |f| format!("{f:.1}")),
            df,
            a.p.map_or("—".into(), words::p_value),
        ]);
    }
    let head = vec!["Two-way ANOVA".into(), "F".into(), "df".into(), "p".into()];
    let widths = [Names, Least(90.0), Least(90.0), Least(120.0)];
    full_table(head, rows, &widths, "measure-anova")
}

/// The comparisons inside each row, the row's name on its first line.
fn comparisons_table(outcome: &Outcome, tw: &TwoWay) -> View {
    let [_, estimate, interval, within] = words::comparison_headers(&outcome.spec, outcome);
    let made = &outcome.result.comparisons;
    // Compared inside each row, whose p Holm's then adjusts across the rows:
    // no row's name and no such p otherwise.
    let inside = made.iter().any(|c| c.p_across.is_some());
    let count = outcome.spec.rows.len().max(1);
    let across = format!("p, {count} {} (Holm’s)", words::lower_plural(&tw.row_name));
    let mut rows = Vec::new();
    let mut last: Option<String> = None;
    for c in made {
        let [name, est, ci, pw] = words::comparison_row(&outcome.spec, c);
        if !inside {
            rows.push(vec![name, est, ci, pw]);
            continue;
        }
        let r = c.row.clone().unwrap_or_default();
        let shown = if last.as_ref() == Some(&r) {
            String::new()
        } else {
            r.clone()
        };
        last = Some(r);
        let pa = c.p_across.map_or("—".into(), words::p_value);
        rows.push(vec![shown, name, est, ci, pw, pa]);
    }
    if !inside {
        let head = vec!["Comparison".into(), estimate, interval, within];
        let widths = [Names, Least(100.0), Least(120.0), Least(110.0)];
        return full_table(head, rows, &widths, "measure-comparisons");
    }
    let head = vec![
        tw.row_name.clone(),
        "Comparison".into(),
        estimate,
        interval,
        within,
        across,
    ];
    let widths = [
        Least(90.0),
        Names,
        Least(100.0),
        Least(120.0),
        Least(110.0),
        Least(170.0),
    ];
    full_table(head, rows, &widths, "measure-comparisons")
}

fn result_prose(outcome: &Outcome, tw: &TwoWay) -> String {
    let column = tw.column_name.to_lowercase();
    let row = tw.row_name.to_lowercase();
    let columns = words::lower_plural(&tw.column_name);
    let pairs = match outcome.spec.compare {
        CompareWith::Control => format!(
            "Each {column} with {}",
            outcome.spec.control.as_deref().unwrap_or("the control")
        ),
        CompareWith::EveryPair => format!("Every pair of {columns}"),
        CompareWith::Pairs => format!("The chosen pairs of {columns}"),
    };
    let what = match outcome.spec.inside.unwrap_or_default() {
        Inside::Rows => format!("{pairs} inside each {row}"),
        Inside::Cells => "Every place with every other".into(),
        Inside::Main => format!("{pairs}, over every {row}"),
    };
    let inside = match outcome.spec.repeat_is {
        Some(RepeatIs::Experiment) => ", inside each experiment",
        Some(RepeatIs::Subject) => ", inside each subject",
        _ => "",
    };
    let how = match outcome.spec.compare_as {
        CompareAs::Ratios => "Compared as ratios.",
        CompareAs::Differences => "Compared as measured.",
    };
    format!("{what}{inside}. {how}")
}

pub(super) fn result_body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    let td = d.clone();
    let pairs = d.facts.pairs.clone();
    let head = column()
        .gap(px(look::GAP_4))
        .child(title("Compare groups"))
        .child(dynamic(move || {
            let outcome = ui.outcome.get()?;
            let tw = two_way(&td);
            let dim = dimmed(ui);
            Some(
                column()
                    .gap(px(look::GAP_4))
                    .child(prose(result_prose(&outcome, &tw)))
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
                            .child(bold(words::typographic(&outcome.result.test)))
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
    let width = 640.0f32
        .min(d.middle.max(figures::FIGURE_MAX_WIDTH * 0.75))
        .max(figures::FIGURE_MAX_WIDTH * 0.75);
    let td = d.clone();
    let results = figure_and_numbers(d, a, ui, width, move || {
        let outcome = ui.outcome.get()?;
        let tw = two_way(&td);
        Some(
            column()
                .gap(px(look::GAP_6))
                .opacity(if dimmed(ui) { 0.45 } else { 1.0 })
                .child(anova_table(&outcome, &tw))
                .child(comparisons_table(&outcome, &tw)),
        )
    });
    let nd = d.clone();
    let notes_view = view().child(dynamic(move || result_notes(&nd, ui)));
    beside_notes(d.beside, head, results, notes_view)
}

fn result_notes(d: &Rc<PageData>, ui: MeasureUi) -> Option<View> {
    let outcome = ui.outcome.get()?;
    let tw = two_way(d);
    let row = tw.row_name.to_lowercase();
    let rows = outcome.spec.rows.len();
    let m = outcome.result.comparisons.len();
    let warnings: Vec<View> = outcome
        .result
        .checks
        .iter()
        .filter(|c| c.level == "warn")
        .map(|c| check(words::typographic(&c.text), true))
        .collect();
    let mut oks = Vec::new();
    // As the test counted them, without what is left out.
    let place = model::fewest_and_most(outcome.groups.iter().map(|g| g.n));
    let reps = model::range_words(place);
    let n = model::counted(&outcome.read.1);
    let column = tw.column_name.to_lowercase();
    oks.push(check(
        match outcome.spec.repeat_is {
            Some(RepeatIs::Experiment) => format!(
                "{} experiments{}: the test compares inside each experiment.",
                n.experiments.len(),
                if n.whole {
                    format!(", each with every {row} and {column}")
                } else {
                    String::new()
                }
            ),
            Some(RepeatIs::Subject) => format!(
                "{} subjects in each {column}, each followed down the {}: a mixed model with the subject as a grouping, worked out with nlme.",
                model::range_words(n.subjects),
                words::lower_plural(&tw.row_name)
            ),
            _ => format!("{reps} separate cultures in each place: the places share nothing."),
        },
        false,
    ));
    for c in outcome
        .result
        .checks
        .iter()
        .filter(|c| c.level == "ok" && ["interplay", "averaged"].contains(&c.kind.as_str()))
    {
        oks.push(check(words::typographic(&c.text), false));
    }
    // The test that R used inside a row, by its own word for it.
    let within = outcome.result.comparisons.first();
    let within = within.and_then(|c| words::correction_long(&c.correction));
    if outcome.spec.inside.unwrap_or_default() == Inside::Rows
        && rows > 0
        && let Some(within) = within
    {
        oks.push(check(
            format!(
                "{m} comparisons, {} in each {row}. {within} keeps the chance of a false alarm at 5% inside {}; Holm’s adjustment keeps it at 5% across the {rows}.",
                m / rows,
                sandhill_proto::with_article(&row)
            ),
            false,
        ));
    }
    if (1..8).contains(&place.1) {
        oks.push(check(
            format!("{reps} values in each place are too few for a test of their shape to tell anything."),
            false,
        ));
    }
    oks.push(check(
        left::left_line(&outcome, "value", "values").unwrap_or_else(|| "No value left out.".into()),
        false,
    ));
    let why = match outcome.spec.inside.unwrap_or_default() {
        Inside::Rows => format!(
            ", and the reason the {} are compared apart",
            words::lower_plural(&tw.row_name)
        ),
        Inside::Cells => String::new(),
        Inside::Main => format!(", which an answer over every {row} does not show"),
    };
    let look_at = format!(
        "each {row}’s dots. When one {row} rises and another stays flat, that is the interplay{why}."
    );
    Some(notes(warnings, oks, Some(look_at)))
}

/// The footer's words for the result: "4 comparisons with Vehicle, 2 in
/// each cell line.", "6 comparisons: every pair, 3 in each cell line."
pub(super) fn result_footer(outcome: &Outcome, tw: &TwoWay) -> String {
    let m = outcome.result.comparisons.len();
    let rows = outcome.spec.rows.len().max(1);
    let said = words::plural(m, "comparison", "comparisons");
    let inside = outcome.spec.inside.unwrap_or_default();
    if inside == Inside::Cells {
        return format!("{said}: every place with every other.");
    }
    let whom = match outcome.spec.compare {
        CompareWith::Control => format!(
            " with {}",
            outcome.spec.control.as_deref().unwrap_or("the control")
        ),
        CompareWith::EveryPair => ": every pair".into(),
        CompareWith::Pairs => ": the chosen pairs".into(),
    };
    let row = tw.row_name.to_lowercase();
    if inside == Inside::Main {
        return format!("{said}{whom}, over every {row}.");
    }
    format!("{said}{whom}, {} in each {row}.", m / rows)
}

/// Change… for two things varied: what is compared (Q1151: inside each
/// row by default), as differences or ratios, the test that follows with
/// why, and the other comparisons with when each fits.
pub(super) fn choose_body(d: &Rc<PageData>, _a: &Actions, ui: MeasureUi) -> View {
    use crate::quick::measure::{ChooseDraft, Panel};
    use crate::quick::view::pill;
    let p = gp();
    let tw = two_way(d);
    let draft = move || {
        ui.panel.with(|panel| match panel {
            Panel::Choose(c) => Some(c.clone()),
            _ => None,
        })
    };
    let set = move |change: &dyn Fn(&mut ChooseDraft)| {
        ui.panel.update(|panel| {
            if let Panel::Choose(c) = panel {
                change(c);
            }
        });
    };
    let head = column()
        .gap(px(look::GAP_4))
        .child(title("Compare groups: the test"))
        .child(prose(
            "Sandhill picks the test from what the table is. Change what is compared and the test follows; each choice says when it fits.",
        ));
    let groups = d.facts.groups.value.clone();
    let control = spec::control(&d.facts, &groups).unwrap_or_default();
    let each = model::repeat_is(&d.facts);
    let (row, rows, column_word, columns) = (
        tw.row_name.to_lowercase(),
        words::lower_plural(&tw.row_name),
        tw.column_name.to_lowercase(),
        words::lower_plural(&tw.column_name),
    );
    let results = view().child(dynamic(move || {
        let c = draft()?;
        let inside = c.inside.unwrap_or_default();
        let label = |s: &str| line(s.to_string(), p.muted).w(px(140.0)).flex_none();
        // Pairs come with a table that had them: they are not chosen here.
        let pairs: Vec<String> = c
            .pairs
            .iter()
            .filter(|pair| spec::has_pair(&groups, pair))
            .map(|[a, b]| format!("{b} with {a}"))
            .collect();
        let mut options = vec![
            (Inside::Rows, CompareWith::Control, format!("Each {column_word} with {control} inside each {row}")),
            (Inside::Rows, CompareWith::EveryPair, format!("Every pair inside each {row}")),
            (Inside::Cells, CompareWith::EveryPair, "Every place with every other".to_string()),
            (Inside::Main, CompareWith::Control, format!("The {columns} over every {row}")),
        ];
        if !pairs.is_empty() {
            options.insert(2, (Inside::Rows, CompareWith::Pairs, format!("The chosen pairs inside each {row}")));
        }
        let mut pills = Vec::new();
        for (i, cw, words_) in options {
            let on = inside == i && (i != Inside::Rows || c.compare == cw);
            pills.push(pill(&words_, on, move || {
                set(&|d: &mut ChooseDraft| {
                    d.inside = Some(i);
                    d.compare = cw;
                })
            }));
        }
        // Five in one line run past the page: those inside a row first.
        let over = if pairs.is_empty() { Vec::new() } else { pills.split_off(3) };
        let compared = view()
            .gap(px(look::GAP_4))
            .items_start()
            .child(super::track().children(pills))
            .children((!over.is_empty()).then(|| super::track().children(over)));
        let as_track = super::track()
            .child(pill("Differences, as measured", c.compare_as == CompareAs::Differences, move || {
                set(&|d: &mut ChooseDraft| d.compare_as = CompareAs::Differences)
            }))
            .child(pill("Ratios", c.compare_as == CompareAs::Ratios, move || {
                set(&|d: &mut ChooseDraft| d.compare_as = CompareAs::Ratios)
            }));
        let block = match each {
            Some(RepeatIs::Experiment) => " with the experiment as a block",
            _ => "",
        };
        let (name, why) = match inside {
            Inside::Rows => (
                format!("Two-way ANOVA{block}, then {} inside each {row}; Holm’s across the {rows}", match c.compare {
                    CompareWith::Control => "Dunnett’s test".into(),
                    CompareWith::EveryPair => "Tukey’s test".into(),
                    CompareWith::Pairs => words::chosen_pairs_test(pairs.len(), c.correction.as_deref()),
                }),
                vec![
                    format!("Two things varied, so one test of both and of their interplay first: whether the {column_word} works the same in every {row}."),
                    format!("Inside each {row}, {}; Holm’s adjustment then counts every {row}’s comparisons together.", match c.compare {
                        CompareWith::Control => format!("each {column_word} with {control}"),
                        CompareWith::EveryPair => format!("every pair of {columns}"),
                        CompareWith::Pairs => words::list(&pairs),
                    }),
                ],
            ),
            Inside::Cells => (
                format!("Two-way ANOVA{block}, then Tukey’s test of every place with every other"),
                vec!["Every place with every other: many comparisons, so each one’s chance of showing is smaller.".into()],
            ),
            Inside::Main => (
                format!("Two-way ANOVA{block} without the interplay, then Dunnett’s test on the {columns}"),
                vec![format!("The {columns} over every {row}: right when the {column_word} works alike in every {row}; with an interplay it mixes a strong answer with none.")],
            ),
        };
        let mut sug = column()
            .gap(px(look::GAP_4))
            .p(px(look::GAP_8))
            .rounded(px(look::RADIUS))
            .border(px(1.0))
            .border_color(look::accent_mark)
            .max_w(px(780.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_6))
                    .child(bold(name))
                    .child(tag("Suggested")),
            );
        for w in why {
            sug = sug.child(line(format!("• {w}"), p.muted));
        }
        Some(
            column()
                .gap(px(look::GAP_8))
                .child(view().flex_row().items_center().gap(px(look::GAP_6)).child(label("Compare")).child(compared))
                .child(view().flex_row().items_center().gap(px(look::GAP_6)).child(label("As")).child(as_track))
                .child(sug),
        )
    }));
    let notes = column()
        .gap(px(look::GAP_8))
        .child(super::note(
            "How Sandhill chose",
            "From What we know: the two things, what each repeat is, what is compared, and whether differences or ratios are asked for.",
        ))
        .child(super::note(
            "The words",
            "Interplay: whether one thing changes what the other does. Block: something that makes values go up and down together, such as the day.",
        ));
    beside_notes(d.beside, head, results, notes)
}
