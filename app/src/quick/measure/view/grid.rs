//! The grid a table is typed or pasted into (`p1-typing`, `p1-paste`): on
//! nsh's DataTable, so only the cells in view are made. A text box always
//! waits in the picked cell, empty and out of the way, so typing replaces
//! the cell's value at once, as in Excel (Q1087); a double-click opens the
//! cell's text in it to change part of it. While the box has the keyboard
//! the table's own keys are off (`When::NotEditing`), so Sandhill binds
//! Return (keep, go down: Q1100), Tab, the arrows, Escape, ⌘V (the paste
//! reader, from the picked cell) and ⌘Z (Sandhill's undo list, a whole
//! paste at once) itself, while the keyboard is in the grid.

use std::rc::Rc;
use std::time::Duration;

use nsh_base::{
    DataTable, DataTableAlign, DataTableCell, DataTableColumn, DataTableColumnPress,
    DataTableContextMenu, DataTableHeaderCell, DataTablePress, DataTableRows, data_table,
};
use nsh_core::element::after_render;
use nsh_core::keymap::{OverFocused, When};
use nsh_core::prelude::*;
use sandhill_proto::{MeasureFacts, OneRowIs};

use super::super::MeasureUi;
use super::super::grid::{Grid, Pos};
use super::super::spec::{Used, left_out};
use super::Actions;
use crate::icons::icon;
use crate::look;
use crate::quick::guided::view::t;
use crate::quick::view::{gp, small_button};
use crate::welcome::widgets::Kind;

/// The columns' widths: the row numbers, the rows' names, a group, the
/// spare column.
const NUMBER_W: f32 = 30.0;
const NAME_W: f32 = 80.0;
const GROUP_W: f32 = 98.0;
const SPARE_W: f32 = 44.0;

/// The grid's width with `groups` columns of values and its spare one.
pub fn width(groups: usize) -> f32 {
    NUMBER_W + NAME_W + SPARE_W + GROUP_W * groups as f32 + 1.0
}
/// The most rows shown before the grid scrolls.
const MOST_ROWS: usize = 14;
/// How long the keyboard may be away while the picked cell's box is made
/// again before a box no longer takes it back.
const FOCUS_GRACE_MS: u64 = 150;

/// The grid's columns: the row numbers, the names, one per group, the spare.
fn columns(groups: usize, spare: bool) -> Vec<DataTableColumn> {
    let column = |key: String, width: f32, align: DataTableAlign| {
        let mut c = DataTableColumn::default();
        c.key = key.into();
        c.title = Some("".into());
        c.width = Some(px(width));
        c.align = align;
        c.resizable = Some(false);
        c.movable = Some(false);
        c
    };
    let mut cols = vec![
        column("n".into(), NUMBER_W, DataTableAlign::Center),
        column("name".into(), NAME_W, DataTableAlign::Start),
    ];
    for g in 0..groups {
        cols.push(column(format!("g{g}"), GROUP_W, DataTableAlign::End));
    }
    if spare {
        cols.push(column("add".into(), SPARE_W, DataTableAlign::Center));
    }
    cols
}

/// The grid's place for a table column (`def`) and data row: the row
/// numbers and the names are column 0, the groups from 1.
fn pos_of(row: Option<u32>, def: u32) -> Pos {
    let col = def.saturating_sub(1) as usize;
    match row {
        Some(r) => Pos::new(r as usize + 1, col),
        None => Pos::new(0, col),
    }
}

/// The picked cell's place in the table: its data row, none for the groups'
/// names, and its column's key.
fn picked_cell(grid: &Grid) -> look::wide::CellAt {
    let column = match grid.active.col {
        0 => "name".to_string(),
        c if c > grid.cols() => "add".to_string(),
        c => format!("g{}", c - 1),
    };
    let row = grid.active.row.checked_sub(1).map(|row| row as u32);
    (row, column)
}

/// The group colours shown over the columns: the card's, else Sandhill's.
pub fn group_colour(facts: &MeasureFacts, group: &str, index: usize) -> AdaptiveColor {
    let code = facts
        .options
        .colours
        .get(group)
        .and_then(|c| sandhill_proto::parse_colour(c))
        .map(|c| c.as_u32())
        .unwrap_or_else(|| {
            sandhill_proto::parse_colour(
                sandhill_proto::NPG_GROUPS[index % sandhill_proto::NPG_GROUPS.len()],
            )
            .map_or(0x888888, |c| c.as_u32())
        });
    look::both(code, code)
}

