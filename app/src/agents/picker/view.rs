//! Draws the model and effort popup (`super`) as drawn on
//! `docs/design/ui/model-picker-2/picker-page.html`: 420 wide on the
//! floating surface; the agents' tabs, the levels' names across the top,
//! the models' rows of dots in one well (the chosen one filled in its
//! family's colour with a white knob), Older models, and the account row
//! at the foot, whose accounts open in a menu of their own over the popup.
//!
//! Each row is made once (keyed by what it is), and its fill, knob and
//! dots follow what is chosen, so a pick moves them on the soft spring
//! (`motion::smoothly`): the old fill shrinks back, the new one grows.

use nsh_core::prelude::*;

use super::{
    AccountRow, Act, Ask, Key, Offer, Page, Ring, Row, account_line, account_rows, bar_heights,
    carried, page,
};
use crate::agents::{Agents, KINDS, Menu, composer, kind_of, turned_off};
use crate::icons::{agent as agent_mark, icon};
use crate::look::{self, motion, palette};
use crate::{settings, welcome, workbench::Workbench};

/// The popup's width (Juanjose, 2026-11-27: Codex's six levels' names
/// need it; it was 380).
pub(in crate::agents) const WIDTH: f32 = 420.0;
/// Its tallest, inside its edge and its 6 points of room: 440 in all.
const MAX_HEIGHT: f32 = 426.0;
/// The well's room around its dots.
const WELL_PAD: f32 = 4.0;
/// The accounts' menu's width.
const MENU_WIDTH: f32 = 260.0;

/// Sandhill's family colours, the file icons' (`docs/design/ui/icons/
/// build.py`: one chroma, made as a pair for light and dark and for
/// colour-blind eyes), in the order an agent's families take them.
const FAMILIES: [(u32, u32); 7] = [
    (0x8d671d, 0xd3aa64),
    (0x746aab, 0xaaa0e6),
    (0x37652d, 0xa8db9d),
    (0x06658e, 0x81cffc),
    (0xa75c56, 0xe3928b),
    (0x008171, 0x5fc6b3),
    (0x82456f, 0xf0abd9),
];
/// A model with no family.
const GREY: (u32, u32) = (0x525252, 0xa4a4a4);

fn family_colour(colour: Option<usize>) -> AdaptiveColor {
    let (light, dark) = colour.map_or(GREY, |i| FAMILIES[i % FAMILIES.len()]);
    look::both(light, dark)
}

/// The names' column, its 10 points before the well included: "Astra
/// 6.2" and "Sonnet 5.5" at the label size, growing with General's size.
fn names_w() -> f32 {
    (look::label() * 6.8).round() + 10.0
}

/// The well: what the names leave of the popup's inside (its edge, its 6
/// points of room and the rows' 6).
fn well_w() -> f32 {
    WIDTH - 2.0 - 4.0 * look::GAP_6 - names_w()
}

fn column_w(columns: usize) -> f32 {
    (well_w() - 2.0 * WELL_PAD) / columns.max(1) as f32
}

/// A column's dot, from the well's left edge.
fn dot_x(column: usize, columns: usize) -> f32 {
    WELL_PAD + column_w(columns) * (column as f32 + 0.5)
}

/// The fill's height (a picked tab's) and the knob's, a little larger.
fn fill_h() -> f32 {
    look::tab_h()
}
fn knob() -> f32 {
    look::tab_h() + 2.0
}

/// What the popup shows now, read tracked so what draws it follows.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::agents) struct Now {
    /// The agents' tabs, in order: kind and name.
    pub tabs: Vec<(String, String)>,
    pub page: Page,
    /// The fill has poured in as the popup opened.
    pub poured: bool,
}

/// The agents turned on, in the popup's order.
fn agents() -> Vec<(String, String)> {
    KINDS
        .iter()
        .filter(|k| !turned_off(k.kind))
        .map(|k| (k.kind.to_owned(), k.name.to_owned()))
        .collect()
}

/// `kind`'s page as `a` stands, Older models open or not.
fn page_of(a: &Agents, kind: &str, older_open: bool, pinned: Option<&str>) -> Page {
    let current = a.current();
    let chosen = a.provider();
    let options = a.options(current.as_ref());
    let name = kind_of(kind).map_or_else(|| kind.to_owned(), |k| k.name.to_owned());
    let models = a.available_models(kind, options.model.as_deref().filter(|_| kind == chosen));
    let offer = Offer {
        kind: kind.to_owned(),
        name,
        models,
    };
    page(&Ask {
        offer: &offer,
        chosen: (&chosen, options.model.as_deref(), options.effort.as_deref()),
        conversation: current.as_ref().map(|c| c.info.kind.as_str()),
        older_open,
        pinned,
    })
}

/// What the popup shows now, from the pane's state.
pub(in crate::agents) fn now(a: &Agents) -> Now {
    let state = a.picker.get();
    let tabs = agents();
    let chosen = a.provider();
    let shown = state
        .page
        .clone()
        .filter(|p| tabs.iter().any(|(k, _)| k == p))
        .unwrap_or_else(|| chosen.clone());
    let page = page_of(
        a,
        &shown,
        state.older.contains(&shown),
        state.pinned.as_deref(),
    );
    Now {
        tabs,
        page,
        poured: state.poured,
    }
}

