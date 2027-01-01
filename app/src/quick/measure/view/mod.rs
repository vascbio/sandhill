//! The pages of a table of measurements, in the Guide tab's right part
//! (the drawings `new-table`, `table`, `results` and phase 1's `p1-*`):
//! New table, Your numbers (what waits, the question what one row is, a
//! gap), Compare groups (the result beside the grid), Change…, Options…
//! and Script and Methods…, each with the notes column and the footer.
//!
//! Pure: each page is drawn from plain data ([`PageData`]), the table's
//! screen state ([`MeasureUi`]) and what its buttons do ([`Actions`]), so
//! tests draw them without a window. The body is made again only when
//! the page changes ([`Layout`]); what a typed number changes is drawn by
//! the parts that show it, so the grid keeps its text box and the
//! keyboard while a result comes back.

mod choose;
pub mod grid;
mod methods;
pub use methods::{script, script_file};
mod counts;
mod left;
mod new_table;
pub(crate) mod options;
pub mod page;
mod several;
mod survival;
mod table;
mod two_way;
mod xy;

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{CompareAs, GroupFigureOptions, Known, MeasureFacts, OneRowIs, QuickFrom};

use self::table::{Width, full_table};
use super::grid::Pos;
use super::spec::{self, Used, Waiting};
use super::{ChooseDraft, Layout, MeasureUi, OptionsDraft, Outcome, Panel, kept, layouts, words};
use crate::guide::figures;
use crate::icons::icon;
use crate::look;
use crate::quick::guided::reads::view::{SPINNER, footer_bar};
use crate::quick::guided::view::{beside_notes, bold, column, row, t, with_r_words};
use crate::quick::view::{field, gives_way, gp, line, pill, small_button};
use crate::welcome::widgets::Kind;

pub type Act = Rc<dyn Fn()>;

/// What the pages' buttons, keys and fields do.
#[derive(Clone)]
pub struct Actions {
    /// The grid changed (a value kept, a paste, an undo).
    pub changed: Act,
    /// The text box's text changed.
    pub typed: Act,
    /// What one row is, answered (or the guess confirmed).
    pub one_row: Rc<dyn Fn(OneRowIs)>,
    /// Two things varied: what each repeat is, answered.
    pub each_repeat: Rc<dyn Fn(sandhill_proto::RepeatIs)>,
    /// New Table…'s Two things varied, picked on an empty table.
    pub two_way_layout: Act,
    /// X and Y (phase 3): the layout picked, and what each repeat is.
    pub xy_layout: Act,
    /// Groups side by side picked (Q1212), from any layout.
    pub groups_layout: Act,
    /// What the numbers are, said (Q1212).
    pub numbers: Rc<dyn Fn(sandhill_proto::NumbersAre)>,
    /// Survival's Matched by, picked (Q1213).
    pub strata: Rc<dyn Fn(Option<usize>)>,
    /// Add to Page beside a figure's Options… (phase 5, Q1208).
    pub add_to_page: Act,
    /// The figure page named opened.
    pub open_page: Rc<dyn Fn(String)>,
    pub xy_repeat: Rc<dyn Fn(sandhill_proto::XyRepeat)>,
    /// Time to an event and counts (phase 4): the layout picked, which
    /// value means the event happened (Q1194), what each count is (Q1197),
    /// and a table of each sample's share made from counts of cells.
    pub survival_layout: Act,
    pub counts_layout: Act,
    pub several_layout: Act,
    pub event_value: Rc<dyn Fn(String)>,
    pub each_count: Rc<dyn Fn(sandhill_proto::CountIs)>,
    pub make_shares: Act,
    /// Compare Groups.
    pub compare: Act,
    /// Leave Out…'s cell and reason.
    pub leave_out: Rc<dyn Fn(Pos, String)>,
    /// A value left out put back: its row and group.
    pub put_back: Rc<dyn Fn(Pos)>,
    /// A value once left out that is found nowhere, or in several places
    /// (its number in What we know): the value left out instead, or none.
    pub settle: Rc<dyn Fn(usize, Option<Pos>)>,
    /// Whether the rows' names are X, in a table that can't tell.
    pub which_x: Rc<dyn Fn(bool)>,
    /// A standard curve from before its wells could be weighted: the new way,
    /// or kept as it is.
    pub xy_weights: Rc<dyn Fn(sandhill_proto::CurveWeights)>,
    /// Use This Test.
    pub use_test: Rc<dyn Fn(ChooseDraft)>,
    /// The spread warning's Compare Ratios.
    pub compare_ratios: Act,
    /// Options…'s dialog shown (true) or closed, over the window.
    pub show_options: Rc<dyn Fn(bool)>,
    /// Options…'s Preview: the figure drawn again with these.
    pub redraw: Rc<dyn Fn(GroupFigureOptions)>,
    /// Options…'s Keep.
    pub keep_options: Rc<dyn Fn(GroupFigureOptions)>,
    /// Options…'s Cancel: the options as they were.
    pub cancel_options: Rc<dyn Fn(GroupFigureOptions)>,
    /// Script and Methods…'s Save to Project.
    pub save_script: Act,
    /// Copy (the methods or the script).
    pub copy: Rc<dyn Fn(String)>,
    /// A press on the figure (opened in the plot window by the caller).
    pub open_figure: Act,
    /// The grid's Import…, when it does something.
    pub import: Option<Act>,
    /// The table's name changed in the grid's bar.
    pub rename: Rc<dyn Fn(String)>,
    /// A table read from its file: Edit a Copy.
    pub edit_copy: Act,
}

impl Actions {
    /// Buttons that do nothing: for drawings.
    pub fn none() -> Self {
        let nothing: Act = Rc::new(|| {});
        Actions {
            changed: nothing.clone(),
            typed: nothing.clone(),
            one_row: Rc::new(|_| {}),
            each_repeat: Rc::new(|_| {}),
            two_way_layout: nothing.clone(),
            xy_layout: nothing.clone(),
            groups_layout: nothing.clone(),
            numbers: Rc::new(|_| {}),
            strata: Rc::new(|_| {}),
            add_to_page: nothing.clone(),
            open_page: Rc::new(|_| {}),
            xy_repeat: Rc::new(|_| {}),
            survival_layout: nothing.clone(),
            counts_layout: nothing.clone(),
            several_layout: nothing.clone(),
            event_value: Rc::new(|_| {}),
            each_count: Rc::new(|_| {}),
            make_shares: nothing.clone(),
            compare: nothing.clone(),
            leave_out: Rc::new(|_, _| {}),
            put_back: Rc::new(|_| {}),
            settle: Rc::new(|_, _| {}),
            which_x: Rc::new(|_| {}),
            xy_weights: Rc::new(|_| {}),
            use_test: Rc::new(|_| {}),
            compare_ratios: nothing.clone(),
            show_options: Rc::new(|_| {}),
            redraw: Rc::new(|_| {}),
            keep_options: Rc::new(|_| {}),
            cancel_options: Rc::new(|_| {}),
            save_script: nothing.clone(),
            copy: Rc::new(|_| {}),
            open_figure: nothing,
            import: None,
            rename: Rc::new(|_| {}),
            edit_copy: Rc::new(|| {}),
        }
    }
}

/// What a page is drawn from.
#[derive(Clone)]
pub struct PageData {
    /// The table's name in the grid's bar.
    pub name: String,
    /// Its file in the session (`tables/<name>.tsv`).
    pub file: String,
    pub facts: MeasureFacts,
    /// The session's R runs.
    pub r_ready: bool,
    /// What one row is is open on the card.
    pub asking: bool,
    /// The notes sit beside the page (else under it).
    pub beside: bool,
    /// The middle column's width in points: whether the grid fits beside
    /// the figure (Q1126).
    pub middle: f32,
    /// Typed in Sandhill: the grid takes typing.
    pub editable: bool,
    /// The figure page its figure is on (phase 5).
    pub on_page: Option<String>,
}

impl PageData {
    fn one_row(&self) -> Option<&Known<OneRowIs>> {
        self.facts.one_row_is.as_ref()
    }

