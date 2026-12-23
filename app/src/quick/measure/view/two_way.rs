//! Two things varied, as drawn and approved (Q1146–Q1153): Your numbers
//! (`p2-two-way-table`): the layout cards with Two things varied picked,
//! the grid with the columns' levels over their repeats and the repeats'
//! names in its first row, and What is each repeat?; and Compare groups
//! (`p2-two-way-results`): the interplay first, the grouped dots, the
//! two-way ANOVA and the comparisons inside each row, each p also
//! adjusted across the rows (Q1151).

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{CompareAs, QuickFrom, RepeatIs, TwoWay};

use super::{
    Actions, PageData, beside_notes, check, choice, dimmed, figure_cell_wide, grid_column, notes,
    prose, tag, title,
};
use crate::guide::figures;
use crate::look;
use crate::quick::guided::view::{bold, column, t};
use crate::quick::measure::grid::Grid;
use crate::quick::measure::spec::{self, Waiting};
use crate::quick::measure::two_way as model;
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
fn numbers_prose(tw: &TwoWay, grid: &Grid, facts: &sandhill_proto::MeasureFacts) -> String {
    let values = model::values(grid, facts).len();
    let rows = model::rows(grid).len();
    let groups = model::groups(grid).len();
    let reps = model::repeats(grid).len();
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
        words::plural(reps, "repeat", "repeats"),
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
            prose(ui.grid.with(|g| numbers_prose(&tw, g, &pd.facts)))
        }));
    let mut results = column()
        .gap(px(look::GAP_8))
        .pt(px(look::GAP_6))
        .child(grid_column(d, a, ui));
    if asks_each_repeat(d) && !ui.grid.with_untracked(Grid::no_values) {
        results = results.child(each_repeat_box(d, a, ui));
    }
    let nd = d.clone();
    let notes_view = view().child(dynamic(move || numbers_notes(&nd, ui)));
    beside_notes(d.beside, head, results, notes_view)
}

fn numbers_notes(d: &Rc<PageData>, ui: MeasureUi) -> View {
    let tw = two_way(d);
    let (waiting, values, rows, groups, reps) = ui.grid.with(|g| {
        (
            spec::waiting(&d.facts, g),
            model::values(g, &d.facts).len(),
            model::rows(g).len(),
            model::groups(g).len(),
            model::repeats(g).len(),
        )
    });
    let mut warnings = Vec::new();
    if waiting == Some(Waiting::EachRepeat) {
        warnings.push(check(
            "What each repeat is decides the test, and only you know it. Answer it under the table.",
            true,
        ));
    }
    let mut oks = vec![check(
        format!(
            "{} read, none missing.",
            words::plural(values, "number", "numbers")
        ),
        false,
    )];
    oks.push(check(
        format!(
            "{} {} × {} {}, {} in each: the test first asks whether the {} works the same in every {} (the interplay).",
            rows,
            words::lower_plural(&tw.row_name),
            groups,
            words::lower_plural(&tw.column_name),
            words::plural(reps, "repeat", "repeats"),
            tw.column_name.to_lowercase(),
            tw.row_name.to_lowercase()
        ),
        false,
    ));
    if let Some(control) = d.facts.control.as_ref() {
        oks.push(check(
            format!(
                "{} is taken as the {} the others are compared with: {}.",
                control.value,
                tw.column_name.to_lowercase(),
                if control.from == QuickFrom::Told {
                    "you said so"
                } else {
                    "it is named so"
                }
            ),
            false,
        ));
    }
    let look_at = format!(
        "the two names. Sandhill reads the rows’ names as one thing varied (the {}) and the names over the columns as the other (the {}). Either can be the one compared inside the other: Change… after the first result.",
        tw.row_name.to_lowercase(),
        tw.column_name.to_lowercase()
    );
    notes(warnings, oks, Some(look_at))
}