/// The account row ("Codex account" and the account's name), on every
/// agent's page that has accounts (Juanjose, 2026-11-27: "every").
fn account_now(wb: &Workbench, page: &Page) -> Option<(String, String)> {
    let (name, rows) = accounts_of(wb, &page.kind);
    account_line(&name, &rows)
}

/// A row of `kind`'s, Older models open, with the level a pick by its name
/// takes (for the checks).
pub(in crate::agents) fn row_of(a: &Agents, kind: &str, id: &str) -> Option<(Row, Option<String>)> {
    let page = page_of(a, kind, true, None);
    let row = page.row(&Some(id.to_owned()))?.clone();
    let level = carried(&row, page.effort.as_deref());
    Some((row, level))
}

/// The popup's contents, made once as it opens.
pub(in crate::agents) fn popup(wb: &Workbench) -> AnyElement {
    let a = wb.agents.clone();
    let shown = {
        let a = a.clone();
        computed(move || now(&a))
    };
    // The dot under the pointer: its model and column.
    let pointed: Signal<Option<(Option<String>, usize)>> = signal(None);
    let body_wb = wb.clone();
    let picker = a.picker;
    view()
        .relative()
        .max_h(px(MAX_HEIGHT))
        // Room for the accounts' menu over it, so a press on it is inside.
        .min_h(move || {
            px(if picker.with(|s| s.accounts) {
                200.0
            } else {
                0.0
            })
        })
        .gap(px(look::GAP_6))
        .test_id("model-picker")
        .child(tabs(wb, shown))
        .child(dynamic(move || {
            shown.with(|n| n.page.note.clone()).map(|w| note(&w))
        }))
        .child(dynamic(move || {
            let columns = shown.with(|n| n.page.columns.clone());
            (!columns.is_empty()).then(|| heads(columns, a.picker, pointed))
        }))
        .child(
            // As tall as its rows, scrolling once the popup is at its
            // tallest.
            scroll()
                .flex_shrink(1.0)
                .min_h(px(0.0))
                .test_id("model-picker-models")
                .child(dynamic(move || {
                    // The page's rows are made again only when the page or
                    // its listing changes.
                    let key = shown.with(|n| (n.page.kind.clone(), n.page.columns.clone()));
                    Some(body(&body_wb, shown, pointed, key.0))
                })),
        )
        .child(account_foot(wb, shown))
        .child(accounts_menu(wb, shown))
        .into_element()
}

/// A sentence under the tabs: why the page's models can't be picked here,
/// or that its agent chooses its own.
fn note(words: &str) -> View {
    let p = palette();
    view()
        .px(px(look::GAP_6))
        .test_id("model-picker-note")
        .child(
            text(words.to_owned())
                .text_size(move || px(look::small()))
                .text_color(p.muted),
        )
}

/// The agents' tabs: a track with the picked one raised, the pill sliding
/// to the next on the soft spring. When their names don't all fit, the
/// tabs not shown name only their marks (their names on hover).
fn tabs(wb: &Workbench, shown: Memo<Now>) -> View {
    // One ref per agent, kept by this lasting scope, so the pill outside
    // the rebuilt tabs finds the picked one (refs made anew at each
    // rebuild left it following none, so it never showed).
    let owner = Owner::current();
    let refs: std::rc::Rc<std::cell::RefCell<std::collections::HashMap<String, ElementRef>>> =
        Default::default();
    let ref_of = move |kind: &str| -> ElementRef {
        *refs
            .borrow_mut()
            .entry(kind.to_string())
            .or_insert_with(|| owner.run(element_ref))
    };
    let pill_ref = ref_of.clone();
    let wb = wb.clone();
    // Where each tab is, for the dark pill's copy of their words (Q1496 B).
    let spots: look::TabSpots<String> = look::TabSpots::new();
    look::capsule(look::tab_track())
        .relative()
        .self_start()
        .test_id("model-picker-tabs")
        .child(look::tab_pill(
            move || Some(pill_ref(&shown.with(|n| n.page.kind.clone()))),
            || 2.0,
        ))
        .child(dynamic(move || {
            let (tabs, page) = shown.with(|n| (n.tabs.clone(), n.page.kind.clone()));
            let on_tabs = wb.agents.picker.with(|s| s.ring == Some(Ring::Tabs));
            let room = WIDTH - 16.0;
            let need: f32 = tabs
                .iter()
                .map(|(_, name)| {
                    name.chars().count() as f32 * look::label() * 0.56
                        + 2.0 * look::TAB_PAD
                        + look::icon_small()
                        + look::icon_gap()
                        + 2.0
                })
                .sum();
            let named_all = need <= room;
            let mut row = view().relative().flex_row().items_center().gap(px(2.0));
            // The tabs' words again in the dark pill's colours, over them.
            let copies = tabs.clone();
            let words = spots.words(
                move || copies.iter().map(|(kind, _)| kind.clone()).collect(),
                {
                    let (copies, page) = (tabs.clone(), page.clone());
                    move |kind: &String| {
                        let name = copies
                            .iter()
                            .find(|(k, _)| k == kind)
                            .map(|(_, n)| n.clone())
                            .unwrap_or_default();
                        let mark =
                            agent_mark(kind, look::icon_small, look::on_pill()).into_element();
                        if named_all || *kind == page {
                            look::pill_tab_copy(&name, Some(mark), None)
                        } else {
                            view()
                                .flex_row()
                                .items_center()
                                .h(px(look::tab_h()))
                                .px(px(look::GAP_6))
                                .child(mark)
                        }
                    }
                },
                {
                    let page = page.clone();
                    move || Some(page.clone())
                },
            );
            for (kind, name) in tabs {
                let picked = kind == page;
                let r = ref_of(&kind);
                let p = palette();
                // Grey, picked too: the dark pill's copy lies over it.
                let mark = agent_mark(&kind, look::icon_small, p.muted).into_element();
                let mut tab = if named_all || picked {
                    look::pill_tab_with_icon(&name, picked, Some(mark))
                } else {
                    view()
                        .flex_row()
                        .items_center()
                        .h(px(look::tab_h()))
                        .px(px(look::GAP_6))
                        .rounded_full()
                        .tooltip(look::tip(&name))
                        .child(mark)
                };
                let wb = wb.clone();
                let go = kind.clone();
                tab = tab
                    .element_ref(&r)
                    .role(AccessibilityRole::Tab)
                    .label(name.clone())
                    .accessibility_state(AccessibilityState {
                        selected: picked,
                        ..Default::default()
                    })
                    .test_id(&format!("model-picker-tab-{kind}"))
                    .on_press(move || wb.agents.show_page(&wb, go.clone()));
                if picked && on_tabs {
                    tab = ringed(tab).rounded_full();
                }
                row = row.child(spots.mark(kind.clone(), tab));
            }
            Some(row.child(words))
        }))
}