    fn told(&self) -> Option<OneRowIs> {
        self.one_row().and_then(Known::usable).copied()
    }
}

/// Which page shows now.
pub fn layout(d: &PageData, ui: MeasureUi) -> Layout {
    let shown = ui.outcome.with(Option::is_some);
    let asked = ui
        .error
        .with(|e| e.as_ref().is_some_and(|e| e.asked.is_some()));
    match ui.panel.with(|p| match p {
        Panel::Choose(_) => Some(Layout::Choose),
        Panel::Methods => Some(Layout::Methods),
        Panel::None => None,
    }) {
        Some(panel) if shown || asked && panel == Layout::Choose => return panel,
        _ => {}
    }
    if ui.grid.with(|g| layouts::untyped(&d.facts, g)) {
        return Layout::New;
    }
    let waits = ui.grid.with(|g| spec::waiting(&d.facts, g).is_some());
    if waits || !shown {
        Layout::Numbers
    } else {
        Layout::Result
    }
}

/// A page's title.
fn title(s: &str) -> Text {
    text(s.to_string())
        .text_size(move || px(look::title()))
        .line_height(look::title_line())
        .font_weight(FontWeight::SEMIBOLD)
}

/// A muted line as wide as the reading measure.
fn prose(s: impl Into<String>) -> Text {
    line(s, gp().muted)
        .w_full()
        .max_w(|| px(look::reading_measure()))
}

/// A check in the notes: a warning or one that passed.
fn check(text: impl Into<String>, warn: bool) -> View {
    let p = gp();
    let (name, colour) = if warn {
        ("warning", p.warn)
    } else {
        ("step.done", p.ok)
    };
    view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_4))
        .child(
            view()
                .mt(px(look::GAP_2))
                .child(icon(name, look::icon_small, colour)),
        )
        .child(t(text.into()).flex_1().min_w(px(0.0)))
}

/// A note with a heading (What to look at, How Sandhill chose).
pub(crate) fn note(heading: &str, body: impl Into<String>) -> View {
    view()
        .gap(px(look::GAP_2))
        .max_w(px(480.0))
        .child(bold(heading.to_string()))
        .child(line(body, gp().muted))
}

/// The notes column: the warnings under their count, then the checks
/// that passed, then What to look at.
fn notes(warnings: Vec<View>, oks: Vec<View>, look_at: Option<String>) -> View {
    let mut col = column().gap(px(look::GAP_6));
    // "No warnings" when there are none, as the drawings and the Guides say.
    let n = warnings.len();
    col = col.child(bold(if n == 0 {
        "No warnings".to_string()
    } else {
        words::plural(n, "warning", "warnings")
    }));
    for w in warnings {
        col = col.child(w);
    }
    for ok in oks {
        col = col.child(ok);
    }
    if let Some(look_at) = look_at {
        col = col.child(
            view()
                .pt(px(look::GAP_6))
                .child(note("What to look at", look_at)),
        );
    }
    col
}

/// The small capsule beside a guess ("Guess", "Suggested").
pub(crate) fn tag(s: &str) -> View {
    let p = gp();
    view()
        .px(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .bg(p.ink(look::ROW_HOVER))
        .child(
            text(s.to_string())
                .text_size(move || px(look::caption()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted),
        )
}

/// The suggested test's name with its tag, the name going on over lines
/// where the page is narrower than it (Juanjose, 2026-12-27).
pub(crate) fn suggested_name(name: impl Into<String>) -> View {
    view()
        .flex_row()
        .items_baseline()
        .gap(px(look::GAP_6))
        .child(bold(name).min_w(px(0.0)).flex_shrink(1.0))
        .child(tag("Suggested").flex_none())
}

/// A round choice.
fn radio(on: bool, usable: bool) -> View {
    // The one radio (Juanjose, 2026-12-18, Q1494 A).
    let r = look::controls::radio(on, look::icon).role(AccessibilityRole::Radio);
    if usable { r } else { r.opacity(0.5) }
}

/// A choice with its title and when to use it; `pick` when it can be
/// chosen (else greyed).
pub(crate) fn choice(on: bool, title: &str, detail: &str, pick: Option<Act>, id: &str) -> View {
    let p = gp();
    let usable = pick.is_some();
    let mut row = view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_8))
        .px(px(look::GAP_6))
        .py(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .test_id(id)
        .child(view().mt(px(look::GAP_2)).child(radio(on, usable)))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_2))
                .child(
                    t(title.to_string())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if usable { p.text } else { p.faint }),
                )
                .child(line(
                    detail.to_string(),
                    if usable { p.muted } else { p.faint },
                )),
        );
    if on {
        row = row.bg(p.ink(look::ROW_HOVER));
    }
    match pick {
        Some(pick) => row
            .role(AccessibilityRole::Radio)
            .on_press(move || pick())
            .hover(move |s| s.bg(p.ink(look::ROW_HOVER))),
        None => row.disabled(true),
    }
}

/// The layout cards over Your numbers (`p3-xy-table`, `p4-survival-table`,
/// `p4-counts-table`), `picked` outlined; X and Y, Time to an event and
/// Counts are a press away.
pub(super) fn layout_cards(
    a: &Actions,
    facts: &MeasureFacts,
    grid: &crate::quick::measure::grid::Grid,
) -> View {
    use crate::quick::measure::layouts::{self, Layout};
    use crate::quick::measure::{survival, xy};
    use sandhill_proto::NumbersAre;
    let p = gp();
    let on = layouts::of(facts);
    let told = |n: NumbersAre| {
        facts
            .numbers
            .as_ref()
            .is_some_and(|k| k.value == n && k.from == QuickFrom::Told)
    };
    // Read from the table (Found), guessed while what the numbers are
    // waits (Guess), or picked (Q1212).
    let tag_of = |layout: Layout| -> Option<&'static str> {
        if layout != on || grid.no_values() {
            return None;
        }
        if spec::numbers_asked(facts, grid) {
            return Some("Guess");
        }
        let picked = match layout {
            Layout::Survival => facts.survival.as_ref().is_some_and(|s| s.picked),
            Layout::Counts => {
                facts.counts.as_ref().is_some_and(|c| c.picked) || told(NumbersAre::Counts)
            }
            Layout::Xy => facts.xy.as_ref().is_some_and(|x| x.picked),
            Layout::Groups => {
                facts.groups_picked || facts.numbers.is_none() || told(NumbersAre::Measurements)
            }
            Layout::TwoWay | Layout::Several => true,
        };
        (!picked).then_some("Found")
    };
    let empty = layouts::untyped(facts, grid);
    // What the table fits as read, or was read as.
    let fits = |layout: Layout| layouts::fits(facts, grid, layout);
    let as_groups = if !fits(Layout::Groups) && !empty {
        "Needs one column for each group."
    } else if survival::shape(grid, false).is_some_and(|sh| {
        sh.layout == sandhill_proto::SurvivalLayout::Rows
            && sh.group.is_some()
            && sh.event.is_some()
    }) {
        "This table: the times compared by group, the people still followed miscounted."
    } else if xy::shape(grid, false).is_some() || spec::turned(facts, grid).is_some() {
        "This table: each row a group, its repeats the samples."
    } else {
        "This table: each column a group."
    };
    let mut cards = view()
        .flex_row()
        .flex_wrap()
        .items_stretch()
        .gap(px(look::GAP_8))
        .max_w(px(1000.0));
    for (layout, name, detail, pick, here, id) in [
        (
            Layout::Groups,
            "Groups side by side",
            "One column for each group, one row for each sample or experiment.",
            a.groups_layout.clone(),
            as_groups,
            "measure-layout-groups",
        ),
        (
            Layout::Several,
            "Several measures",
            "A column for each measure, another naming each row's group.",
            a.several_layout.clone(),
            "This table: each measure compared between the groups.",
            "measure-layout-several",
        ),
        (
            Layout::TwoWay,
            "Two things varied",
            "Rows are one thing, columns the other, with repeats side by side.",
            a.two_way_layout.clone(),
            if fits(Layout::TwoWay) {
                "This table: the repeats side by side under each column."
            } else {
                "Needs repeats side by side under each column."
            },
            "measure-layout-two-way",
        ),
        (
            Layout::Xy,
            "X and Y",
            "A dose, a time or another measure in the first column, then each series with its repeats side by side.",
            a.xy_layout.clone(),
            if fits(Layout::Xy) {
                "This table: a curve or a line through the first column."
            } else {
                "Needs numbers down the first column."
            },
            "measure-layout-xy",
        ),
        (
            Layout::Survival,
            "Time to an event",
            "One row a person: the time, whether the event happened, the group.",
            a.survival_layout.clone(),
            if fits(Layout::Survival) {
                "This table: one row a person."
            } else {
                "Needs a time and a column of 1 and 0."
            },
            "measure-layout-survival",
        ),
        (
            Layout::Counts,
            "Counts",
            "How many fell in each box: responders by treatment, and the like.",
            a.counts_layout.clone(),
            if fits(Layout::Counts) {
                "This table: how many fell in each box."
            } else {
                "Needs whole numbers, named over the rows and columns."
            },
            "measure-layout-counts",
        ),
    ] {
        let (is_on, can) = (layout == on, fits(layout) || empty);
        // Read from a table's shape alone: no other has this card.
        if layout == Layout::Several && (empty || !can) {
            continue;
        }
        let tag_now = tag_of(layout);
        let card = view()
            .flex_1()
            .min_w(px(120.0))
            .gap(px(look::GAP_4))
            .p(px(look::GAP_8))
            .rounded(px(look::RADIUS));
        // KokonutUI's picked card (Juanjose, 2026-12-18, Q1490 A).
        let card = look::controls::option_card(card, is_on)
            .opacity(if can { 1.0 } else { 0.5 })
            .test_id(id)
            .child(bold(name.to_string()))
            .child(line(detail.to_string(), p.muted))
            .child((!empty).then(|| {
                view()
                    .gap(px(look::GAP_2))
                    .items_start()
                    .child(tag_now.map(tag))
                    .child(line(here.to_string(), if can { p.text } else { p.muted }).w_full())
            }));
        cards = cards.child(if !is_on && can {
            card.on_press(move || pick())
        } else {
            card
        });
    }
    cards
}