/// The two-way ANOVA, a line for each term.
fn anova_table(outcome: &Outcome, tw: &TwoWay) -> View {
    let p = gp();
    let row_of = |cells: [String; 4], head: bool| {
        let mut r = view()
            .flex_row()
            .items_center()
            .px(px(look::GAP_6))
            .h(move || px(look::row()));
        for (i, c) in cells.into_iter().enumerate() {
            let mut x = t(c).number_of_lines(1);
            if head {
                x = x.font_weight(FontWeight::SEMIBOLD);
            }
            r = r.child(if i == 0 {
                view().flex_1().min_w(px(0.0)).child(x)
            } else {
                view()
                    .w(px(if i == 3 { 120.0 } else { 90.0 }))
                    .flex_none()
                    .items_end()
                    .child(x.tabular_nums())
            });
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
        .test_id("measure-anova")
        .child(row_of(
            ["Two-way ANOVA".into(), "F".into(), "df".into(), "p".into()],
            true,
        ));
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
        table = table.child(row_of(
            [
                name,
                a.statistic.map_or("—".into(), |f| format!("{f:.1}")),
                df,
                a.p.map_or("—".into(), words::p_value),
            ],
            false,
        ));
    }
    table
}

/// The comparisons inside each row, the row's name on its first line.
fn comparisons_table(outcome: &Outcome, tw: &TwoWay) -> View {
    let p = gp();
    let [_, estimate, interval, within] = words::comparison_headers(&outcome.spec, outcome);
    let rows = outcome.spec.rows.len().max(1);
    let across = format!("p, {rows} {} (Holm’s)", words::lower_plural(&tw.row_name));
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
                tw.row_name.clone(),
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
        let r = c.row.clone().unwrap_or_default();
        let shown = if last.as_ref() == Some(&r) {
            String::new()
        } else {
            r.clone()
        };
        last = Some(r);
        let pa = c.p_across.map_or("—".into(), words::p_value);
        table = table.child(row_of([shown, name, est, ci, pw, pa], false));
    }
    table
}