/// The keyboard's ring, inside the edge, on the hover's wash: the focus
/// ring's grey (Juanjose, 2026-12-18, Q1495 A).
fn ringed(v: View) -> View {
    let p = palette();
    v.bg(p.ink(look::MENU_TINT))
        .outline(px(1.0))
        .outline_color(look::focus_ring_color())
        .outline_offset(px(-1.0))
}

/// The levels' names across the top, each over its column's dots; the one
/// the pointer or the keyboard is on in the text colour.
fn heads(
    columns: Vec<String>,
    picker: Signal<super::State>,
    pointed: Signal<Option<(Option<String>, usize)>>,
) -> View {
    let p = palette();
    let n = columns.len();
    let lit = move |i: usize| {
        let ring = picker.with(|s| match &s.ring {
            Some(Ring::Dot { column, .. }) => Some(*column),
            _ => None,
        });
        ring.or_else(|| pointed.with(|at| at.as_ref().map(|(_, c)| *c))) == Some(i)
    };
    let wide = column_w(n) * 1.4;
    let mut well = view()
        .relative()
        .w(px(well_w()))
        .h(move || px(look::small() + 4.0))
        .flex_none();
    for (i, level) in columns.into_iter().enumerate() {
        well = well.child(
            view()
                .absolute()
                .top(px(0.0))
                .left(px(dot_x(i, n) - wide / 2.0))
                .w(px(wide))
                .flex_row()
                .justify_center()
                .test_id("model-picker-level")
                .child(
                    text(composer::effort_name(&level))
                        .text_size(move || px(look::small()))
                        .text_color(move || if lit(i) { p.text } else { p.muted })
                        .number_of_lines(1),
                ),
        );
    }
    view()
        .flex_row()
        .px(px(look::GAP_6))
        .child(view().w(move || px(names_w())).flex_none())
        .child(well)
}

/// The page's rows: the newest models in one well, then Older models and
/// the older ones that show, in a well of their own under it.
fn body(
    wb: &Workbench,
    shown: Memo<Now>,
    pointed: Signal<Option<(Option<String>, usize)>>,
    kind: String,
) -> View {
    let (newest_wb, older_wb, row_wb) = (wb.clone(), wb.clone(), wb.clone());
    let picker = wb.agents.picker;
    let pour_kind = kind.clone();
    view()
        .gap(px(look::GAP_6))
        .on_layout(move |_: &Bounds<Points>| {
            // The chosen fill pours in from its left end as the popup opens.
            if !picker.with_untracked(|s| s.poured) && !pour_kind.is_empty() {
                motion::smoothly();
                picker.update(|s| s.poured = true);
            }
        })
        .child(grid(&newest_wb, shown, pointed, false))
        .child(dynamic(move || {
            let (count, open) = shown.with(|n| (n.page.older_count, n.page.older_open));
            (count > 0).then(|| older_row(&row_wb, count, open))
        }))
        .child(grid(&older_wb, shown, pointed, true))
}

/// What a row is made from; a change of it makes the row again.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Made {
    kind: String,
    id: Option<String>,
    name: String,
    levels: Vec<String>,
    columns: Vec<String>,
    colour: Option<usize>,
    usable: bool,
    gone: bool,
}

fn made(page: &Page, row: &Row) -> Made {
    Made {
        kind: row.kind.clone(),
        id: row.id.clone(),
        name: row.name.clone(),
        levels: row.levels.clone(),
        columns: page.columns.clone(),
        colour: row.colour,
        usable: row.usable,
        gone: row.gone,
    }
}