/// The note while what the numbers are waits (Q1212).
pub(super) const NUMBERS_NOTE: &str = "Whether these are measurements or counts decides the test, and only you know it. Answer it under the table.";

/// "What are these numbers?" for a table that could be counts or
/// measurements (Q1212), the guess waiting.
pub(super) fn numbers_box(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> Option<View> {
    use sandhill_proto::NumbersAre;
    let p = gp();
    let grid = ui.grid.get_untracked();
    if !spec::numbers_asked(&d.facts, &grid) {
        return None;
    }
    let guess = d.facts.numbers.as_ref().map(|k| k.value)?;
    let what = grid.names_head.trim().to_string();
    let heads: Vec<String> = grid
        .groups
        .iter()
        .map(|g| g.trim().to_string())
        .filter(|g| !g.is_empty())
        .collect();
    let control = heads
        .iter()
        .find(|h| crate::quick::measure::guess::says_control(h))
        .cloned();
    let mut q = view()
        .gap(px(look::GAP_6))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .bg(look::liquid::washed(p.chrome))
        .max_w(px(640.0))
        .test_id("measure-numbers")
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(bold("What are these numbers?"))
                .child(tag("Guess")),
        );
    for (answer, title, detail, id) in [
        (
            NumbersAre::Measurements,
            if what.is_empty() {
                "A measurement of each sample".to_string()
            } else {
                format!("A measurement of each sample: {}", what.to_lowercase())
            },
            "Each row is measured in every column: the columns are compared as groups (Groups side by side), each row with itself.",
            "measure-numbers-measurements",
        ),
        (
            NumbersAre::Counts,
            "How many people or samples fell in each box".to_string(),
            "Each number counts separate things sorted by row and column, as responders by treatment: tested as Counts.",
            "measure-numbers-counts",
        ),
    ] {
        let pick = a.numbers.clone();
        q = q.child(choice(
            guess == answer,
            &title,
            detail,
            Some(Rc::new(move || pick(answer))),
            id,
        ));
    }
    let why = match (guess, control) {
        (NumbersAre::Measurements, Some(c)) => format!(
            "Sandhill guesses the first because the columns are named like groups, with a control ({c}), not like outcomes (responded, did not). Only you know what the numbers are."
        ),
        (NumbersAre::Measurements, None) => {
            "Sandhill guesses the first because the columns are named like groups, not like outcomes. Only you know what the numbers are.".to_string()
        }
        (NumbersAre::Counts, _) => format!(
            "Sandhill guesses the second because the columns are named like outcomes{}, not like groups with a control. Only you know what the numbers are.",
            heads.first().map(|h| format!(" ({h})")).unwrap_or_default()
        ),
    };
    let confirm = a.numbers.clone();
    q = q.child(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(line(why, p.muted).flex_1().min_w(px(0.0)))
            .child(
                small_button("That Is Right", Kind::Primary, true, move || confirm(guess))
                    .test_id("measure-numbers-right"),
            ),
    );
    Some(q)
}

/// A box that stops: a warn edge, a heading, what to do.
fn stop(heading: String, body: String) -> View {
    let p = gp();
    view()
        .gap(px(look::GAP_2))
        .px(px(look::GAP_8))
        .py(px(look::GAP_6))
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .border_l(px(2.0))
        .border_l_color(p.warn)
        .max_w(px(640.0))
        .child(bold(heading))
        .child(line(body, p.muted))
}

/// Over the numbers whose test, model or curve can't be worked out: what
/// happened, what was not calculated and what one can do, with R's own
/// words under the pointer.
fn no_answer(ui: MeasureUi) -> Option<View> {
    let failed = ui.error.get()?;
    failed.asked.as_ref()?;
    let (heading, rest) = failed.parts();
    let said = stop(heading.to_string(), rest.to_string()).test_id("measure-no-answer");
    Some(
        view()
            .items_start()
            .pb(px(look::GAP_8))
            .child(with_r_words(said, &failed.r_words)),
    )
}

/// A check with R's own words under the pointer where it is of what R could
/// not work out.
fn result_check(c: &sandhill_proto::GroupCheck, result: &sandhill_proto::GroupResult) -> View {
    let line = check(words::typographic(&c.text), c.level == "warn");
    let none = matches!(c.kind.as_str(), "fit" | "hazard");
    with_r_words(line, if none { &result.r_words } else { "" })
}

thread_local! {
    /// Where each table's page was scrolled to, by its file.
    static SCROLLED: std::cell::RefCell<std::collections::HashMap<String, f32>> =
        Default::default();
}

/// The page: its body (made again only when the page changes), then the
/// footer.
pub fn page(d: PageData, a: Actions, ui: MeasureUi) -> View {
    let d = Rc::new(d);
    let ld = d.clone();
    let now = computed(move || layout(&ld, ui));
    let (bd, ba) = (d.clone(), a.clone());
    let (sd, sa) = (d.clone(), a.clone());
    // Explore makes the page again whenever the session changes; changed
    // twice in one turn, nsh makes its scroll view anew (#6188), at its
    // top. It comes back where it was scrolled to (Q1378: Options…' Keep
    // runs the table again), as the blot picture does across a lane.
    let key = d.file.clone();
    let to = SCROLLED.with(|s| s.borrow().get(&key).copied());
    let scroller = element_ref();
    let placed = std::cell::Cell::new(false);
    let (fd, fa) = (d, a);
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .child(
            scroll()
                .flex_1()
                .min_h(px(0.0))
                .element_ref(&scroller)
                .test_id("measure-page")
                .on_scroll(move |e: &ScrollEvent| {
                    SCROLLED.with(|s| s.borrow_mut().insert(key.clone(), e.offset.y.0));
                })
                .on_layout(move |_: &Bounds<Points>| {
                    if let Some(y) = to.filter(|&y| y > 0.0)
                        && !placed.replace(true)
                    {
                        request_animation_frame(move |_| {
                            scroller.scroll_to(point(px(0.0), px(y)), false);
                        });
                    }
                })
                .child(
                    view()
                        .px(px(look::PANE_PAD_X))
                        .py(px(look::PANE_PAD_Y))
                        .child(dynamic(move || left::first(&sd, &sa, ui)))
                        .child(dynamic(move || {
                            (now.get() == Layout::Numbers)
                                .then(|| no_answer(ui))
                                .flatten()
                        }))
                        .child(dynamic(move || {
                            let l = now.get();
                            untracked(|| body(l, &bd, &ba, ui))
                        })),
                ),
        )
        .child(dynamic(move || {
            let l = now.get();
            footer(l, &fd, &fa, ui)
        }))
}

