//! New table (`new-table`): the five layouts, Groups side by side picked,
//! Two things varied a press away (phase 2), and the empty grid with
//! three groups.

use std::rc::Rc;

use nsh_core::prelude::*;

use super::{Actions, PageData, grid_column, note, prose, title};
use crate::look;
use crate::quick::guided::view::{beside_notes, bold, column, t};
use crate::quick::measure::MeasureUi;
use crate::quick::view::{gp, line};
use crate::welcome::widgets::Tip as _;

/// The layouts a table can start from (section 2): name, what it holds,
/// and whether phase 1 offers it.
const LAYOUTS: [(&str, &str, bool); 5] = [
    (
        "Groups side by side",
        "One column for each group, one row for each sample or experiment. For a t-test or ANOVA.",
        true,
    ),
    (
        "Two things varied",
        "Rows are one thing (the cell line), columns the other (the drug), with repeats side by side.",
        true,
    ),
    (
        "X and Y",
        "A dose, a time or another measure in the first column. For a curve, a line or a correlation.",
        true,
    ),
    (
        "Time to an event",
        "One row for each person: the time, whether the event happened, and the group.",
        true,
    ),
    (
        "Counts",
        "How many fell in each box, such as responders and non-responders by treatment.",
        true,
    ),
];

/// A layout's card: a small table drawn in lines, its name and what it
/// holds. Groups side by side is picked; Two things varied, and X and Y
/// (phase 3), lay the grid out for themselves when pressed.
fn layout_card(name: &str, detail: &str, offered: bool, picked: &str, a: &Actions) -> View {
    let on = name == picked;
    let p = gp();
    let mini = {
        let mut m = view().gap(px(1.0)).w(px(56.0));
        for r in 0..4 {
            let mut row = view().flex_row().gap(px(1.0));
            for c in 0..4 {
                let head = r == 0 || c == 0;
                row = row.child(view().w(px(13.0)).h(px(8.0)).bg(if head {
                    p.ink(18.0)
                } else {
                    p.ink(6.0)
                }));
            }
            m = m.child(row);
        }
        m
    };
    let card = view()
        .flex_1()
        .min_w(px(120.0))
        .gap(px(look::GAP_4))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS));
    // KokonutUI's picked card (Juanjose, 2026-12-18, Q1490 A).
    let card = look::controls::option_card(card, on)
        .child(mini)
        .child(bold(name.to_string()))
        .child(line(detail.to_string(), p.muted));
    if name == "Groups side by side" {
        card.test_id("measure-layout-groups")
    } else if offered && name == "X and Y" {
        let pick = a.xy_layout.clone();
        card.on_press(move || pick()).test_id("measure-layout-xy")
    } else if offered && name == "Time to an event" {
        let pick = a.survival_layout.clone();
        card.on_press(move || pick())
            .test_id("measure-layout-survival")
    } else if offered && name == "Counts" {
        let pick = a.counts_layout.clone();
        card.on_press(move || pick())
            .test_id("measure-layout-counts")
    } else if offered {
        let pick = a.two_way_layout.clone();
        card.on_press(move || pick())
            .test_id("measure-layout-two-way")
    } else {
        card.opacity(0.6).tip("Comes later.")
    }
}

pub(super) fn body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    let head = column()
        .gap(px(look::GAP_4))
        .child(title("New table"))
        .child(prose(
            "Type your numbers, or paste them from Excel. Pick the layout nearest to yours; Sandhill reads the table, says what it takes each column for, and asks what it cannot know.",
        ));
    let mut cards = view()
        .flex_row()
        .flex_wrap()
        .items_stretch()
        .gap(px(look::GAP_8))
        .max_w(px(800.0));
    // The layout picked so far: X and Y, or Two things varied, once
    // pressed; else Groups side by side.
    let picked = if d.facts.survival.is_some() {
        "Time to an event"
    } else if d.facts.counts.is_some() {
        "Counts"
    } else if d.facts.xy.is_some() {
        "X and Y"
    } else if d.facts.two_way.is_some() {
        "Two things varied"
    } else {
        "Groups side by side"
    };
    for (name, detail, offered) in LAYOUTS {
        cards = cards.child(layout_card(name, detail, offered, picked, a));
    }
    let results = column()
        .gap(px(look::GAP_8))
        .pt(px(look::GAP_6))
        .child(cards)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(look::GAP_8))
                .child(bold("Groups side by side"))
                .child(t("Name the groups in the top row. A row’s name (an experiment, a person) is optional.").text_color(p.muted)),
        )
        .child(grid_column(d, a, ui))
        .child(line(
            "Or add a file with Add Table…: .xlsx, .xls, .csv, .tsv or .txt. The file stays where it is.",
            p.muted,
        ));
    let notes = column()
        .gap(px(look::GAP_8))
        .child(note(
            "Which layout?",
            "Ask what differs between your samples. One thing (the treatment): Groups side by side. Two things (the treatment and the cell line): Two things varied. A number that goes up step by step (a dose, hours): X and Y. How long each person went until an event: Time to an event. How many fell in each box: Counts.",
        ))
        .child(note(
            "What one row is matters most",
            "A test counts separate samples: animals, people, or experiments done on different days. Three wells of one culture are one sample measured three times. Sandhill asks before it tests anything.",
        ))
        .child(note(
            "Coming from a Guide",
            "Compare groups in the RT-qPCR, Western blot and image Guides has Explore This Table: it opens here with its samples and groups already filled in.",
        ));
    beside_notes(d.beside, head, results, notes)
}