/// One well: the names on the left, the dots in the well.
fn grid(
    wb: &Workbench,
    shown: Memo<Now>,
    pointed: Signal<Option<(Option<String>, usize)>>,
    older: bool,
) -> View {
    let rows = move || {
        shown.with(|n| {
            let list = if older { &n.page.older } else { &n.page.newest };
            list.iter().map(|r| made(&n.page, r)).collect::<Vec<_>>()
        })
    };
    let (names_wb, dots_wb) = (wb.clone(), wb.clone());
    let p = palette();
    view()
        .flex_row()
        .px(px(look::GAP_6))
        .test_id(if older {
            "model-picker-older-models"
        } else {
            "model-picker-newest"
        })
        .style_when(move || rows().is_empty(), |s| s.hidden())
        .child(
            view()
                .w(move || px(names_w()))
                .flex_none()
                .py(px(2.0))
                .child(each(
                    rows,
                    |m: &Made| m.clone(),
                    move |m, _| name_cell(&names_wb, shown, pointed, m.get_untracked()),
                )),
        )
        .child(
            view()
                .w(px(well_w()))
                .flex_none()
                .py(px(2.0))
                .rounded(px(look::RADIUS))
                .bg(p.cap_bg)
                .child(each(
                    rows,
                    |m: &Made| m.clone(),
                    move |m, _| track(&dots_wb, shown, pointed, m.get_untracked()),
                )),
        )
}

/// The row as it is now.
fn live(shown: Memo<Now>, id: &Option<String>) -> Option<Row> {
    shown.with(|n| n.page.row(id).cloned())
}

/// A model's name: in its family's colour when it is chosen; a click picks
/// it at the level chosen now, or its own; the pointer on it lights the dot
/// it would pick.
fn name_cell(
    wb: &Workbench,
    shown: Memo<Now>,
    pointed: Signal<Option<(Option<String>, usize)>>,
    m: Made,
) -> View {
    let p = palette();
    let colour = family_colour(m.colour);
    let id = m.id.clone();
    let chosen = {
        let id = id.clone();
        move || live(shown, &id).is_some_and(|r| r.chosen)
    };
    let usable = m.usable;
    let mut cell = view()
        .flex_row()
        .items_center()
        .h(move || px(look::row()))
        .pr(px(10.0))
        .role(AccessibilityRole::Menuitem)
        .label(m.name.clone())
        .test_id("agent-model-option")
        .child(
            text(m.name.clone())
                .text_size(move || px(look::label()))
                .text_color(move || {
                    if chosen() {
                        colour
                    } else if usable {
                        p.text
                    } else {
                        p.faint
                    }
                })
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .min_w(px(0.0)),
        );
    if usable {
        let (wb, enter_id, leave_id) = (wb.clone(), id.clone(), id.clone());
        let columns = m.columns.clone();
        cell = cell
            .on_mouse_enter(move |_: &MouseEvent| {
                let Some(row) = live(shown, &enter_id) else {
                    return;
                };
                let effort = shown.with_untracked(|n| n.page.effort.clone());
                let at = carried(&row, effort.as_deref())
                    .and_then(|l| columns.iter().position(|c| *c == l));
                if let Some(at) = at.filter(|_| !row.chosen) {
                    pointed.set(Some((enter_id.clone(), at)));
                }
            })
            .on_mouse_leave(move |_: &MouseEvent| {
                if pointed.with_untracked(|at| at.as_ref().is_some_and(|(i, _)| *i == leave_id)) {
                    pointed.set(None);
                }
            })
            .on_press(move || {
                let Some(row) = live(shown, &id) else { return };
                let effort = shown.with_untracked(|n| n.page.effort.clone());
                let level = carried(&row, effort.as_deref());
                wb.agents.pick(&wb, &row, level, false);
            });
    } else {
        cell = cell.disabled(true);
    }
    cell
}