fn body(l: Layout, d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let several = d.facts.several.is_some();
    let two = d.facts.two_way.is_some();
    let xy = d.facts.xy.is_some();
    let survival = d.facts.survival.is_some();
    let counts = d.facts.counts.is_some();
    match l {
        Layout::New => new_table::body(d, a, ui),
        Layout::Numbers if survival => survival::numbers_body(d, a, ui),
        Layout::Result if survival => survival::result_body(d, a, ui),
        Layout::Choose if survival => survival::choose_body(d, a, ui),
        Layout::Numbers if counts => counts::numbers_body(d, a, ui),
        Layout::Result if counts => counts::result_body(d, a, ui),
        Layout::Choose if counts => counts::choose_body(d, a, ui),
        Layout::Numbers if xy => xy::numbers_body(d, a, ui),
        Layout::Result if xy => xy::result_body(d, a, ui),
        Layout::Choose if xy => xy::choose_body(d, a, ui),
        Layout::Numbers if several => several::numbers_body(d, a, ui),
        Layout::Result if several => several::result_body(d, a, ui),
        Layout::Numbers if two => two_way::numbers_body(d, a, ui),
        Layout::Result if two => two_way::result_body(d, a, ui),
        Layout::Numbers => numbers_body(d, a, ui),
        Layout::Result => result_body(d, a, ui),
        Layout::Choose => choose::body(d, a, ui),
        Layout::Methods => methods::body(d, a, ui),
    }
}

// ---- Your numbers --------------------------------------------------------------

/// The grid with what goes under it: the keys while the keyboard is in
/// it, and Leave Out… when asked.
fn grid_column(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let la = a.clone();
    column()
        .gap(px(look::GAP_6))
        // Beside a figure, a wide grid scrolls in the room that is left.
        .min_w(px(0.0))
        .flex_shrink(1.0)
        .child(grid::grid(&d.name, &d.facts, a, ui, d.editable))
        .child(dynamic(move || ui.keyboard.get().then(grid::keys_line)))
        .child(dynamic(move || leaving(ui, &la)))
}

/// Leave Out…, asked for one cell: the reason, Cancel, Leave Out.
fn leaving(ui: MeasureUi, a: &Actions) -> Option<View> {
    let p = gp();
    let pos = ui.leaving.get()?;
    let at = ui.grid.with_untracked(|g| words::cell_name(g, pos));
    let keep = a.clone();
    let escape = ui;
    on_key("escape", move |_| escape.leaving.set(None));
    Some(
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(look::GAP_6))
            .px(px(look::GAP_8))
            .py(px(look::GAP_4))
            .rounded(px(look::CONTROL_RADIUS))
            .bg(p.ink(look::ROW_HOVER))
            .max_w(px(640.0))
            .child(t(format!("Leave out {at}?")))
            .child(
                field(ui.reason, "Why, for the methods")
                    .w(px(220.0))
                    .auto_focus(true)
                    .test_id("measure-leave-reason"),
            )
            .child(small_button("Cancel", Kind::Plain, true, move || {
                ui.leaving.set(None)
            }))
            // Only the button follows the reason as it is typed: the field
            // keeps the keyboard.
            .child(dynamic(move || {
                let has_reason = !ui.reason.with(|r| r.trim().is_empty());
                let keep = keep.clone();
                small_button("Leave Out", Kind::Primary, has_reason, move || {
                    let reason = ui.reason.get_untracked().trim().to_string();
                    ui.leaving.set(None);
                    ui.reason.set(String::new());
                    (keep.leave_out)(pos, reason);
                })
                .test_id("measure-leave-out")
            })),
    )
}

/// The cell Leave Out… asks about: the picked one when it holds a value
/// not left out, else the first cell that is not a number.
pub fn leave_out_target(facts: &MeasureFacts, ui: MeasureUi) -> Option<Pos> {
    // Time to an event: the first person who can't be counted as they are;
    // their whole row is left out (phase 4).
    if facts.survival.is_some() {
        return ui
            .grid
            .with_untracked(|g| super::survival::open_time_cell(g, facts));
    }
    ui.grid.with_untracked(|g| {
        let active = g.active;
        let usable = |pos: Pos| {
            pos.row >= 1
                && pos.col >= 1
                && !g.text(pos).is_empty()
                && g.left_out(pos).is_none()
                && kept::can_leave_out(facts, g, pos)
        };
        if usable(active) {
            return Some(active);
        }
        g.marks()
            .into_iter()
            .map(|(pos, _, _)| pos)
            .find(|pos| usable(*pos))
    })
}

/// "What is one row?" with its three answers (`table`, `p1-repeats`).
fn one_row_box(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    let known = d.one_row().cloned();
    let guessed = known
        .as_ref()
        .is_some_and(|k| k.from == QuickFrom::Suggested);
    let picked = known.as_ref().map(|k| k.value);
    let told = !guessed && picked.is_some();
    let (groups, values, rows, names) = ui.grid.with_untracked(|g| {
        let used = Used::of(&d.facts, g);
        (
            used.names(),
            used.count(),
            g.used_rows().len(),
            g.names.clone(),
        )
    });
    let mut q = view()
        .gap(px(look::GAP_6))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .bg(look::liquid::washed(p.chrome))
        .max_w(px(640.0))
        .test_id("measure-one-row")
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(bold("What is one row?"))
                .child(guessed.then(|| tag("Guess"))),
        );
    // Rows whose names repeat (wells of experiments) add a fourth answer.
    let mut answers = vec![OneRowIs::Sample, OneRowIs::Experiment, OneRowIs::Repeat];
    if picked == Some(OneRowIs::Well)
        || crate::quick::measure::guess::one_row(&names) == OneRowIs::Well
    {
        answers.push(OneRowIs::Well);
    }
    for answer in answers {
        let on = picked == Some(answer);
        let (title, detail) =
            words::one_row_answer(answer, &groups, &names, values, rows, on, told);
        let pick = a.one_row.clone();
        q = q.child(choice(
            on,
            title,
            &detail,
            Some(Rc::new(move || pick(answer))),
            &format!("measure-one-row-{answer:?}").to_lowercase(),
        ));
    }
    if told && picked == Some(OneRowIs::Repeat) {
        let n = Used::of(&d.facts, &ui.grid.get_untracked()).most();
        let (heading, body) = words::repeats_stop(n);
        q = q.child(stop(heading.into(), body));
    }
    if guessed && let Some(guess) = picked {
        let confirm = a.one_row.clone();
        q = q.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(
                    line(words::one_row_why(guess, &names), p.muted)
                        .flex_1()
                        .min_w(px(0.0)),
                )
                .child(
                    small_button("That Is Right", Kind::Primary, true, move || confirm(guess))
                        .test_id("measure-that-is-right"),
                ),
        );
    }
    q
}

/// The question shows until it is answered, while its fact is open on
/// the card, and while the answer is repeats alone.
fn asks_one_row(d: &PageData) -> bool {
    d.asking
        || d.one_row()
            .is_none_or(|k| k.from == QuickFrom::Suggested || k.value == OneRowIs::Repeat)
}