/// What the grid's keys and presses do to the screen state, then tell the
/// session (`changed` after a kept change, `typed` as the box changes).
#[derive(Clone)]
struct Moves {
    ui: MeasureUi,
    a: Actions,
}

impl Moves {
    /// Keeps what the box holds, then moves by `rows` and `cols`, to a cell
    /// brought in clear of the edge that fades.
    fn keep_and_step(&self, rows: isize, cols: isize) {
        let changed = self.ui.keep();
        self.ui.wants_focus.set(true);
        self.ui.grid.update(|g| g.step(rows, cols));
        self.show(look::TABLE_FADE);
        if changed {
            (self.a.changed)();
        }
    }

    /// Picks `pos`: what was typed is kept first; two clicks open the
    /// cell's text to change part of it. One partly out of view comes in by
    /// that part alone, so the second click finds it under the pointer.
    fn pick(&self, pos: Pos, clicks: u32) {
        self.ui.wants_focus.set(true);
        let here = self.ui.grid.with_untracked(|g| g.active == pos);
        let waited = self.ui.pressed.get_untracked().is_some();
        self.ui.pressed.set(None);
        if self.ui.composing.get_untracked() {
            if !here && !waited && untracked(|| self.ui.kept.made()) {
                // What an input method composes is the box's text only once
                // it has ended: the cell is picked then.
                self.ui.pressed.set(Some(pos));
                self.ui.cell_box.commit_composition();
                return;
            }
            if !here {
                // Its box is gone, and what was composed in it.
                self.ui.composing.set(false);
            }
        }
        let changed = !here && self.ui.keep();
        if !here {
            self.ui.grid.update(|g| g.go(pos));
        }
        self.show(0.0);
        if changed {
            (self.a.changed)();
        }
        if clicks >= 2 && pos != Pos::new(0, 0) {
            self.part();
        }
        self.box_again();
    }

    /// The table takes the keyboard to itself as it is pressed, with either
    /// button: the cell's box has it back, once it is made. Text opened to
    /// change part of it has the caret at its end, as a new box has.
    fn box_again(&self) {
        let cell_box = self.ui.cell_box;
        let end = self.ui.part.get_untracked().then(|| self.ui.text_end());
        after_render(move || {
            cell_box.focus();
            if let Some(end) = end {
                cell_box.set_selection(end, end);
            }
        });
    }

    /// Brings the picked cell into view, `clear` of an edge its column was
    /// past. A press and the keys that move do; typing, a paste and an undo
    /// leave the table where it is (Juanjose, 2026-12-23).
    fn show(&self, clear: f32) {
        let cell = self.ui.grid.with_untracked(picked_cell);
        self.ui.kept.show(cell, clear);
    }

    /// Opens the picked cell's text in the box, or what is being typed
    /// there, the caret at its end.
    fn part(&self) {
        let mut text = self.ui.typed.get_untracked();
        if text.is_empty() {
            text = self
                .ui
                .grid
                .with_untracked(|g| g.text(g.active).to_string());
        }
        self.ui.typed.set(text);
        self.ui.part.set(true);
        self.ui.box_made.update(|n| *n += 1);
    }

    fn escape(&self) {
        let typing =
            self.ui.part.get_untracked() || !self.ui.typed.with_untracked(String::is_empty);
        self.ui.clear_box();
        if typing {
            (self.a.typed)();
        }
    }

    /// Spreads `text` from the picked cell: one change.
    fn paste(&self, text: &str) {
        self.ui.clear_box();
        let mut changed = false;
        self.ui.grid.update(|g| changed = g.paste(text));
        self.ui.wants_focus.set(true);
        if changed {
            (self.a.changed)();
        }
    }

    /// Reads the clipboard, then spreads it.
    fn paste_clipboard(&self) {
        let moves = self.clone();
        spawn(async move {
            let text = clipboard_text().await;
            moves.paste(&text);
        });
    }