/// A model's dots in the well: one in each column of a level it has; the
/// chosen one filled from the left to its level with a white knob there.
/// A click on a dot picks the model at that level, the popup staying open;
/// dragging along the row picks where the pointer is. A model with no
/// levels says so.
fn track(
    wb: &Workbench,
    shown: Memo<Now>,
    pointed: Signal<Option<(Option<String>, usize)>>,
    m: Made,
) -> View {
    let p = palette();
    let picker = wb.agents.picker;
    let id = m.id.clone();
    let n = m.columns.len();
    if m.levels.is_empty() {
        let words = if m.gone {
            "Not offered now".to_owned()
        } else {
            let name = kind_of(&m.kind).map_or_else(|| m.kind.clone(), |k| k.name.to_owned());
            format!("{name} sets its own effort.")
        };
        let ring_id = id.clone();
        let mut own = view()
            .flex_row()
            .items_center()
            .h(move || px(look::row()))
            .px(px(12.0))
            .rounded_full()
            .test_id("model-picker-own-effort")
            .style_when(
                move || picker.with(|s| s.ring == Some(Ring::Row(ring_id.clone()))),
                |s| {
                    s.outline(px(1.0))
                        .outline_color(look::focus_ring_color())
                        .outline_offset(px(-1.0))
                },
            )
            .child(
                text(words)
                    .text_size(move || px(look::small()))
                    .text_color(if m.usable { p.muted } else { p.faint })
                    .number_of_lines(1),
            );
        if m.usable {
            let wb = wb.clone();
            own = own.on_press(move || {
                if let Some(row) = live(shown, &id) {
                    wb.agents.pick(&wb, &row, None, false);
                }
            });
        }
        return own;
    }
    let colour = family_colour(m.colour);
    let level = {
        let id = id.clone();
        move || {
            let poured = shown.with(|n| n.poured);
            live(shown, &id).and_then(|r| r.level).filter(|_| poured)
        }
    };
    let chosen = {
        let id = id.clone();
        move || live(shown, &id).is_some_and(|r| r.chosen)
    };
    // The dots the fill passes over: white on its darker light colours,
    // black on its paler dark ones.
    let ondot = look::both_a(0xffffff, 0.6, 0x0a0a0a, 0.34);
    let (fill_level, knob_level) = (level.clone(), level.clone());
    let mut t =
        view()
            .relative()
            .h(move || px(look::row()))
            .w(px(well_w()))
            .test_id("model-picker-track")
            .child(
                view()
                    .absolute()
                    .left(px(WELL_PAD))
                    .top(move || px((look::row() - fill_h()) / 2.0))
                    .h(move || px(fill_h()))
                    .w(move || {
                        px(fill_level().map_or(0.0, |c| dot_x(c, n) + fill_h() / 2.0 - WELL_PAD))
                    })
                    .rounded_full()
                    .bg(colour)
                    .test_id("model-picker-fill"),
            );
    for (c, column) in m.columns.iter().enumerate() {
        if !m.levels.contains(column) {
            continue;
        }
        let cw = column_w(n);
        let (lit_id, ring_id, in_level) = (id.clone(), id.clone(), level.clone());
        let lit = move || {
            pointed.with(|at| at.as_ref() == Some(&(lit_id.clone(), c)))
                || picker.with(|s| {
                    s.ring
                        == Some(Ring::Dot {
                            id: lit_id.clone(),
                            column: c,
                        })
                })
        };
        let ring = move || {
            picker.with(|s| {
                s.ring
                    == Some(Ring::Dot {
                        id: ring_id.clone(),
                        column: c,
                    })
            })
        };
        let inside = move || in_level().is_some_and(|l| c <= l);
        let size = {
            let lit = lit.clone();
            move || if lit() { 7.0 } else { 4.0 }
        };
        let dot_bg = {
            let (lit, inside) = (lit.clone(), inside.clone());
            move || match (lit(), inside()) {
                (true, true) => look::both(0xffffff, 0xffffff),
                (true, false) => colour,
                (false, true) => ondot,
                (false, false) => p.faint,
            }
        };
        let (enter_id, leave_id, press_id) = (id.clone(), id.clone(), id.clone());
        let level_name = column.clone();
        let wb = wb.clone();
        let name = format!("{} {}", m.name, composer::effort_name(column));
        let s2 = size.clone();
        let mut cell = view()
            .absolute()
            .top(px(0.0))
            .bottom(px(0.0))
            .left(px(WELL_PAD + cw * c as f32))
            .w(px(cw))
            .role(AccessibilityRole::Menuitem)
            .label(name)
            .test_id("model-picker-dot")
            .child(
                view()
                    .absolute()
                    .left(px(cw / 2.0 - 8.5))
                    .top(move || px(look::row() / 2.0 - 8.5))
                    .size(px(17.0))
                    .rounded_full()
                    .outline(px(1.5))
                    .outline_color(look::focus_ring_color())
                    // Faded rather than hidden: a hidden view's outline
                    // still drew as a speck at the cell's corner.
                    .opacity(move || if ring() { 1.0_f32 } else { 0.0 }),
            )
            .child(
                view()
                    .absolute()
                    .left(move || px(cw / 2.0 - size() / 2.0))
                    .top(move || px(look::row() / 2.0 - s2() / 2.0))
                    .size(move || px(if lit() { 7.0 } else { 4.0 }))
                    .rounded_full()
                    .bg(dot_bg),
            );
        if m.usable {
            let columns = m.columns.clone();
            let drag_wb = wb.clone();
            let drag_id = id.clone();
            cell = cell
                .on_mouse_enter(move |_: &MouseEvent| pointed.set(Some((enter_id.clone(), c))))
                .on_mouse_leave(move |_: &MouseEvent| {
                    if pointed.with_untracked(|at| *at == Some((leave_id.clone(), c))) {
                        pointed.set(None);
                    }
                })
                .on_mouse_move(move |e: &MouseEvent| {
                    // Dragging along the row: the level follows the pointer.
                    if e.pressed_button.is_none() {
                        return;
                    }
                    let x = WELL_PAD + cw * c as f32 + e.position.x.0;
                    let Some(row) = live(shown, &drag_id) else {
                        return;
                    };
                    let at = (0..columns.len())
                        .filter(|i| row.has(&columns, *i))
                        .min_by(|a, b| {
                            (dot_x(*a, columns.len()) - x)
                                .abs()
                                .total_cmp(&(dot_x(*b, columns.len()) - x).abs())
                        });
                    if let Some(at) = at.filter(|at| Some(*at) != row.level || !row.chosen) {
                        drag_wb
                            .agents
                            .pick(&drag_wb, &row, columns.get(at).cloned(), false);
                    }
                })
                .on_press(move || {
                    if let Some(row) = live(shown, &press_id) {
                        wb.agents.pick(&wb, &row, Some(level_name.clone()), false);
                    }
                });
        }
        t = t.child(cell);
    }
    let first = dot_x(0, n);
    let shown_level = knob_level.clone();
    t.child(look::raise(
        view()
            .absolute()
            .top(move || px((look::row() - knob()) / 2.0))
            .left(move || px(knob_level().map_or(first, |c| dot_x(c, n)) - knob() / 2.0))
            .size(move || px(knob()))
            .rounded_full()
            .bg(look::both(0xffffff, 0xffffff))
            .opacity(move || {
                if chosen() && shown_level().is_some() {
                    1.0_f32
                } else {
                    0.0
                }
            })
            .test_id("model-picker-knob"),
    ))
}