fn numbers_body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let pd = d.clone();
    let head = column()
        .gap(px(look::GAP_4))
        .child(title("Your numbers"))
        // A table that could be read another way shows the layouts (Q1212).
        .child(
            (d.facts.groups_picked || d.facts.numbers.is_some())
                .then(|| ui.grid.with_untracked(|g| layout_cards(a, &d.facts, g))),
        )
        .child(dynamic(move || {
            let marks = ui.grid.with(|g| spec::open_marks(&pd.facts, g));
            prose(ui.grid.with(|g| words::numbers_prose(&pd.facts, g, marks)))
        }));
    let gd = d.clone();
    let mut results = column()
        .gap(px(look::GAP_8))
        .pt(px(look::GAP_6))
        .child(grid_column(d, a, ui));
    // Measurements or counts first (Q1212), then what one row is.
    if let Some(numbers) = numbers_box(d, a, ui) {
        results = results.child(numbers);
    } else if asks_one_row(d) && !ui.grid.with_untracked(|g| g.no_values()) {
        results = results.child(one_row_box(d, a, ui));
    }
    results = results.child(dynamic(move || {
        if gd.told() != Some(OneRowIs::Experiment) {
            return None;
        }
        ui.grid.with(|g| {
            if spec::open_marks(&gd.facts, g) > 0 {
                return None;
            }
            let used = Used::of(&gd.facts, g);
            let gaps = used.gaps(g);
            let (r, lacks) = gaps.first()?;
            let (heading, body) = words::gap_box(&g.row_name(*r), lacks, used.complete_rows(g));
            Some(stop(heading, body))
        })
    }));
    let nd = d.clone();
    let na = a.clone();
    let notes_view = view().child(dynamic(move || numbers_notes(&nd, &na, ui)));
    beside_notes(d.beside, head, results, notes_view)
}

/// Your numbers' notes: what waits, the marked cells with what to do,
/// the gaps, the values left out, then what passed.
fn numbers_notes(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let facts = &d.facts;
    let grid = ui.grid.get();
    let used = Used::of(facts, &grid);
    let waiting = spec::waiting(facts, &grid);
    let mut warnings = Vec::new();
    let mut oks = Vec::new();
    let marks = grid.marks();
    let open: Vec<_> = marks
        .iter()
        .filter(|(pos, _, _)| grid.left_out(*pos).is_none())
        .collect();
    if waiting == Some(Waiting::Numbers) {
        warnings.push(check(NUMBERS_NOTE, true));
    }
    if waiting == Some(Waiting::OneRow) {
        warnings.push(check(
            "What one row is decides the test, and only you know it. Answer it under the table.",
            true,
        ));
    }
    for (pos, text, mark) in &open {
        warnings.push(check(
            words::mark_note(&words::cell_name(&grid, *pos), text, mark),
            true,
        ));
    }
    let told = d.told();
    if told == Some(OneRowIs::Experiment) && open.is_empty() {
        let complete = used.complete_rows(&grid);
        let all = grid.used_rows().len();
        for (r, lacks) in used.gaps(&grid) {
            warnings.push(check(
                words::gap_warning(&grid.row_name(r), &lacks, complete, all),
                true,
            ));
        }
    }
    let mut look_at = None;
    if let Some(Waiting::Repeats(n)) = &waiting {
        warnings.push(check(words::repeats_warning(*n, &grid.names), true));
        let guessed = super::guess::one_row(&grid.names) == OneRowIs::Repeat;
        look_at = Some(words::repeats_look(&grid.names, guessed));
    }
    if let Some(
        w @ (Waiting::Unnamed(_)
        | Waiting::SameName(_)
        | Waiting::SameRow(_)
        | Waiting::NotPositive(..)
        | Waiting::Few(_)),
    ) = &waiting
    {
        warnings.push(check(words::waiting_footer(w), true));
    }
    oks.extend(left::left_notes(facts, &grid, a));
    let numbers = grid.numbers();
    if !open.is_empty() {
        let mark = match grid.decimals {
            sandhill_daemon::quick::paste::Decimals::Comma => {
                ", with a comma for decimals throughout"
            }
            sandhill_daemon::quick::paste::Decimals::Point => {
                ", with a dot for decimals throughout"
            }
            _ => "",
        };
        oks.push(check(
            format!("The other {numbers} read as numbers{mark}."),
            false,
        ));
        let names: Vec<String> = grid
            .used_rows()
            .iter()
            .map(|&r| grid.names[r].clone())
            .filter(|n| !n.is_empty())
            .collect();
        if grid.unnamed_group().is_none() && !names.is_empty() {
            oks.push(check(
                format!(
                    "Every group has a name over its column; the rows are named {}.",
                    words::span(&names)
                ),
                false,
            ));
        }
        look_at = Some("the marked cells. Nothing is turned into a number by itself: a value left out stays in the table, struck through, and the methods say which and why.".into());
    } else if told == Some(OneRowIs::Experiment) && !used.gaps(&grid).is_empty() {
        oks.push(check("Every other experiment has every group.", false));
        if let Some(c) = words::control_note(facts, &used.names(), false) {
            oks.push(check(c, false));
        }
        let first = used.gaps(&grid)[0].0;
        look_at = Some(format!(
            "{}’s row. The mixed model that keeps every value of an experiment with a gap is worked out with nlme, from the Statistics kit in R and Python.",
            grid.row_name(first)
        ));
    } else if waiting != Some(Waiting::Repeats(used.most())) {
        let missing = grid
            .used_rows()
            .iter()
            .map(|&r| {
                used.groups
                    .iter()
                    .filter(|(c, _, _)| grid.cells[r][*c].is_empty())
                    .count()
            })
            .sum::<usize>();
        oks.push(check(words::read_as_numbers(numbers, missing), false));
        if used.groups.len() >= 2 {
            oks.push(check(
                format!(
                    "{}. With 2 in a group a test runs with a caution; with 1 it does not.",
                    words::sizes(&used)
                ),
                false,
            ));
        }
        if let Some(c) = words::control_note(facts, &used.names(), true) {
            oks.push(check(c, false));
        }
        if look_at.is_none() {
            look_at = Some("the names over the columns and before the rows. Sandhill took the top row as group names and the first column as row names because neither holds numbers.".into());
        }
    }
    notes(warnings, oks, look_at)
}

// ---- Compare groups ------------------------------------------------------------

/// The result dims while a number changes or a newer result is coming.
fn dimmed(ui: MeasureUi) -> bool {
    ui.typing() || ui.live.with(|l| l.behind())
}