    fn undo(&self, back: bool) {
        self.ui.clear_box();
        let mut changed = false;
        self.ui
            .grid
            .update(|g| changed = if back { g.undo() } else { g.redo() });
        self.ui.wants_focus.set(true);
        if changed {
            (self.a.changed)();
        }
    }

    /// Empties the picked cell.
    fn clear_cell(&self) {
        let mut changed = false;
        self.ui.grid.update(|g| changed = g.enter(""));
        if changed {
            (self.a.changed)();
        }
    }
}

/// Sandhill's keys for the grid, while the keyboard is in it.
fn bind_keys(moves: &Moves) {
    let ui = moves.ui;
    // While an input method composes, its keys (Return ends the
    // composition) are its own.
    let ours = computed(move || ui.keyboard.get() && !ui.composing.get() && !ui.renaming.get());
    let once = KeyOptions {
        when: When::Always,
        repeat: false,
        over_focused: OverFocused::Always,
        ..Default::default()
    };
    let held = KeyOptions {
        repeat: true,
        ..once
    };
    let bind = |key: &str, options: KeyOptions, act: Rc<dyn Fn()>| {
        on_key_with(key, options, move |_| act());
    };
    let m = moves.clone();
    effect(move || {
        if !ours.get() {
            return;
        }
        let step = |rows: isize, cols: isize| -> Rc<dyn Fn()> {
            let m = m.clone();
            Rc::new(move || m.keep_and_step(rows, cols))
        };
        bind("enter", once, step(1, 0));
        bind("shift+enter", once, step(-1, 0));
        bind("tab", held, step(0, 1));
        bind("shift+tab", held, step(0, -1));
        let e = m.clone();
        bind("escape", once, Rc::new(move || e.escape()));
        if !ui.part.get() {
            bind("up", held, step(-1, 0));
            bind("down", held, step(1, 0));
            bind("left", held, step(0, -1));
            bind("right", held, step(0, 1));
        }
    });
    // Apart from those: bound again as typing begins, a Tab right behind
    // the first letter would find its binding gone.
    let typing = computed(move || ui.part.get() || ui.typed.with(|t| !t.is_empty()));
    let m = moves.clone();
    effect(move || {
        if !ours.get() {
            return;
        }
        // The picked cell is out of view: nothing is changed there unseen.
        let unseen = !ui.kept.made();
        if !unseen && !ui.part.get() {
            let m = m.clone();
            bind("mod+v", once, Rc::new(move || m.paste_clipboard()));
        }
        if typing.get() {
            let m = m.clone();
            bind("mod+z", once, Rc::new(move || m.escape()));
        } else {
            for key in ["backspace", "delete"].into_iter().filter(|_| !unseen) {
                let m = m.clone();
                bind(key, held, Rc::new(move || m.clear_cell()));
            }
            let (u, r) = (m.clone(), m.clone());
            bind("mod+z", held, Rc::new(move || u.undo(true)));
            bind("shift+mod+z", held, Rc::new(move || r.undo(false)));
        }
    });
}

/// The text box waiting in the picked cell: empty and one point wide
/// until something is typed, so a press reaches the cell under it; then
/// over the cell with what is typed. Part of a cell opens with its text.
fn waiting_box(ui: MeasureUi, a: &Actions) -> nsh_core::element::Input {
    let p = gp();
    // Made again when the box is emptied or opened (tracked here only).
    ui.box_made.get();
    let part = ui.part.get();
    let moves = Moves { ui, a: a.clone() };
    let typed = a.typed.clone();
    let typing =
        computed(move || ui.part.get() || ui.composing.get() || ui.typed.with(|t| !t.is_empty()));
    let mut field = nsh_core::element::input()
        .element_ref(&ui.cell_box)
        .value(move || ui.typed.get())
        .on_change(move |text: &str| {
            ui.typed.set(text.to_string());
            typed();
        })
        .on_composition_change(move |c: &Composition| {
            if ui.composing.get_untracked() != c.composing {
                ui.composing.set(c.composing);
            }
            if !c.composing
                && let Some(pos) = ui.pressed.get_untracked()
            {
                ui.pressed.set(None);
                moves.pick(pos, 1);
            }
        })
        .auto_correct(false)
        .auto_capitalize(AutoCapitalize::None)
        .auto_focus(ui.wants_focus.get_untracked())
        .caret(move || typing.get())
        .text_size(move || px(look::label()))
        .text_color(p.text)
        .absolute()
        .top_0()
        .left_0()
        .h_full()
        .w(move || {
            if typing.get() {
                Length::from(percentage(1.0))
            } else {
                Length::from(px(1.0))
            }
        })
        // None beside an empty box: with no width left for its text it is
        // hidden, and the Mac takes the keyboard from a hidden box.
        .px(move || px(if typing.get() { look::GAP_6 } else { 0.0 }))
        .bg(move || if typing.get() { p.bg } else { look::clear() })
        .test_id("measure-cell-box");
    if part {
        let end = ui.text_end();
        field = field.selected_range((end, end));
    }
    field
}