/// "Older models · 6" and a chevron, turned up while they are open.
fn older_row(wb: &Workbench, count: usize, open: bool) -> View {
    let p = palette();
    let picker = wb.agents.picker;
    let a = wb.agents.clone();
    view()
        .flex_row()
        .items_center()
        .min_h(move || px(look::menu_row_h()))
        .mx(px(look::GAP_6))
        .px(px(0.0))
        .gap(move || px(look::icon_gap()))
        .rounded(px(look::CONTROL_RADIUS))
        .role(AccessibilityRole::Button)
        .label(format!("Older models · {count}"))
        .test_id("model-picker-older")
        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
        .style_when(
            move || picker.with(|s| s.ring == Some(Ring::Older)),
            |s| {
                let p = palette();
                s.bg(p.ink(look::MENU_TINT))
                    .outline(px(1.0))
                    .outline_color(look::focus_ring_color())
                    .outline_offset(px(-1.0))
            },
        )
        .on_press(move || a.toggle_older())
        .child(
            text("Older models")
                .text_size(move || px(look::label()))
                .text_color(p.muted),
        )
        .child(
            text(format!("· {count}"))
                .text_size(move || px(look::label()))
                .text_color(p.faint),
        )
        .child(look::turned_at(
            "model-picker-older",
            open,
            2.0,
            icon("chevron.down", look::icon_small, p.muted),
        ))
}

/// `kind`'s accounts as the popup shows them, and its name.
fn accounts_of(wb: &Workbench, kind: &str) -> (String, Vec<AccountRow>) {
    let a = &wb.agents;
    let current = a.current();
    let options = a.options(current.as_ref());
    let for_new_chats = settings::agent_account(&wb.host, kind).unwrap_or_else(|| kind.to_owned());
    // The agent in use: a conversation is on the account it started with
    // (its agent's own login when it names none), a new one on the account
    // picked, else the one for new chats. Another agent: the account it
    // uses next, for new conversations.
    let in_use = kind == a.provider();
    let used = match (in_use, &options.account, &current) {
        (false, _, _) => for_new_chats.clone(),
        (true, Some(account), _) => account.clone(),
        (true, None, Some(_)) => kind.to_owned(),
        (true, None, None) => for_new_chats.clone(),
    };
    let name = kind_of(kind).map_or_else(|| kind.to_owned(), |k| k.name.to_owned());
    let rows = a
        .accounts
        .with(|all| account_rows(all, kind, &used, &for_new_chats));
    (name, rows)
}

/// The account row at the foot: "Codex account", the account's name and
/// ›, opening the accounts' menu over the popup.
fn account_foot(wb: &Workbench, shown: Memo<Now>) -> View {
    let picker = wb.agents.picker;
    let wb = wb.clone();
    view().child(dynamic(move || {
        // Read again as the accounts' menu closes, with what was chosen.
        picker.with(|s| s.accounts);
        let (words, account) = shown.with(|n| account_now(&wb, &n.page))?;
        let p = palette();
        Some(
            view()
                .gap(px(look::GAP_6))
                .child(
                    view()
                        .h(px(look::HAIRLINE))
                        .mx(px(look::GAP_6))
                        .flex_none()
                        .bg(p.line),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .min_h(move || px(look::menu_row_h()))
                        .px(px(look::GAP_6))
                        .gap(move || px(look::icon_gap()))
                        .rounded(px(look::CONTROL_RADIUS))
                        .role(AccessibilityRole::Button)
                        .label(format!("{words}: {account}"))
                        .test_id("agent-account")
                        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
                        .style_when(
                            move || picker.with(|s| s.ring == Some(Ring::Account)),
                            |s| {
                                let p = palette();
                                s.bg(p.ink(look::MENU_TINT))
                                    .outline(px(1.0))
                                    .outline_color(look::focus_ring_color())
                                    .outline_offset(px(-1.0))
                            },
                        )
                        .on_press(move || picker.update(|s| s.accounts = !s.accounts))
                        .child(
                            text(words)
                                .text_size(move || px(look::label()))
                                .text_color(p.muted)
                                .number_of_lines(1)
                                .text_overflow(nsh_core::EllipsizeMode::Tail)
                                .flex_1()
                                .min_w(px(0.0)),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(look::GAP_4))
                                .flex_none()
                                .child(
                                    text(account)
                                        .text_size(move || px(look::label()))
                                        .text_color(p.text)
                                        .number_of_lines(1),
                                )
                                .child(icon("chevron.right", look::icon_small, p.muted)),
                        ),
                ),
        )
    }))
}

/// A faint word at a row's end: "Default for new chats", "Sign in on
/// Agents".
fn tag(words: &str) -> Text {
    let p = palette();
    text(words.to_owned())
        .text_size(move || px(look::small()))
        .text_color(p.faint)
        .number_of_lines(1)
        .flex_none()
}