/// The figure's box (`measure-figure`), `width` points wide: the picture,
/// or what it waits for.
fn figure_cell_wide(d: &Rc<PageData>, a: &Actions, ui: MeasureUi, width: f32) -> View {
    let p = gp();
    let open = a.open_figure.clone();
    // Time to an event and counts name their figure from the table's
    // columns, as the request does ("Still in remission by treatment").
    let asked = ui.outcome.with_untracked(|o| {
        o.as_ref()
            .and_then(|o| o.spec.figure.as_ref())
            .map(|f| f.label.clone())
            .filter(|l| !l.is_empty())
    });
    let phase4 = d.facts.survival.is_some() || d.facts.counts.is_some();
    let label = match asked {
        Some(l) if phase4 => l,
        _ => spec::figure_name(&d.file, &d.facts),
    };
    let options = ui;
    let show = a.show_options.clone();
    view()
        .gap(px(look::GAP_4))
        .items_center()
        .w(px(width))
        .flex_none()
        .child(dynamic(move || {
            // Survival curves and counts' bars keep their own shape too, so
            // no band shows beside them (phase 4).
            let shape = ui.outcome.with(|o| {
                let o = o.as_ref()?;
                let own = o.figure_size().filter(|_| phase4);
                own.map(|(w, h)| (w / h) as f32).or(o.figure_shape())
            });
            let mut frame = figures::frame();
            if let Some(ratio) = shape {
                frame = frame.max_w(px(width)).aspect_ratio(ratio);
            }
            let frame = frame
                .test_id("measure-figure")
                .opacity(if dimmed(ui) { 0.45 } else { 1.0 })
                .on_press({
                    let open = open.clone();
                    move || open()
                });
            match ui.figure.get() {
                Some(url) => {
                    frame.child(image(url).w_full().h_full().object_fit(ResizeMode::Contain))
                }
                None => frame.child(line("Drawing the figure…", p.muted)),
            }
        }))
        .child(
            // The figure's name gives way to the buttons, however many
            // measures it names (Juanjose, 2026-12-29).
            view()
                .flex_row()
                .items_center()
                .max_w(px(width))
                .gap(px(look::GAP_8))
                .child(gives_way(t(label.clone()), label))
                .child({
                    // Add to Page (Q1208): onto the newest figure page, or
                    // a new one; once on a page, it opens that page.
                    let (add, open, on) = (
                        a.add_to_page.clone(),
                        a.open_page.clone(),
                        d.on_page.clone(),
                    );
                    match on {
                        Some(page) => {
                            small_button(&format!("On {page}"), Kind::Plain, true, move || {
                                open(page.clone())
                            })
                            .flex_none()
                            .test_id("measure-on-page")
                        }
                        None => small_button("Add to Page", Kind::Plain, true, move || add())
                            .flex_none()
                            .test_id("measure-add-to-page"),
                    }
                })
                .child(
                    small_button("Options…", Kind::Plain, true, move || {
                        let current = options.outcome.with_untracked(|o| {
                            o.as_ref()
                                .map(|o| o.spec.options.clone())
                                .unwrap_or_default()
                        });
                        options
                            .axis_name
                            .set(current.axis_name.clone().unwrap_or_default());
                        options.title.set(current.title.clone().unwrap_or_default());
                        options.text_size.set(format!("{}", current.text_size));
                        options
                            .axis_from
                            .set(current.axis_from.map(number_text).unwrap_or_default());
                        options
                            .axis_to
                            .set(current.axis_to.map(number_text).unwrap_or_default());
                        options.names_made.update(|n| *n += 1);
                        // A dialog over the window (Q1378): the page under
                        // it stays as it is, where it was scrolled.
                        options.options.set(Some(OptionsDraft::new(current)));
                        show(true);
                    })
                    .flex_none()
                    .test_id("measure-options"),
                ),
        )
}

/// The comparisons as a table.
fn comparisons_table(outcome: &Outcome) -> View {
    let head = words::comparison_headers(&outcome.spec, outcome).to_vec();
    let rows = (outcome.result.comparisons.iter())
        .map(|c| words::comparison_row(&outcome.spec, c).to_vec())
        .collect();
    let widths = [Width::Names].into_iter().chain([Width::Least(150.0); 3]);
    let widths: Vec<Width> = widths.collect();
    full_table(head, rows, &widths, "measure-comparisons")
}

/// A result's figure, `width` points wide, its `tables` and the numbers it
/// was made from. The grid stands beside the figure when both fit, the
/// tables under them; else the tables straight under the figure and the
/// grid after them, so the result shows without scrolling (Q1126). Made
/// again only when that changes, not as a number is typed or a long name
/// kept: a grid wider than its room scrolls there.
fn figure_and_numbers(
    d: &Rc<PageData>,
    a: &Actions,
    ui: MeasureUi,
    width: f32,
    tables: impl Fn() -> Option<View> + 'static,
) -> View {
    let middle = d.middle;
    let fits = computed(move || {
        let groups = ui.grid.with(|g| g.groups.len());
        middle >= width + look::GAP_12 + grid::width(groups)
    });
    let tables = Rc::new(tables);
    let (d, a) = (d.clone(), a.clone());
    view().child(dynamic(move || {
        let tables = tables.clone();
        let tables = view().child(dynamic(move || tables()));
        let col = column().gap(px(look::GAP_8)).pt(px(look::GAP_6));
        Some(if fits.get() {
            col.child(
                view()
                    .flex_row()
                    .items_start()
                    .gap(px(look::GAP_12))
                    .child(figure_cell_wide(&d, &a, ui, width))
                    .child(grid_column(&d, &a, ui)),
            )
            .child(tables)
            .test_id("measure-results-beside")
        } else {
            col.child(figure_cell_wide(&d, &a, ui, width))
                .child(tables)
                .child(grid_column(&d, &a, ui))
                .test_id("measure-results-under")
        })
    }))
}

fn result_body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    let change = ui;
    let r_ready = d.r_ready;
    // When working the result out again began, for its time from 3
    // seconds (Q1294); typing isn't working.
    let working_since =
        look::motion::since_when(move || ui.live.with(|l| l.behind()) && !ui.typing() && r_ready);
    let pairs = d.facts.pairs.clone();
    let head = column()
        .gap(px(look::GAP_4))
        .child(title("Compare groups"))
        .child(dynamic(move || {
            let outcome = ui.outcome.get()?;
            let dim = dimmed(ui);
            let typing = ui.typing();
            let behind = ui.live.with(|l| l.behind());
            let mut col = column()
                .gap(px(look::GAP_4))
                .child(prose(words::result_prose(&outcome.spec, &outcome)))
                .child(
                    t(words::sentence(&outcome.sentence))
                        .text_color(if dim { p.muted } else { p.text })
                        .w_full()
                        .max_w(|| px(look::reading_measure()))
                        .test_id("measure-sentence"),
                );
            if typing {
                let at = ui.grid.with(|g| {
                    let pos = g.active;
                    if pos.row == 0 || pos.col == 0 {
                        "A name".to_string()
                    } else {
                        format!(
                            "{}’s {}",
                            g.row_name(pos.row - 1),
                            g.groups.get(pos.col - 1).cloned().unwrap_or_default()
                        )
                    }
                });
                col = col.child(busy_line(
                    format!(
                        "{at} is being changed: the result is worked out again half a second after you stop typing."
                    ),
                    None,
                ));
            } else if behind && !r_ready {
                // Q1071: without R the result waits, and says so.
                col = col.child(check("Out of date: run it again.", true));
            } else if behind {
                col = col.child(busy_line(
                    "Working the result out again…".to_string(),
                    Some(working_since),
                ));
            }
            Some(
                col.child(
                    row()
                        .gap(px(look::GAP_8))
                        .child(t("Test").text_color(p.muted))
                        .child(bold(words::typographic(&outcome.result.test)))
                        .child(t(words::values_as(&outcome.spec)).text_color(p.muted))
                        .child(
                            small_button("Change…", Kind::Plain, true, {
                                let pairs = pairs.clone();
                                move || open_choose(pairs.clone(), change)
                            })
                            .test_id("measure-change-test"),
                        ),
                ),
            )
        }));
    let width = figures::FIGURE_MAX_WIDTH * 0.75;
    let results = figure_and_numbers(d, a, ui, width, move || {
        let outcome = ui.outcome.get()?;
        let dim = dimmed(ui);
        Some(
            column()
                .gap(px(look::GAP_6))
                .opacity(if dim { 0.45 } else { 1.0 })
                .child(prose(words::sentence(&words::overall(&outcome))))
                .child(comparisons_table(&outcome)),
        )
    });
    let na = a.clone();
    let notes_view = view().child(dynamic(move || result_notes(&na, ui)));
    beside_notes(d.beside, head, results, notes_view)
}

/// A line with the running mark, and how long the work has gone on from
/// 3 seconds when it began at `since` (Q1294).
fn busy_line(s: String, since: Option<Signal<Option<i64>>>) -> View {
    let p = gp();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .child(look::motion::spinner(look::icon_small))
        .child(t(s).text_color(p.muted))
        .children(since.map(|since| {
            look::motion::wait_time_since(move || since.get(), |t| t).text_color(p.muted)
        }))
}