/// The picked cell with its box, and over what is typed there a view that
/// takes its presses, as the box would keep them to itself: two clicks open
/// the text to change part of it. In text that is open a press puts the
/// caret.
fn with_box(cell: View, ui: MeasureUi, a: &Actions) -> View {
    let moves = Moves { ui, a: a.clone() };
    let typed = computed(move || !ui.part.get() && ui.typed.with(|t| !t.is_empty()));
    cell.child(waiting_box(ui, a)).child(
        view()
            .absolute()
            .top_0()
            .left_0()
            .h_full()
            .w(move || Length::from(percentage(if typed.get() { 1.0 } else { 0.0 })))
            .on_press(move |press: &PressEvent| {
                if press.clicks >= 2 {
                    moves.part();
                }
                moves.box_again();
            }),
    )
}

/// One cell: its text, marked, struck through or picked; the box in the
/// picked one.
fn cell_view(
    ui: MeasureUi,
    a: &Actions,
    facts: &MeasureFacts,
    matched: bool,
    editable: bool,
    pos: Pos,
) -> View {
    let p = gp();
    let (text, mark, active, gap, out, words_col) =
        ui.grid.with(|g| {
            let cell = g.cell(pos);
            let group = g
                .groups
                .get(pos.col.wrapping_sub(1))
                .cloned()
                .unwrap_or_default();
            // Several measures: a value is left out by its line and measure,
            // and the columns of words are words, never marked.
            let out = pos.row > 0
                && pos.col > 0
                && pos.row <= g.rows()
                && match &facts.several {
                    Some(_) => crate::quick::measure::several::left_out(facts, pos.row - 1, &group)
                        .is_some(),
                    None if facts.two_way.is_some() => {
                        crate::quick::measure::two_way::left_out(facts, g, pos).is_some()
                    }
                    // Time to an event leaves out a whole row (phase 4).
                    None if facts.survival.is_some() => {
                        crate::quick::measure::survival::row_left_out(g, facts, pos.row - 1)
                    }
                    None => left_out(facts, g, pos.row - 1, &group).is_some(),
                };
            // Two things varied: the first row holds the repeats' names,
            // words under the column levels (`p2-two-way-table`).
            // Time to an event (phase 4): words are a group or an event,
            // never marked, but in the times' column; counts of one row a
            // person are words throughout.
            let survival_words = cell.is_some_and(|c| c.number().is_none())
                && facts.survival.as_ref().is_some_and(|s| {
                    crate::quick::measure::survival::shape(g, s.picked)
                        .is_some_and(|shape| shape.time != pos.col)
                });
            let people_words = facts.counts.as_ref().is_some_and(|c| {
                crate::quick::measure::counts::shape(g, c.picked)
                    .is_some_and(|shape| shape.layout == sandhill_proto::CountsLayout::People)
            });
            let words_col = facts.several.as_ref().is_some_and(|s| {
                crate::quick::measure::several::label_cols(g, s).contains(&pos.col)
            }) || (facts.two_way.is_some() && pos.row == 1)
                || survival_words
                || people_words;
            let gap = facts.several.is_none()
                && facts.two_way.is_none()
                && matched
                && pos.row > 0
                && pos.col > 0
                && pos.row <= g.rows()
                && pos.col <= g.cols()
                && cell.is_none_or(|c| c.is_empty())
                && g.cells[pos.row - 1].iter().any(|c| c.number().is_some());
            (
                g.text(pos).to_string(),
                cell.and_then(|c| c.mark.clone()).filter(|_| !words_col),
                g.active == pos,
                gap,
                out,
                words_col,
            )
        });
    let value = pos.col > 0 && pos.row > 0;
    // Words in a column of words sit at the start, as words do.
    let end = value && mark.is_none() && !words_col;
    let mut said = t(text)
        .number_of_lines(1)
        .text_size(move || px(look::label()))
        .tabular_nums()
        .min_w(px(0.0))
        .flex_1();
    if end {
        said = said.text_right();
    }
    let repeats_row = facts.two_way.is_some() && pos.row == 1;
    said = if out {
        said.line_through().text_color(p.muted)
    } else if repeats_row {
        said.text_color(p.muted)
    } else if mark.is_some() {
        said.text_color(p.warn)
    } else if pos.col == 0 {
        said.text_color(p.text)
    } else {
        said
    };
    let mut cell = view()
        .relative()
        .flex_row()
        .items_center()
        .size_full()
        .px(px(look::GAP_6))
        .child(said);
    if gap {
        cell = cell.bg(p.ink(look::ROW_HOVER));
    }
    if repeats_row {
        cell = cell.bg(p.ink(look::ROW_HOVER / 2.0));
    }
    if mark.is_some() && !out {
        cell = cell.border_1().border_color(p.warn);
    }
    if active {
        cell = cell.border_2().border_color(look::accent_mark);
        if editable {
            cell = with_box(cell, ui, a);
        }
    }
    cell.test_id(&format!("measure-cell-{}-{}", pos.row, pos.col))
}