fn result_prose(outcome: &Outcome, tw: &TwoWay) -> String {
    let column = tw.column_name.to_lowercase();
    let row = tw.row_name.to_lowercase();
    let what = match outcome.spec.inside.unwrap_or_default() {
        sandhill_proto::Inside::Rows => format!(
            "Each {column} with {} inside each {row}",
            outcome.spec.control.as_deref().unwrap_or("the control")
        ),
        sandhill_proto::Inside::Cells => "Every place with every other".into(),
        sandhill_proto::Inside::Main => format!(
            "The {} over every {row}",
            words::lower_plural(&tw.column_name)
        ),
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
                            .child(
                                small_button("Change…", Kind::Plain, true, move || {
                                    super::open_choose(ui)
                                })
                                .test_id("measure-change-test"),
                            ),
                    ),
            )
        }));
    let width = 640.0f32
        .min(d.middle.max(figures::FIGURE_MAX_WIDTH * 0.75))
        .max(figures::FIGURE_MAX_WIDTH * 0.75);
    let td = d.clone();
    let results = column()
        .gap(px(look::GAP_8))
        .pt(px(look::GAP_6))
        .child(figure_cell_wide(d, a, ui, width))
        .child(dynamic(move || {
            let outcome = ui.outcome.get()?;
            let tw = two_way(&td);
            Some(
                column()
                    .gap(px(look::GAP_6))
                    .opacity(if dimmed(ui) { 0.45 } else { 1.0 })
                    .child(anova_table(&outcome, &tw))
                    .child(comparisons_table(&outcome, &tw)),
            )
        }));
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
    let reps = ui.grid.with(|g| model::repeats(g).len());
    oks.push(check(
        match outcome.spec.repeat_is {
            Some(RepeatIs::Experiment) => format!(
                "{reps} experiments, each with every {row} and {}: the test compares inside each experiment.",
                tw.column_name.to_lowercase()
            ),
            Some(RepeatIs::Subject) => format!(
                "Each subject followed down the {}: a mixed model with the subject as a grouping, worked out with nlme.",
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
        .filter(|c| c.level == "ok" && c.kind == "interplay")
    {
        oks.push(check(words::typographic(&c.text), false));
    }
    if outcome.spec.inside.unwrap_or_default() == sandhill_proto::Inside::Rows && rows > 0 {
        oks.push(check(
            format!(
                "{m} comparisons, {} in each {row}. Dunnett’s test keeps the chance of a false alarm at 5% inside {}; Holm’s adjustment keeps it at 5% across the {rows}.",
                m / rows.max(1),
                sandhill_proto::with_article(&row)
            ),
            false,
        ));
    }
    let most = outcome.groups.iter().map(|g| g.n).max().unwrap_or(0);
    if (1..8).contains(&reps) || (1..8).contains(&most) {
        oks.push(check(
            format!("{reps} values in each place are too few for a test of their shape to tell anything."),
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
    let look_at = format!(
        "each {row}’s dots. When one {row} rises and another stays flat, that is the interplay, and the reason the {} are compared apart.",
        words::lower_plural(&tw.row_name)
    );
    Some(notes(warnings, oks, Some(look_at)))
}

/// The footer's words for the result: "4 comparisons with Vehicle, 2 in
/// each cell line."
pub(super) fn result_footer(outcome: &Outcome, tw: &TwoWay) -> String {
    let m = outcome.result.comparisons.len();
    let rows = outcome.spec.rows.len().max(1);
    match outcome.spec.inside.unwrap_or_default() {
        sandhill_proto::Inside::Rows => format!(
            "{} with {}, {} in each {}.",
            words::plural(m, "comparison", "comparisons"),
            outcome.spec.control.as_deref().unwrap_or("the control"),
            m / rows,
            tw.row_name.to_lowercase()
        ),
        _ => format!("{}.", words::plural(m, "comparison", "comparisons")),
    }
}

/// Change… for two things varied: what is compared (Q1151: inside each
/// row by default), as differences or ratios, the test that follows with
/// why, and the other comparisons with when each fits.
pub(super) fn choose_body(d: &Rc<PageData>, _a: &Actions, ui: MeasureUi) -> View {
    use crate::quick::measure::{ChooseDraft, Panel};
    use crate::quick::view::pill;
    use sandhill_proto::{CompareWith, Inside};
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
    let control = spec::control(&d.facts, &d.facts.groups.value).unwrap_or_default();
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
        let options = [
            (Inside::Rows, CompareWith::Control, format!("Each {column_word} with {control} inside each {row}")),
            (Inside::Rows, CompareWith::EveryPair, format!("Every pair inside each {row}")),
            (Inside::Cells, CompareWith::EveryPair, "Every place with every other".to_string()),
            (Inside::Main, CompareWith::Control, format!("The {columns} over every {row}")),
        ];
        let mut track = super::track();
        for (i, cw, words_) in options.clone() {
            let on = inside == i && (i != Inside::Rows || c.compare == cw);
            track = track.child(pill(&words_, on, move || {
                set(&|d: &mut ChooseDraft| {
                    d.inside = Some(i);
                    d.compare = cw;
                })
            }));
        }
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
                format!(
                    "Two-way ANOVA{block}, then {} inside each {row}; Holm’s across the {rows}",
                    if c.compare == CompareWith::EveryPair { "Tukey’s test" } else { "Dunnett’s test" }
                ),
                vec![
                    format!("Two things varied, so one test of both and of their interplay first: whether the {column_word} works the same in every {row}."),
                    format!("Inside each {row}, {}; Holm’s adjustment then counts every {row}’s comparisons together.", if c.compare == CompareWith::EveryPair { "every pair of " .to_string() + &columns } else { format!("each {column_word} with {control}") }),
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
                .child(view().flex_row().items_center().gap(px(look::GAP_6)).child(label("Compare")).child(track))
                .child(view().flex_row().items_center().gap(px(look::GAP_6)).child(label("As")).child(as_track))
                .child(sug),
        )
    }));
    let notes = column()
        .gap(px(look::GAP_8))
        .child(super::note(
            "How Sandhill chose",
            "From What we know: the two things, what each repeat is, which column the others are compared with, and whether differences or ratios are asked for.",
        ))
        .child(super::note(
            "The words",
            "Interplay: whether one thing changes what the other does. Block: something that makes values go up and down together, such as the day.",
        ));
    beside_notes(d.beside, head, results, notes)
}