/// Opens Change… on the result's choices, and on `pairs`, those that What we
/// know has: they follow their groups' names before a result does.
pub(crate) fn open_choose(pairs: Vec<[String; 2]>, ui: MeasureUi) {
    let asked = || {
        ui.error
            .with_untracked(|e| e.as_ref()?.asked.as_deref().cloned())
    };
    let Some(spec) = ui
        .outcome
        .with_untracked(|o| o.as_ref().map(|o| o.spec.clone()))
        .or_else(asked)
    else {
        return;
    };
    let xy = xy::draft_of(&spec);
    if let Some(x) = &xy {
        ui.dilution.set(x.dilution.clone());
        ui.fix_value.set(if x.bottom == "0" {
            String::new()
        } else {
            x.bottom.clone()
        });
    }
    ui.panel.set(Panel::Choose(ChooseDraft {
        compare: spec.compare,
        compare_as: spec.compare_as,
        test: spec.test,
        pairs,
        correction: spec.correction.clone(),
        inside: spec.inside,
        xy,
        survival: spec.survival.as_ref().map(|s| super::SurvivalDraft {
            test: s.test,
            hazard: s.hazard,
            all: s.three.as_deref() == Some("all"),
        }),
        counts: spec.counts.as_ref().map(|c| super::CountsDraft {
            test: c.test,
            all: c.three.as_deref() == Some("all"),
            ordered: c.ordered,
        }),
    }));
}

/// The spreads on the doubling scale, when every value is above zero and
/// differences were compared, and they are alike as ratios: what Compare
/// Ratios offers (`p1-results`).
pub fn ratios_alike(outcome: &Outcome) -> Option<Vec<f64>> {
    let (facts, grid) = &*outcome.read;
    if outcome.spec.compare_as != CompareAs::Differences || facts.several.is_some() {
        return None;
    }
    let limit = outcome.result.spread.as_ref()?.sd_limit;
    let used = Used::of(facts, grid);
    let mut sds = Vec::new();
    for (_, _, values) in &used.groups {
        if values.iter().any(|(_, v)| *v <= 0.0) || values.len() < 2 {
            return None;
        }
        let logs: Vec<f64> = values.iter().map(|(_, v)| v.log2()).collect();
        let mean = logs.iter().sum::<f64>() / logs.len() as f64;
        let var = logs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (logs.len() - 1) as f64;
        sds.push(var.sqrt());
    }
    let (lo, hi) = sds
        .iter()
        .fold((f64::MAX, 0f64), |(lo, hi), s| (lo.min(*s), hi.max(*s)));
    (lo > 0.0 && hi / lo <= limit).then_some(sds)
}

/// The warnings of a result: R's checks (the spread one written out),
/// then any value far from the rest. Each with its short words.
pub fn result_warnings(outcome: &Outcome) -> Vec<(String, String, String)> {
    let (facts, grid) = &*outcome.read;
    let alike = ratios_alike(outcome);
    let mut out: Vec<(String, String, String)> = outcome
        .result
        .checks
        .iter()
        .filter(|c| c.level == "warn")
        .map(|c| {
            (
                c.kind.clone(),
                words::warning_text(&c.kind, &c.text, &outcome.spec, outcome, alike.as_deref()),
                words::warning_short(&c.kind, outcome),
            )
        })
        .collect();
    // Several measures and two things varied: the engine's checks say
    // where.
    if facts.several.is_some() || facts.two_way.is_some() {
        return out;
    }
    for far in words::far_values(&Used::of(facts, grid), grid).0 {
        out.push(("far".into(), far, words::warning_short("far", outcome)));
    }
    out
}

fn result_notes(a: &Actions, ui: MeasureUi) -> Option<View> {
    let outcome = ui.outcome.get()?;
    let alike = ratios_alike(&outcome);
    let warnings: Vec<View> = result_warnings(&outcome)
        .into_iter()
        .map(|(kind, text, _)| {
            let mut w = view().gap(px(look::GAP_4)).child(check(text, true));
            if kind == "spread" && alike.is_some() {
                let ratios = a.compare_ratios.clone();
                w = w.child(
                    // Its own width, not the column's.
                    view()
                        .items_start()
                        .pl(px(look::GAP_12 + look::GAP_4))
                        .child(
                            small_button("Compare Ratios", Kind::Plain, true, move || ratios())
                                .test_id("measure-compare-ratios"),
                        ),
                );
            }
            w
        })
        .collect();
    let left: Vec<String> = outcome
        .spec
        .left_out
        .iter()
        .map(|l| format!("{} ({})", words::value_name(l), l.reason))
        .collect();
    let oks = words::result_ok_lines(&outcome.spec, &outcome, &left)
        .into_iter()
        .map(|s| check(s, false))
        .collect();
    let warned = !warnings.is_empty();
    let look_at = words::result_look(&outcome.spec, &outcome, warned);
    Some(notes(warnings, oks, Some(look_at)))
}

// ---- The footer ----------------------------------------------------------------