/// The check before the account used, in the text colour, or its room.
fn lead(chosen: bool) -> View {
    let p = palette();
    view()
        .w(move || px(look::icon()))
        .flex_none()
        .items_center()
        .child(chosen.then(|| icon("check", look::icon, p.text).test_id("agent-account-check")))
}

/// The accounts' menu, a popup of its own over the model popup above its
/// account row (Juanjose, 2026-11-27): each account (the one used checked,
/// the one for new chats named so, one signed out faint), what switching
/// does inside a conversation, and Manage Accounts…. Choosing an account
/// closes only this menu.
fn accounts_menu(wb: &Workbench, shown: Memo<Now>) -> View {
    let picker = wb.agents.picker;
    let wb = wb.clone();
    look::popup_surface()
        .absolute()
        .right(px(0.0))
        .bottom(px(look::menu_row_h() + look::GAP_4))
        .w(px(MENU_WIDTH))
        .p(px(look::GAP_6))
        .test_id("model-picker-accounts")
        .style_when(move || !picker.with(|s| s.accounts), |s| s.hidden())
        .child(dynamic(move || {
            if !wb.agents.picker.with(|s| s.accounts) {
                return None;
            }
            let a = &wb.agents;
            let kind = shown.with_untracked(|n| n.page.kind.clone());
            let (_, rows) = accounts_of(&wb, &kind);
            let in_use = kind == a.provider();
            let in_conversation = in_use && a.current().is_some();
            let p = palette();
            let mut menu = view().gap(px(look::GAP_2));
            for row in rows {
                menu = menu.child(account_option(&wb, row, &kind, in_use, in_conversation));
            }
            if in_conversation {
                menu = menu.child(
                    view().px(px(look::GAP_6)).child(
                        text("Switching keeps this conversation: it resumes on the other account.")
                            .text_size(move || px(look::small()))
                            .text_color(p.muted),
                    ),
                );
            }
            let manage = wb.agents.menu;
            // Agents on this window's device.
            let host = wb.host.clone();
            Some(
                menu.child(look::menu_separator()).child(
                    view()
                        .flex_row()
                        .items_center()
                        .min_h(move || px(look::menu_row_h()))
                        .px(px(look::GAP_6))
                        .gap(move || px(look::icon_gap()))
                        .rounded(px(look::CONTROL_RADIUS))
                        .role(AccessibilityRole::Menuitem)
                        .label("Manage Accounts…")
                        .test_id("agent-manage-accounts")
                        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
                        .on_press(move || {
                            manage.set(None);
                            welcome::show_page_on(welcome::Page::Accounts, &host);
                        })
                        .child(lead(false))
                        .child(
                            text("Manage Accounts…")
                                .text_size(move || px(look::label()))
                                .text_color(p.text),
                        ),
                ),
            )
        }))
}

/// An account's row: choosing one switches the conversation (it resumes on
/// that account) or sets the new conversation's, or, for an agent not in
/// use, the account it uses next; it closes the menu. One signed out is
/// faint and says where to sign in.
fn account_option(
    wb: &Workbench,
    row: AccountRow,
    kind: &str,
    in_use: bool,
    in_conversation: bool,
) -> View {
    let p = palette();
    let colour = if row.usable { p.text } else { p.faint };
    let mut option = view()
        .flex_row()
        .items_center()
        .min_h(move || px(look::menu_row_h()))
        .px(px(look::GAP_6))
        .gap(move || px(look::icon_gap()))
        .rounded(px(look::CONTROL_RADIUS))
        .role(AccessibilityRole::Menuitem)
        .label(row.account.name.clone())
        .accessibility_state(AccessibilityState {
            selected: row.chosen,
            ..Default::default()
        })
        .test_id("agent-account-option")
        .child(lead(row.chosen))
        .child(
            text(row.account.name.clone())
                .text_size(move || px(look::label()))
                .text_color(colour)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .flex_1()
                .min_w(px(0.0)),
        );
    if !row.usable {
        return option.disabled(true).child(tag("Sign in on Agents"));
    }
    if row.for_new_chats {
        option = option.child(tag("Default for new chats"));
    }
    let wb = wb.clone();
    let kind = kind.to_owned();
    option
        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
        .on_press(move || {
            let a = &wb.agents;
            if !row.chosen {
                if !in_use {
                    // Another agent: the account it uses next, for new
                    // conversations; never the conversation open (Juanjose,
                    // 2026-11-27). Its own login is no setting at all.
                    let id = (!row.account.default).then_some(row.account.id.as_str());
                    if let Err(err) = settings::set_agent_account(&wb.host, &kind, id) {
                        a.problem.set(Some(err));
                    }
                } else if in_conversation {
                    a.switch_account(&wb, row.account.clone());
                } else {
                    a.new_options
                        .update(|options| options.account = Some(row.account.id.clone()));
                }
            }
            a.picker.update(|s| s.accounts = false);
        })
}