/// The bar over the grid: the table's name, where it is from, Paste and
/// Import….
fn bar(name: &str, moves: &Moves, editable: bool) -> View {
    let p = gp();
    let paste = moves.clone();
    let mut bar = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .px(px(look::GAP_8))
        .h(move || px(look::row()))
        .border_b(px(look::HAIRLINE))
        .border_b_color(p.line)
        .child(table_name(name, moves, editable))
        .child(
            t(if editable {
                "typed in Sandhill"
            } else {
                "read from its file"
            })
            .text_color(p.muted),
        )
        .child(view().flex_1());
    if !editable {
        let copy = moves.a.edit_copy.clone();
        bar = bar.child(
            small_button("Edit a Copy", Kind::Plain, true, move || copy())
                .test_id("measure-edit-copy"),
        );
    }
    if editable {
        bar = bar.child(
            small_button("Paste", Kind::Plain, true, move || paste.paste_clipboard())
                .test_id("measure-paste"),
        );
        let import = moves.a.import.clone();
        bar = bar.child(
            small_button("Import…", Kind::Plain, import.is_some(), move || {
                if let Some(import) = &import {
                    import();
                }
            })
            .test_id("measure-import"),
        );
    }
    bar
}

/// The table's name in the bar: a typed table's is pressed to rename it
/// in place (Return keeps, Escape puts it back), saying why a name won't
/// do.
fn table_name(name: &str, moves: &Moves, editable: bool) -> View {
    let name = name.to_string();
    if !editable {
        return view().child(t(name).font_weight(FontWeight::SEMIBOLD));
    }
    let ui = moves.ui;
    let rename = moves.a.rename.clone();
    view().child(dynamic(move || {
        if !ui.renaming.get() {
            let name = name.clone();
            return Some(
                view()
                    .on_press({
                        let name = name.clone();
                        move || {
                            ui.new_name.set(name.clone());
                            ui.name_problem.set(None);
                            ui.renaming.set(true);
                        }
                    })
                    .tooltip(look::tip("Rename"))
                    .test_id("measure-table-name")
                    .child(t(name).font_weight(FontWeight::SEMIBOLD)),
            );
        }
        // Made once while renaming: its text changing doesn't make it
        // again, so it keeps the keyboard.
        let rename = rename.clone();
        Some(untracked(|| {
            let field = crate::welcome::widgets::on_escape(
                crate::quick::view::field(ui.new_name, "")
                    .auto_focus(true)
                    .w(px(180.0))
                    .label("New name for the table")
                    .test_id("measure-rename-field")
                    .on_submit(move |_: &str| {
                        rename(ui.new_name.get_untracked().trim().to_string())
                    }),
                move || {
                    ui.renaming.set(false);
                    ui.name_problem.set(None);
                },
            );
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(field)
                .child(dynamic(move || {
                    ui.name_problem
                        .get()
                        .map(|problem| t(problem).text_color(gp().warn).number_of_lines(1))
                }))
        }))
    }))
}