fn footer(l: Layout, d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    // X and Y (phase 3): Fit a Curve, Fit a Line, Read Off.
    let verb = match d.facts.xy.as_ref().map(|x| x.kind) {
        Some(sandhill_proto::XyKind::Curve) => "Fit a Curve",
        Some(sandhill_proto::XyKind::Line) => "Fit a Line",
        Some(sandhill_proto::XyKind::Standard) => "Read Off",
        // Time to an event and counts (phase 4).
        None if d.facts.survival.is_some() => "Compare Survival",
        None if d.facts.counts.is_some() => "Test the Counts",
        None => "Compare Groups",
    };
    // The engine's checks alone say a phase 3 or 4 result's warnings.
    let own_checks = d.facts.xy.is_some() || d.facts.survival.is_some() || d.facts.counts.is_some();
    let compare_button = |on: bool, primary: bool| {
        let compare = a.compare.clone();
        small_button(
            verb,
            if primary { Kind::Primary } else { Kind::Plain },
            on,
            move || compare(),
        )
        .test_id("measure-compare")
    };
    let change = |pairs: Vec<[String; 2]>| move || open_choose(pairs.clone(), ui);
    let change_buttons = || {
        let methods = ui;
        vec![
            small_button("Change…", Kind::Plain, true, change(d.facts.pairs.clone()))
                .test_id("measure-change"),
            small_button("Script and Methods…", Kind::Plain, true, move || {
                methods.saved.set(None);
                methods.panel.set(Panel::Methods)
            })
            .test_id("measure-methods"),
        ]
    };
    match l {
        Layout::Choose => return choose::footer(d, a, ui),
        Layout::Methods => return methods::footer(ui),
        Layout::New => {
            return footer_bar(
                None,
                words::waiting_footer(&Waiting::Empty),
                vec![compare_button(false, false)],
            );
        }
        _ => {}
    }
    if let Some(error) = ui.error.get() {
        let mut buttons = vec![compare_button(d.r_ready, false)];
        // Another test or curve is a way out.
        let none = error.asked.is_some();
        if none {
            buttons.insert(
                0,
                small_button("Change…", Kind::Plain, true, change(d.facts.pairs.clone()))
                    .test_id("measure-change"),
            );
        }
        let bar = footer_bar(
            Some(if none {
                ("warning", p.warn)
            } else {
                ("step.failed", p.err)
            }),
            if none {
                format!("{}.", error.parts().0.trim_end_matches('.'))
            } else {
                error.said.clone()
            },
            buttons,
        );
        return with_r_words(bar, &error.r_words);
    }
    if ui.running.get() {
        return footer_bar(
            Some((SPINNER, p.running)),
            super::running_words(&d.facts).into(),
            vec![compare_button(false, false)],
        );
    }
    let grid = ui.grid.get();
    let waiting = spec::waiting(&d.facts, &grid);
    let outcome = ui.outcome.get();
    if let Some(w) = waiting {
        let mut buttons = Vec::new();
        if matches!(w, Waiting::Marks(_) | Waiting::Lacks(_)) {
            let (ask, facts) = (ui, d.facts.clone());
            buttons.push(
                small_button("Leave Out…", Kind::Plain, true, move || {
                    if let Some(pos) = leave_out_target(&facts, ask) {
                        ask.reason.set(String::new());
                        ask.leaving.set(Some(pos));
                    }
                })
                .test_id("measure-leave-ask"),
            );
        }
        if matches!(w, Waiting::NoPairs) && outcome.is_some() {
            buttons.push(
                small_button(
                    "Change…",
                    Kind::Primary,
                    true,
                    change(d.facts.pairs.clone()),
                )
                .test_id("measure-change"),
            );
        } else if matches!(w, Waiting::NoPairs) {
            // No result yet to open Change… on.
            let every = a.use_test.clone();
            let draft = ChooseDraft {
                compare: sandhill_proto::CompareWith::EveryPair,
                compare_as: d.facts.compare_as,
                test: None,
                pairs: Vec::new(),
                correction: None,
                inside: None,
                xy: None,
                survival: None,
                counts: None,
            };
            buttons.push(small_button(
                "Compare Every Pair",
                Kind::Primary,
                true,
                move || every(draft.clone()),
            ));
        }
        buttons.push(compare_button(false, false));
        let mark = match w {
            Waiting::Empty | Waiting::OneGroup => None,
            _ => Some(("warning", p.warn)),
        };
        return footer_bar(mark, words::waiting_footer(&w), buttons);
    }
    let Some(outcome) = outcome else {
        // Ready, the first result not back yet.
        if !d.r_ready {
            return footer_bar(
                None,
                "R isn’t running yet: Compare Groups waits for it.".into(),
                vec![compare_button(false, false)],
            );
        }
        let used = Used::of(&d.facts, &grid);
        let gaps = if d.facts.several.is_some() || d.facts.two_way.is_some() {
            Vec::new()
        } else {
            used.gaps(&grid)
        };
        if d.told() == Some(OneRowIs::Experiment)
            && let Some((r, _)) = gaps.first()
        {
            return footer_bar(
                Some(("warning", p.warn)),
                format!(
                    "1 warning: {} lacks a value. The mixed model keeps its other values when the Statistics kit is in R.",
                    grid.row_name(*r)
                ),
                vec![compare_button(true, true)],
            );
        }
        return footer_bar(
            Some(("step.done", p.ok)),
            if d.facts.xy.is_some() {
                "Ready to fit.".into()
            } else if d.facts.survival.is_some() {
                "Ready to compare survival.".into()
            } else if d.facts.counts.is_some() {
                "Ready to test the counts.".into()
            } else {
                "Ready to compare the groups.".into()
            },
            vec![compare_button(true, true)],
        );
    };
    if ui.typing() {
        return footer_bar(
            None,
            "Changing a number: the result follows when you stop typing.".into(),
            change_buttons(),
        );
    }
    if ui.live.with(|l| l.behind()) {
        if !d.r_ready {
            let mut buttons = change_buttons();
            buttons.insert(0, compare_button(false, false));
            return footer_bar(
                Some(("warning", p.warn)),
                "Out of date: run it again.".into(),
                buttons,
            );
        }
        return footer_bar(
            Some((SPINNER, p.running)),
            "Working the result out again…".into(),
            change_buttons(),
        );
    }
    // X and Y's warnings are the engine's checks alone (below); the
    // groups' own (a far value, the spreads) do not apply to it.
    let warnings: Vec<(String, String)> = if own_checks {
        Vec::new()
    } else {
        result_warnings(&outcome)
            .into_iter()
            .map(|(kind, _, short)| (kind, short))
            .collect()
    };
    let xy_warned = own_checks && outcome.result.checks.iter().any(|c| c.level == "warn");
    let counts_left_out =
        !kept::unsettled(&d.facts).is_empty() || !kept::not_applied(&d.facts, &grid).is_empty();
    let mark = if warnings.is_empty() && !xy_warned && !counts_left_out {
        ("step.done", p.ok)
    } else {
        ("warning", p.warn)
    };
    let mut buttons = change_buttons();
    if warnings.iter().any(|(k, _)| k == "far") {
        let (ask, facts) = (ui, d.facts.clone());
        buttons.insert(
            0,
            small_button("Leave Out…", Kind::Plain, true, move || {
                if let Some(pos) = leave_out_target(&facts, ask) {
                    ask.reason.set(String::new());
                    ask.leaving.set(Some(pos));
                }
            }),
        );
    }
    let said = if d.facts.survival.is_some() {
        survival::result_footer(&outcome)
    } else if d.facts.counts.is_some() {
        counts::result_footer(&outcome)
    } else if d.facts.xy.is_some() {
        let thing = d
            .facts
            .xy
            .as_ref()
            .map(|x| x.series_name.clone())
            .unwrap_or_default();
        xy::result_footer(&outcome, &thing)
    } else if let Some(t) = d.facts.two_way.as_ref() {
        let base = two_way::result_footer(&outcome, t);
        if warnings.is_empty() {
            base
        } else {
            format!(
                "{base} {}.",
                words::plural(warnings.len(), "warning", "warnings")
            )
        }
    } else if d.facts.several.is_some() {
        let base = several::result_footer(&outcome);
        if warnings.is_empty() {
            base
        } else {
            format!(
                "{base} {}.",
                words::plural(warnings.len(), "warning", "warnings")
            )
        }
    } else {
        words::result_footer(&outcome.spec, &outcome, &warnings)
    };
    footer_bar(Some(mark), said, buttons)
}

/// A number as Options… shows it in a field: no trailing zeros.
pub(super) fn number_text(v: f64) -> String {
    format!("{v}")
}

/// A row of choices as the drawings show them: one faint track, the
/// picked choice raised on it (`docs/decisions/look.md`, tabs and
/// capsules), so it shows in light as in dark.
pub(crate) fn track() -> View {
    look::capsule(look::tab_track()).gap(px(1.0)).flex_none()
}

/// Long ways to pick one of, after `head` in its row, every one whole at
/// every width (Juanjose, 2026-12-27): one track while they fit the page's
/// `room`, else as few under one another as hold them. Where the longest
/// has no room beside `head` they go under it, and one that is wider than
/// the page has its words on lines.
pub(super) fn ways(head: &str, room: f32, options: Vec<(String, bool, Act)>) -> View {
    const HEAD: f32 = 140.0;
    // A track's own edges, and the gap between two of its choices.
    const EDGES: f32 = 4.0;
    const GAP: f32 = 1.0;
    let beside = room - HEAD - look::GAP_6;
    let longest = options
        .iter()
        .map(|(words, ..)| look::tab_width(words) + EDGES)
        .fold(0.0, f32::max);
    let under = longest > beside;
    let room = if under { room } else { beside };
    let mut rows = view().gap(px(look::GAP_4)).items_start().min_w(px(0.0));
    let (mut row, mut used) = (track(), EDGES);
    for (words, on, pick) in options {
        let wide = look::tab_width(&words);
        if wide + EDGES > room {
            if used > EDGES {
                rows = rows.child(std::mem::replace(&mut row, track()));
                used = EDGES;
            }
            rows = rows.child(way_on_lines(words, on, pick));
            continue;
        }
        if used + wide > room {
            rows = rows.child(std::mem::replace(&mut row, track()));
            used = EDGES;
        }
        row = row.child(pill(&words, on, move || pick()));
        used += wide + GAP;
    }
    if used > EDGES {
        rows = rows.child(row);
    }
    let head = line(head.to_string(), gp().muted).w(px(HEAD)).flex_none();
    let both = view().gap(px(look::GAP_6)).child(head).child(rows);
    if under {
        both
    } else {
        both.flex_row().items_center()
    }
}

/// A choice in a track of its own, its words on as many lines as they need.
fn way_on_lines(words: String, on: bool, pick: Act) -> View {
    let p = look::palette();
    let round = look::tab_track() / 2.0;
    let mut way = view()
        .min_h(px(look::tab_h()))
        .justify_center()
        .px(px(look::TAB_PAD))
        .py(px(look::GAP_2))
        .rounded(px(round - 2.0))
        .child(
            text(words)
                .text_size(move || px(look::label()))
                .text_color(if on { p.text } else { p.muted }),
        )
        .focus_visible(look::focus_ring)
        .on_press(move || pick());
    way = if on {
        look::raise(way.bg(look::liquid::plate(p.cap_on)))
    } else {
        way.hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
    };
    view()
        .max_w(percentage(1.0))
        .p(px(2.0))
        .rounded(px(round))
        .bg(p.cap_bg)
        .child(way)
}