/// Rising bars, those up to `level` lit in `lit`'s colour and the rest
/// faint: the model pill's level where its words don't fit.
pub(in crate::agents) fn bars(
    level: impl Fn() -> usize + Clone + 'static,
    levels: usize,
    lit: impl Fn() -> AdaptiveColor + Clone + 'static,
) -> View {
    let p = palette();
    bar_heights(levels).into_iter().enumerate().fold(
        view()
            .flex_row()
            .items_end()
            .gap(px(look::GAP_2))
            .h(px(11.0))
            .flex_none()
            .test_id("agent-effort-ticks"),
        |bars, (i, height)| {
            let (lit, level) = (lit.clone(), level.clone());
            bars.child(
                view()
                    .w(px(3.0))
                    .h(px(height))
                    .rounded(px(1.0))
                    .bg(move || if i <= level() { lit() } else { p.faint }),
            )
        },
    )
}

impl Agents {
    /// Opens the model popup on the chosen model's agent: every agent's
    /// models asked for, Older models folded (an older chosen model keeps
    /// its row), the accounts' menu shut, and the keys sent to it from the
    /// message box, which keeps the caret. From "/model" the keyboard
    /// starts on the chosen model.
    pub(in crate::agents) fn open_models(&self, wb: &Workbench, from_keys: bool) {
        for (kind, _) in agents() {
            self.load_models(wb, &kind);
        }
        let kind = self.provider();
        let options = self.options(self.current().as_ref());
        let models = self.available_models(&kind, options.model.as_deref());
        let chosen = super::super::view::selected_model(&models, options.model.as_deref());
        let newest = super::newest(&models.models);
        let pinned = models
            .models
            .iter()
            .position(|m| m.id == chosen.id)
            .filter(|i| !newest[*i])
            .and(chosen.id.clone());
        self.picker.set(super::State {
            pinned,
            ..Default::default()
        });
        if from_keys {
            let now = now(self);
            let tabs: Vec<String> = now.tabs.iter().map(|(k, _)| k.clone()).collect();
            let account = account_now(wb, &now.page).is_some();
            let (ring, _) = super::press(None, Key::Down, &now.page, &tabs, account);
            self.picker.update(|s| s.ring = ring);
        }
        if self.menu.get_untracked() != Some(Menu::Models) {
            self.menu.set(Some(Menu::Models));
        }
        if let Some(api) = self
            .composer
            .api::<nsh_base::rich_editor::view::RichEditorApi>()
        {
            api.focus();
        }
    }

    /// Shows `kind`'s page, its models asked for.
    pub(in crate::agents) fn show_page(&self, wb: &Workbench, kind: String) {
        self.load_models(wb, &kind);
        self.picker.update(|s| {
            s.page = Some(kind);
            s.accounts = false;
            if !matches!(s.ring, None | Some(Ring::Tabs)) {
                s.ring = None;
            }
        });
    }

    /// Opens or folds the page's Older models, the popup growing smoothly.
    pub(in crate::agents) fn toggle_older(&self) {
        let kind = now(self).page.kind;
        motion::smoothly();
        self.picker.update(|s| {
            if let Some(i) = s.older.iter().position(|k| *k == kind) {
                s.older.remove(i);
            } else {
                s.older.push(kind);
            }
        });
    }

    /// Picks `row` at `level` (`None`: it has none): the fill moves there on
    /// the soft spring and the pill changes; the popup stays open unless
    /// `close` (Return's pick). Another agent's model starts a new
    /// conversation with it.
    pub(in crate::agents) fn pick(
        &self,
        wb: &Workbench,
        row: &Row,
        level: Option<String>,
        close: bool,
    ) {
        if !row.usable || turned_off(&row.kind) {
            return;
        }
        let current = self.current();
        let kind = self.provider();
        let options = self.options(current.as_ref());
        let model = row.id.clone();
        let effort = level;
        let same = kind == row.kind && options.model == model && options.effort == effort;
        if !same {
            motion::smoothly();
            if current.is_none() && kind != row.kind {
                self.kind.set(row.kind.clone());
                self.new_options.set(super::super::fresh_options());
            }
            let mut command = serde_json::json!({ "model": model, "effort": effort });
            if model.is_none() {
                command = serde_json::json!({ "effort": effort });
            }
            self.set_choice(
                wb,
                current,
                |options| {
                    options.model = model.clone();
                    options.effort = effort.clone();
                },
                command,
            );
        }
        if close {
            self.menu.set(None);
        }
    }

    /// A key pressed while the popup is open (`super::press`); with the
    /// accounts' menu open, Escape closes that menu only.
    pub(in crate::agents) fn picker_key(&self, wb: &Workbench, key: Key) {
        if self.picker.with_untracked(|s| s.accounts) {
            if key == Key::Escape {
                self.picker.update(|s| s.accounts = false);
            }
            return;
        }
        let now = now(self);
        let tabs: Vec<String> = now.tabs.iter().map(|(k, _)| k.clone()).collect();
        let account = account_now(wb, &now.page).is_some();
        let ring = self.picker.with_untracked(|s| s.ring.clone());
        let (ring, act) = super::press(ring.as_ref(), key, &now.page, &tabs, account);
        self.picker.update(|s| s.ring = ring);
        match act {
            Act::Pick { row, level, close } => self.pick(wb, &row, level, close),
            Act::Page(kind) => self.show_page(wb, kind),
            Act::Older => self.toggle_older(),
            Act::Accounts => self.picker.update(|s| s.accounts = true),
            Act::Close => self.menu.set(None),
            Act::Nothing => {}
        }
    }
}