/// The grid: the bar, then the table with its spare column and row.
/// `editable` for a table typed in Sandhill.
pub fn grid(name: &str, facts: &MeasureFacts, a: &Actions, ui: MeasureUi, editable: bool) -> View {
    let p = gp();
    let moves = Moves { ui, a: a.clone() };
    let matched = facts
        .one_row_is
        .as_ref()
        .and_then(|k| k.usable())
        .is_some_and(|k| *k == OneRowIs::Experiment);
    let facts = Rc::new(facts.clone());
    let cols = computed(move || ui.grid.with(Grid::cols));
    let rows = computed(move || ui.grid.with(Grid::rows));
    let box_ref = element_ref();
    if editable {
        box_ref.on_focus_in(move || {
            ui.keyboard.set(true);
            ui.wants_focus.set(true);
        });
        let left = moves.clone();
        box_ref.on_focus_out(move || {
            ui.keyboard.set(false);
            let made = untracked(|| ui.kept.made());
            if !made && ui.composing.get_untracked() {
                // Scrolled out of view, the box took it along.
                ui.composing.set(false);
            }
            if left.ui.part.get_untracked() || !left.ui.typed.with_untracked(String::is_empty) {
                // A press or a key in the table keeps what is typed before
                // the box goes to another cell. So the keyboard went
                // elsewhere, and a page drawn again by what is kept now
                // leaves it there; or the cell was scrolled out of view.
                if made {
                    ui.wants_focus.set(false);
                }
                if left.ui.keep() {
                    (left.a.changed)();
                }
                return;
            }
            // The picked cell's box is made again as it moves (or scrolls
            // into view): it takes the keyboard back unless the keyboard
            // went elsewhere for good.
            set_timeout(Duration::from_millis(FOCUS_GRACE_MS), move || {
                if !ui.keyboard.get_untracked() {
                    ui.wants_focus.set(false);
                }
            });
        });
        bind_keys(&moves);
    }
    let (cell_moves, head_moves, cell_facts, head_facts) =
        (moves.clone(), moves.clone(), facts.clone(), facts.clone());
    let (press, column_press, right_press) = (moves.clone(), moves.clone(), moves.clone());
    let row_h = look::row();
    let table_ref = component_ref::<DataTable>();
    let picked = computed(move || ui.grid.with(picked_cell));
    // The picked cell out of view (scrolled away, or picked again by an
    // undo) has no box: this holds the keyboard for it, so that ⌘Z and the
    // arrows go on.
    let stand_in = element_ref();
    effect(move || {
        if !editable || !ui.wants_focus.get() || ui.keyboard.get() {
            return;
        }
        if !ui.kept.made() {
            stand_in.focus();
        }
    });
    let table = data_table()
        .component_ref(&table_ref)
        .test_id("measure-grid")
        .columns(move || columns(cols.get(), editable))
        .row_count(move || Some(rows.get() as u32 + u32::from(editable)))
        .data(move || DataTableRows::new(rows.get() + usize::from(editable)))
        .row_height(move || px(look::row()))
        .header_height(move || Some(px(look::row())))
        .font_family(|| Some(SharedString::from(look::UI_FONT)))
        .font_size(move || px(look::label()))
        .row_selectable(false)
        .column_selectable(false)
        .cell_selectable(false)
        .row_header(Some(false))
        .movable_columns(false)
        .resizable_columns(false)
        .scrollbar(false)
        .render_cell(move |cell: &DataTableCell| {
            let p = gp();
            if cell.column == 0 {
                return view()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .bg(p.ink(look::ROW_HOVER))
                    .child(
                        t((cell.row + 1).to_string())
                            .text_size(move || px(look::label()))
                            .text_color(p.muted)
                            .tabular_nums(),
                    );
            }
            let pos = pos_of(Some(cell.row), cell.column);
            cell_view(
                cell_moves.ui,
                &cell_moves.a,
                &cell_facts,
                matched,
                editable,
                pos,
            )
        })
        .render_header_cell(move |head: &DataTableHeaderCell| {
            let p = gp();
            let groups = head_moves.ui.grid.with(|g| g.cols());
            match head.column as usize {
                0 => view().size_full().bg(p.ink(look::ROW_HOVER)),
                // The name over the rows' names, when the table has one
                // (Experiment, in a table of several measures).
                1 => view()
                    .size_full()
                    .flex_row()
                    .items_center()
                    .px(px(look::GAP_6))
                    .child(
                        t(head_moves.ui.grid.with(|g| g.names_head.clone()))
                            .font_weight(FontWeight::SEMIBOLD)
                            .number_of_lines(1),
                    ),
                c if c == groups + 2 => {
                    let active = head_moves
                        .ui
                        .grid
                        .with(|g| g.active == Pos::new(0, groups + 1));
                    let mut add = view()
                        .relative()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .child(icon("add", look::icon_small, p.muted));
                    if active {
                        add = add.border_2().border_color(look::accent_mark);
                        if editable {
                            add = with_box(add, head_moves.ui, &head_moves.a);
                        }
                    }
                    add.test_id("measure-add-group")
                }
                c => {
                    let pos = Pos::new(0, c - 1);
                    let (name, active, words, two, xy) = head_moves.ui.grid.with(|g| {
                        // Two things varied: a column level's name over its
                        // first repeat only, with its colour (`p2-two-way-table`).
                        let two = head_facts.two_way.as_ref().map(|_| {
                            let cols = crate::quick::measure::two_way::columns(g);
                            let level = cols
                                .get(pos.col - 1)
                                .map(|(l, _)| l.clone())
                                .unwrap_or_default();
                            let first = pos.col < 2
                                || cols.get(pos.col - 2).is_none_or(|(l, _)| *l != level);
                            let ix = crate::quick::measure::two_way::groups(g)
                                .iter()
                                .position(|x| *x == level)
                                .unwrap_or(0);
                            (level, first, ix)
                        });
                        // X and Y (`p3-xy-table`): a series' name and colour
                        // over its first repeat only; none over X or over
                        // the repeats of one unnamed series.
                        let xy = head_facts.xy.as_ref().map(|x| {
                            let shape = crate::quick::measure::xy::shape(g, x.picked);
                            let named = shape
                                .as_ref()
                                .is_some_and(|s| s.two_lines && s.series.len() > 1);
                            shape
                                .as_ref()
                                .and_then(|s| {
                                    s.series
                                        .iter()
                                        .enumerate()
                                        .find(|(_, se)| se.cols.contains(&(pos.col - 1)))
                                })
                                .filter(|_| named)
                                .map(|(ix, se)| (se.name.clone(), se.cols[0] == pos.col - 1, ix))
                        });
                        (
                            g.text(pos).to_string(),
                            g.active == pos,
                            // A column of words keeps its name at the start, over its words.
                            head_facts.several.as_ref().is_some_and(|s| {
                                crate::quick::measure::several::label_cols(g, s).contains(&pos.col)
                            }),
                            two,
                            xy,
                        )
                    });
                    let (name, dot_at) = match (&two, &xy) {
                        (Some((level, true, ix)), _) | (_, Some(Some((level, true, ix)))) => {
                            (level.clone(), Some(*ix))
                        }
                        (Some((_, false, _)), _) | (_, Some(Some((_, false, _)))) => {
                            (String::new(), None)
                        }
                        (None, Some(None)) => (name, None),
                        // Time to an event's and counts' columns are not
                        // groups: no colour over them (phase 4).
                        (None, None) => (
                            name,
                            (head_facts.several.is_none()
                                && head_facts.survival.is_none()
                                && head_facts.counts.is_none()
                                // Groups picked on a table shaped another way
                                // (phase 5): its columns are not the groups.
                                && !head_facts.groups_picked)
                                .then_some(c - 2),
                        ),
                    };
                    // A column is a group's only in groups side by side, or
                    // over a column level's first repeat.
                    let dot = dot_at.map(|ix| {
                        view()
                            .size(px(8.0))
                            .rounded_full()
                            .flex_none()
                            .bg(group_colour(&head_facts, &name, ix))
                    });
                    let mut h = view().relative().flex_row().items_center();
                    h = if words {
                        h.justify_start()
                    } else {
                        h.justify_end()
                    };
                    let mut h = h
                        .gap(px(look::GAP_4))
                        .size_full()
                        .px(px(look::GAP_6))
                        .child(dot)
                        .child(
                            // A long name ends in an ellipsis inside its
                            // column, not past its start.
                            t(name)
                                .font_weight(FontWeight::SEMIBOLD)
                                .number_of_lines(1)
                                .min_w(px(0.0))
                                .flex_shrink(1.0),
                        );
                    if active {
                        h = h.border_2().border_color(look::accent_mark);
                        if editable {
                            h = with_box(h, head_moves.ui, &head_moves.a);
                        }
                    }
                    h.test_id(&format!("measure-cell-0-{}", c - 1))
                }
            }
        })
        .on_row_press(move |pressed: &DataTablePress| {
            if !editable {
                return;
            }
            if let Some(column) = pressed.column {
                press.pick(pos_of(Some(pressed.row), column), pressed.clicks);
            }
        })
        .on_column_press(move |pressed: &DataTableColumnPress| {
            if !editable {
                return;
            }
            if pressed.column >= 2 {
                column_press.pick(pos_of(None, pressed.column), pressed.clicks);
            } else {
                column_press.box_again();
            }
        })
        .on_context_menu(move |_: &DataTableContextMenu| {
            if editable {
                right_press.box_again();
            }
        })
        .accessibility_label(Some(SharedString::from("Your numbers")));
    let width = NUMBER_W + NAME_W + SPARE_W;
    view()
        .element_ref(&box_ref)
        .flex_none()
        .items_start()
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .relative()
        .overflow_hidden()
        // A table wider than the page scrolls inside its frame.
        .max_w(relative(1.0))
        .w(move || {
            let spare = if editable { 0.0 } else { SPARE_W };
            // The frame's lines take whole screen pixels.
            let line = round_to_nearest_pixel(px(look::HAIRLINE));
            px(width - spare + GROUP_W * cols.get() as f32) + line * 2.0
        })
        .child(
            view()
                .element_ref(&stand_in)
                .absolute()
                .top_0()
                .left_0()
                .size(px(1.0))
                .focusable(move || editable && !ui.kept.made())
                .on_blur(move || {
                    // The keyboard went elsewhere, not to the box made again.
                    if !ui.kept.made() {
                        ui.wants_focus.set(false);
                    }
                })
                .test_id("measure-grid-keys"),
        )
        .child(bar(&facts_name(name), &moves, editable))
        .child(
            view()
                .w_full()
                // A press on the table leaves what is being typed open until
                // the button is up: then `pick` keeps it. Kept as the button
                // goes down, a first number or a new name draws the page
                // again, and the cell pressed is gone before the release.
                .focusable(false)
                .h(move || {
                    px(row_h * (rows.get().min(MOST_ROWS) + 1 + usize::from(editable)) as f32)
                })
                .child(
                    look::wide::fading(table.size_full(), table_ref, ui.kept, picked)
                        .test_id("measure-grid-across"),
                ),
        )
}

fn facts_name(name: &str) -> String {
    name.to_string()
}

/// The keys under the grid, said once (`p1-typing`, `p1-paste`).
pub fn keys_line() -> View {
    let p = gp();
    let key = |k: &str| {
        t(k.to_string())
            .px(px(look::GAP_4))
            .rounded(px(look::CODE_RADIUS))
            .bg(p.ink(look::ROW_HOVER))
            .text_color(p.text)
    };
    let words = |w: &str| t(w.to_string()).text_color(p.muted);
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_2))
        .max_w(px(640.0))
        .child(words("Type to replace what is in a cell."))
        .child(key("Return"))
        .child(words("keeps it and goes down,"))
        .child(key("Tab"))
        .child(words("goes right, the arrows move,"))
        .child(key("Esc"))
        .child(words(
            "puts back what was there. Double-click a cell to change part of it.",
        ))
        .child(key("⌘V"))
        .child(words("pastes from the cell picked;"))
        .child(key("⌘Z"))
        .child(words("undoes a change, a whole paste at once."))
}

/// How many values the table holds now, for tests.
#[allow(dead_code)]
pub(crate) fn used(facts: &MeasureFacts, grid: &Grid) -> usize {
    Used::of(facts, grid).count()
}
