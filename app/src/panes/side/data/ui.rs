use std::time::Duration;

use nsh_base::{
    DataTableApi, DataTableClasses, DataTableColumnPress, DataTableContextMenu,
    DataTableHeaderCell, DataTableRange, DataTableSelection, data_table,
};
use nsh_core::element::desktop::{self, MenuItem, popup_menu, popup_menu_at};

use super::*;
use crate::{
    look::data::{self, DataType},
    panes::side::{action, field, icon_action, note, tool_row},
    settings,
    welcome::folder_dialog::{self, FolderDialog},
};

pub fn editor(wb: &Workbench, document: View) -> View {
    let explorer = wb.side.data.clone();
    let tabs = explorer.tabs;
    let active = explorer.active;
    let file = wb.open_file;
    let bar = explorer.clone();
    let maps = explorer.maps.clone();
    let layout = wb.layout;
    let wb = wb.clone();
    let (over, any) = (wb.side.data.clone(), wb.side.data.clone());
    view()
        .flex_1()
        .min_h(px(0.0))
        .pt(move || {
            px(if over.any_open() {
                look::liquid::title_over()
            } else {
                0.0
            })
        })
        .child(when(
            move || any.any_open(),
            move || {
                let explorer = bar.clone();
                let map_row = crate::panes::side::cellmap::map_tabs(&explorer.maps);
                let p = look::palette();
                // The middle's first row while tables are open: as high as
                // the side columns' icon tabs, a line under it, so the
                // panes' first rows line up (Juanjose's design for the
                // window, 2026-11-28).
                crate::window::editor_bar_row()
                    .gap(px(look::GAP_6))
                    .test_id("data-tabs")
                    .on_press(crate::window::fills_on_double_click(
                        layout,
                        crate::layout::Panel::Editor,
                    ))
                    .child(action("Document").on_press({
                        let explorer = explorer.clone();
                        move || explorer.document()
                    }))
                    .child(each(
                        move || tabs.get(),
                        |t| t.0.id,
                        move |item, _| {
                            let table = item.get_untracked();
                            let id = table.0.id;
                            let closes = explorer.clone();
                            look::capsule(look::tab_track())
                                .child(view().on_press(move || active.set(Some(id))).child(
                                    dynamic(move || {
                                        look::tab(&table.name(), active.get() == Some(id))
                                    }),
                                ))
                                .child(
                                    look::close_button()
                                        .tooltip(look::tip("Close table"))
                                        .test_id(&format!("close-data-{id}"))
                                        .on_press(move || closes.close(id)),
                                )
                        },
                    ))
                    // The cell maps' tabs, after the tables'.
                    .child(map_row)
                    .style_when(
                        move || file.with(Option::is_none) && active.with(Option::is_none),
                        |s| s.bg(crate::look::liquid::washed(p.panel)),
                    )
            },
        ))
        .child(document.style_when(move || active.with(Option::is_some), |s| s.hidden()))
        .child(dynamic(move || {
            let id = active.get()?;
            let Some(table) = tabs.with(|all| all.iter().find(|t| t.0.id == id).cloned()) else {
                // A cell map's tab.
                let map = maps.find(id)?;
                return Some(crate::panes::side::cellmap::map_pane(&wb, &map));
            };
            let detached = table.0.detached;
            let show = wb.clone();
            let detached_table = table.clone();
            let inline = wb.clone();
            Some(
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(when(
                        move || !detached.get(),
                        move || pane(&inline, &table, inline.project_chooser),
                    ))
                    .child(when(
                        move || detached.get(),
                        move || {
                            let wb = show.clone();
                            let table = detached_table.clone();
                            tool_row()
                                .child(note(
                                    "This table is open in its own window.",
                                    look::palette().muted,
                                ))
                                .child(action("Show Here").on_press(move || {
                                    table.show_here();
                                    wb.layout.reveal(crate::layout::Panel::Editor);
                                    wb.side.data.active.set(Some(table.0.id));
                                }))
                        },
                    )),
            )
        }))
}

pub(super) fn pane(wb: &Workbench, table: &Table, chooser: Signal<Option<FolderDialog>>) -> View {
    let p = look::palette();
    let s = &table.0;
    let shape = s.shape;
    let failure = s.failure;
    let panel = s.column_panel;
    let grid = s.grid;
    let scroll_y = (wb.clone(), table.clone());
    let scroll_x = (wb.clone(), table.clone());
    let header = (wb.clone(), table.clone());
    let for_columns = table.clone();
    let tab = table.clone();
    let resize = table.clone();
    let page = s.page;
    let menu = (wb.clone(), table.clone());
    let selection = s.selected;
    let picked = table.clone();
    let titles = table.clone();
    let keys = s.keys;
    let copy_note = s.copy_note;
    let save = (wb.clone(), table.clone());
    let side = (wb.clone(), table.clone());
    // Whether the keyboard focus is in the grid as nsh knows it (a drag or
    // Tab moves it there; a press on a cell does not).
    let grid_box = element_ref();
    let in_grid = signal(false);
    grid_box.on_focus_in(move || in_grid.set(true));
    grid_box.on_focus_out(move || in_grid.set(false));
    bind_keys(wb, table, in_grid);
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .test_id("data-explorer")
        .child(toolbar(wb, table, chooser))
        .child(chips(wb, table))
        .child(filter_editor(wb, table))
        .child(dynamic(move || {
            failure.get().map(|e| {
                note(format!("Could not read the table: {e}"), p.err).mx(px(look::PANE_PAD_X))
            })
        }))
        // Why the last copy copied nothing, where the explorer says it
        // couldn't read the table, until the selection changes.
        .child(dynamic(move || {
            let (why, offer_save) = match copy_note.get()? {
                copy::Note::Message(why) => (why, false),
                copy::Note::Limit(cells) => (
                    format!(
                        "Too many cells to copy: {}. Copy takes 1,000,000 at most. Select fewer, or save the whole table.",
                        crate::images::mix::grouped(cells)
                    ),
                    true,
                ),
            };
            let save = save.clone();
            Some(
                tool_row()
                    .px(px(look::PANE_PAD_X))
                    .test_id("data-copy-note")
                    .child(
                        note(why.clone(), p.err)
                            .flex_1()
                            .min_w(px(0.0))
                            .number_of_lines(1)
                            .tooltip(look::tip(&why)),
                    )
                    .child(offer_save.then(|| {
                        crate::window::button("Save as CSV…", false)
                            .flex_none()
                            .test_id("data-copy-save")
                            .on_press(move || export_csv(&save.0, &save.1, chooser))
                    })),
            )
        }))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .child(when(
                    move || panel.get(),
                    move || column_panel(&side.0, &side.1),
                ))
                .child(
                    view()
                        .element_ref(&grid_box)
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .relative()
                        .child(
                            data_table()
                                .component_ref(&grid)
                                .test_id("data-grid")
                                .size_full()
                                .columns(move || for_columns.make_columns())
                                .row_count(move || {
                                    Some(shape.get().0.min(u64::from(u32::MAX)) as u32)
                                })
                                .data(move || {
                                    page.with(|v| {
                                        v.as_ref().map(|p| p.data.clone()).unwrap_or_default()
                                    })
                                })
                                .data_start(move || {
                                    page.with(|v| v.as_ref().map_or(0, |p| p.offset))
                                })
                                .row_height(move || px(look::dense_row()))
                                // The interface font at the label size, digits
                                // of one width (the Text design): gene names
                                // read as words, numbers still line up.
                                .font_family(|| Some(SharedString::from(look::UI_FONT)))
                                .font_size(move || px(look::label()))
                                .cell_selectable(true)
                                // A drag, or a press and a Shift-press,
                                // selects a block (2026-12-04).
                                .cell_range_selectable(true)
                                .selection(move || selection.get())
                                .on_selection_change(move |current: &Option<DataTableSelection>| {
                                    picked.set_selection(*current)
                                })
                                .on_column_press(move |press: &DataTableColumnPress| {
                                    titles.column_pressed(press)
                                })
                                // Sandhill's keys for the table while it has
                                // the keyboard (nsh-base's `onFocusChange`).
                                .on_focus_change(move |focused: &bool| keys.set(*focused))
                                .row_header(Some(false))
                                .stripe(true)
                                .classes(grid_classes)
                                .movable_columns(false)
                                .render_header_cell(move |item: &DataTableHeaderCell| {
                                    let id = item.key.parse::<u32>().ok();
                                    let controls = header.clone();
                                    let title = item.title.to_string();
                                    let state = header.1.clone();
                                    let mut row = view()
                                        .flex_row()
                                        .group()
                                        .size_full()
                                        .items_center()
                                        .gap(px(look::GAP_2));
                                    row = row.child(
                                        text(title)
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .number_of_lines(1)
                                            .text_size(move || px(look::label()))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.muted),
                                    );
                                    if let Some(id) = id {
                                        row = row.child(dynamic(move || {
                                            state.0.view.with(|view| {
                                                view.sort.iter().find(|key| key.column == id).map(
                                                    |key| {
                                                        note(
                                                            if key.descending {
                                                                "↓"
                                                            } else {
                                                                "↑"
                                                            },
                                                            p.muted,
                                                        )
                                                    },
                                                )
                                            })
                                        }));
                                        // ⋮ always shown, muted (Juanjose,
                                        // 2026-11-26: hidden until reached, its
                                        // room read as a gap).
                                        row = row.child(
                                            icon_action("more.vertical", "Column actions")
                                                .test_id(&format!("data-column-{id}"))
                                                .on_press(move || {
                                                    column_menu(&controls.0, &controls.1, id, None)
                                                }),
                                        );
                                    }
                                    row
                                })
                                .on_visible_rows_change(move |range: &DataTableRange| {
                                    scroll_y.1.viewport(&scroll_y.0, range, true)
                                })
                                .on_visible_columns_change(move |range: &DataTableRange| {
                                    scroll_x.1.viewport(&scroll_x.0, range, false)
                                })
                                .on_column_resize(move |event: &nsh_base::DataTableEvent| {
                                    let nsh_base::DataTableEvent::ColumnResize(key, width) = event
                                    else {
                                        return;
                                    };
                                    let width = width.0;
                                    {
                                        let mut dragged = resize.0.dragged.borrow_mut();
                                        match key.parse::<u32>() {
                                            Ok(col) => drop(dragged.columns.insert(col, width)),
                                            Err(_) => dragged.row_names = Some(width),
                                        }
                                    }
                                    let table = resize.clone();
                                    let dragged = resize.0.dragged.borrow().clone();
                                    set_timeout(Duration::from_millis(300), move || {
                                        if *table.0.dragged.borrow() == dragged {
                                            table.persist();
                                        }
                                    });
                                })
                                .on_context_menu(move |event: &DataTableContextMenu| {
                                    let Some(column) = event.column else { return };
                                    let at = point(event.x, event.y);
                                    if let Some(row) = event.row {
                                        cell_menu(&menu.0, &menu.1, row, column, at);
                                    } else if let Some(col) =
                                        column.checked_sub(1).and_then(|display| {
                                            menu.1
                                                .shown_columns(false)
                                                .get(display as usize)
                                                .copied()
                                        })
                                    {
                                        column_menu(&menu.0, &menu.1, col, Some(at));
                                    }
                                })
                                .accessibility_label(Some(SharedString::from(tab.name()))),
                        )
                        // Over the grid, after it.
                        .child(nothing_matches(wb, table)),
                ),
        )
        .child(footer(table))
}

/// The footer: at the left the block's size, or for a few seconds what a
/// copy took; at the right the rows shown of all and the columns. Small,
/// muted, digits of one width.
fn footer(table: &Table) -> View {
    let p = look::palette();
    let s = &table.0;
    let (shape, columns, copied, copying) = (s.shape, s.columns, s.copied, s.copying);
    let block = table.clone();
    let cancel = table.clone();
    let grouped = crate::images::mix::grouped;
    tool_row()
        .min_h(px(0.0))
        .px(px(look::PANE_PAD_X))
        .my(px(look::GAP_4))
        .child(dynamic(move || {
            let progress = copying.get();
            let words = if let Some(cells) = progress {
                format!(
                    "Copying {} {}…",
                    grouped(cells),
                    if cells == 1 { "cell" } else { "cells" }
                )
            } else {
                match copied.get() {
                    Some(cells) => Some(format!(
                        "Copied {} {}",
                        grouped(cells),
                        if cells == 1 { "cell" } else { "cells" }
                    )),
                    None => block.block(true).map(|b| b.size()),
                }?
            };
            let cancel = cancel.clone();
            Some(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_6))
                    .child(note(words, p.muted).tabular_nums().test_id("data-block"))
                    .child(progress.map(|_| {
                        crate::window::button("Cancel", false)
                            .test_id("data-copy-cancel")
                            .on_press(move || cancel.cancel_copy())
                    })),
            )
        }))
        .child(view().flex_1())
        .child(dynamic(move || {
            let (shown, total) = shape.get();
            let cols = columns.with(Vec::len) as u64;
            note(
                format!(
                    "{} of {} rows · {} columns",
                    grouped(shown),
                    grouped(total),
                    grouped(cols)
                ),
                p.muted,
            )
            .tabular_nums()
            .test_id("data-shape")
        }))
}

/// Sandhill's keys for the table, bound while it has the keyboard: ⌘C
/// copies the block (over nsh's own ⌘C, which copies one cell of it), ⌘A
/// selects every cell shown, and the Shift-arrows move the block's far
/// corner (nsh binds neither).
fn bind_keys(wb: &Workbench, table: &Table, in_grid: Signal<bool>) {
    use copy::Step;
    use nsh_core::keymap::{OverFocused, When};
    let keys = table.0.keys;
    // A pane made again (another tab, its own window) starts without the
    // keyboard, as its table does.
    keys.set(false);
    cleanup(move || keys.set(false));
    follow_edit_menu(&wb.side.data, table, in_grid);
    let table = table.clone();
    let wb = wb.clone();
    effect(move || {
        if !keys.get() {
            return;
        }
        let once = KeyOptions {
            when: When::NotEditing,
            repeat: false,
            over_focused: OverFocused::Always,
            ..Default::default()
        };
        let copies = (wb.clone(), table.clone());
        on_key_with("mod+c", once, move |_| {
            drop(copies.1.copy(&copies.0, copy::Style::Values))
        });
        let all = table.clone();
        on_key_with("mod+a", once, move |_| all.select_all());
        let moves = KeyOptions {
            repeat: true,
            ..once
        };
        for (key, step) in [
            ("shift+up", Step::Up),
            ("shift+down", Step::Down),
            ("shift+left", Step::Left),
            ("shift+right", Step::Right),
            ("shift+pageup", Step::PageUp),
            ("shift+pagedown", Step::PageDown),
            ("shift+mod+up", Step::Top),
            ("shift+mod+down", Step::Bottom),
            ("shift+mod+left", Step::First),
            ("shift+mod+right", Step::Last),
        ] {
            let table = table.clone();
            on_key_with(key, moves, move |_| table.extend(step));
        }
    });
}

/// The Edit menu's Copy and Select All act on this pane's grid while its
/// ⌘C and ⌘A would (`menus.rs`): it has the keyboard, no input outside it
/// edits (an input keeps those keys) and its window is in front. The macOS
/// items send their actions to the view that has the keyboard, which knows
/// only selected text, so the grid's keys never heard them. `in_grid`: the
/// focus is in the grid as nsh knows it. Another pane of the table (in its
/// own window) has its own number.
fn follow_edit_menu(explorer: &Explorer, table: &Table, in_grid: Signal<bool>) {
    static PANES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let pane = PANES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let window = desktop::current_window();
    let focus = use_context::<WindowFocus>();
    let keys = table.0.keys;
    let (follows, table) = (explorer.clone(), table.clone());
    effect(move || {
        // A press on a cell leaves the focus on the window, so the grid
        // hears nothing when an input takes it: an input (or a view Tab
        // reached) outside the grid has it while the focus is in the
        // window but not in the grid.
        let elsewhere = focus.is_some_and(|WindowFocus(within)| within.get()) && !in_grid.get();
        // A window not reported yet is taken to be in front.
        let front = keys.get() && !elsewhere && window.state().is_none_or(|state| state.focused);
        let table = front.then(|| table.clone());
        untracked(|| follows.set_menu_table(pane, table));
    });
    let explorer = explorer.clone();
    cleanup(move || explorer.set_menu_table(pane, None));
}

/// A cell's right-click menu. A right-click outside the block selects that
/// cell first.
fn cell_menu(wb: &Workbench, table: &Table, row: u32, column: u32, at: Point<Points>) {
    let inside = table.corners().is_some_and(|corners| {
        let (rows, columns) = copy::spans(corners);
        rows.contains(&row) && columns.contains(&column)
    });
    if !inside {
        let mut cell = DataTableSelection::default();
        cell.row = Some(row);
        cell.column = Some(column);
        table.set_selection(Some(cell));
    }
    let (values, named, rows, columns) = (
        (wb.clone(), table.clone()),
        (wb.clone(), table.clone()),
        table.clone(),
        table.clone(),
    );
    drop(popup_menu_at(
        vec![
            MenuItem::new("Copy")
                .on_select(move || drop(values.1.copy(&values.0, copy::Style::Values))),
            // The column titles and the row names too (Q606).
            MenuItem::new("Copy with Names")
                .on_select(move || drop(named.1.copy(&named.0, copy::Style::WithNames))),
            MenuItem::separator(),
            MenuItem::new("Select Whole Rows").on_select(move || rows.select_whole(true)),
            MenuItem::new("Select Whole Columns").on_select(move || columns.select_whole(false)),
        ],
        at,
    ));
}

/// A table filtered to nothing says so, over the grid, and offers Clear
/// Filters (idea D): the filters and the search go, the sort stays.
fn nothing_matches(wb: &Workbench, table: &Table) -> AnyElement {
    let (wb, table) = (wb.clone(), table.clone());
    let s = &table.0;
    let (shape, view_state, search, loading) = (s.shape, s.view, s.search, s.loading);
    dynamic(move || {
        let (shown, total) = shape.get();
        let narrowed = view_state.with(|v| !v.filters.is_empty()) || !search.with(String::is_empty);
        if shown > 0 || total == 0 || !narrowed || loading.get() {
            return None;
        }
        let clear = (wb.clone(), table.clone());
        Some(
            view()
                .absolute()
                .inset_0()
                .top(move || px(look::dense_row()))
                .test_id("data-nothing-matches")
                .child(look::empty_state(
                    "No rows match these filters",
                    &format!("All {total} rows are hidden by the filters or the search."),
                    vec![
                        action("Clear Filters")
                            .test_id("data-clear-all")
                            .on_press(move || {
                                clear.1.0.search.set(String::new());
                                clear.1.change(&clear.0, true, |v| v.filters.clear());
                            })
                            .into_element(),
                    ],
                )),
        )
    })
    .into_element()
}

fn grid_classes() -> DataTableClasses {
    let mut style = DataTableClasses::default();
    style.header_cell = Some(format!("px-[{}px]", look::GAP_4).into());
    style.cell = Some(format!("px-[{}px] tabular-nums", look::GAP_6).into());
    // Selected cells and rows in the accent; a whole column's in a lighter
    // tint of it (Juanjose, 2026-11-14; today's `sel` and `accent_soft`).
    // A block takes the cell's tint, outside the cell where it began, and
    // a point of the accent around it (2026-12-04).
    style.cell_selected = Some(data::accent_fill(data::SELECTED).into());
    style.row_selected = Some(data::accent_fill(data::ROW_SELECTED).into());
    style.cell_column_selected = Some(data::accent_fill(data::COLUMN_SELECTED).into());
    style.selection_fill = Some(data::accent_fill(data::SELECTED).into());
    style.selection_outline = Some(data::accent_outline().into());
    style
}

fn toolbar(wb: &Workbench, table: &Table, chooser: Signal<Option<FolderDialog>>) -> View {
    let p = look::palette();
    // The buttons whose menus open under them.
    let (filter_ref, export_ref, gear_ref) = (element_ref(), element_ref(), element_ref());
    let s = &table.0;
    let panel = s.column_panel;
    let s_detached = s.detached;
    let code = s.code;
    let loading = s.loading;
    let copying = s.copying;
    let ended = s.ended;
    let failure = s.failure;
    let search = s.search;
    let table_view = s.view;
    let name = table.name();
    let for_search = (wb.clone(), table.clone());
    let filters = (wb.clone(), table.clone());
    let export = (wb.clone(), table.clone());
    let reload = (wb.clone(), table.clone());
    let settings = (wb.clone(), table.clone());
    let new_window = (wb.clone(), table.clone());
    // A pane strip like every pane's (it was a 34-point bar of its own).
    crate::window::strip_row()
        .px(px(look::GAP_6))
        .gap(px(look::GAP_6))
        .test_id("data-strip")
        .child(
            icon_action("column.select", "Show or hide columns")
                .test_id("data-toggle-columns")
                .on_press(move || panel.update(|show| *show = !*show)),
        )
        .child(
            note(name, p.text)
                .number_of_lines(1)
                .tooltip(look::tip(&code.get_untracked())),
        )
        .child(dynamic(move || {
            look::dot(if ended.get() || failure.with(Option::is_some) {
                p.err
            } else if loading.get() || copying.with(Option::is_some) {
                p.warn
            } else {
                p.ok
            })
        }))
        .child(view().flex_1())
        .child(
            field()
                .w(px(128.0))
                .test_id("data-search")
                .placeholder("Search")
                .value(move || search.get())
                .on_change(move |value: &str| {
                    let (wb, table) = for_search.clone();
                    table.search_changed(value);
                    let value = value.to_string();
                    wb.clone().task(async move {
                        crate::daemon::runtime()
                            .spawn(async { tokio::time::sleep(Duration::from_millis(200)).await })
                            .await
                            .ok();
                        if search.get_untracked() == value {
                            table.refresh(&wb, true, false);
                        }
                    });
                }),
        )
        .child(dynamic(move || {
            let count = table_view.with(|v| v.filters.len());
            let ctx = filters.clone();
            action(if count > 0 {
                format!("Filter · {count}")
            } else {
                "Filter".into()
            })
            .test_id("data-filter")
            .element_ref(&filter_ref)
            .on_press(move || {
                let cols = ctx.1.0.columns.get_untracked();
                menu_under(
                    filter_ref,
                    cols.iter()
                        .enumerate()
                        .map(|(i, col)| {
                            let table = ctx.1.clone();
                            MenuItem::new(col.name.clone())
                                .on_select(move || edit_filter(&table, i as u32, None))
                        })
                        .collect(),
                );
            })
        }))
        .child(
            action("Export")
                .test_id("data-export")
                .element_ref(&export_ref)
                .on_press(move || export_menu(&export.0, &export.1, export_ref, chooser)),
        )
        .child(
            icon_action("refresh", "Read again")
                .test_id("data-refresh")
                .on_press(move || reload.1.refresh(&reload.0, false, true)),
        )
        .child(
            icon_action("window.pop-out", "Open in a new window")
                .style_when(move || s_detached.get(), |s| s.hidden())
                .on_press(move || pop_out(&new_window.0, &new_window.1)),
        )
        .child(
            icon_action("settings", "Settings")
                .element_ref(&gear_ref)
                .on_press(move || {
                    let reset = settings.clone();
                    let shown = settings::side_preference("deColumnStats")
                        .as_bool()
                        .unwrap_or(true);
                    menu_under(
                        gear_ref,
                        vec![
                            // Today's wording, ticked while on.
                            MenuItem::new("Show Column Panel by Default")
                                .checked(shown)
                                .on_select(move || {
                                    settings::save_side_preference("deColumnStats", (!shown).into())
                                }),
                            MenuItem::new("Reset View").on_select(move || {
                                reset.1.0.search.set(String::new());
                                reset.1.forget_dragged();
                                reset
                                    .1
                                    .change(&reset.0, true, |view| *view = ViewState::default());
                            }),
                        ],
                    );
                }),
        )
}

pub(super) fn pop_out(wb: &Workbench, table: &Table) {
    let p = look::palette();
    let open = table.0.detached;
    let wb = wb.clone();
    let table = table.clone();
    if open.get_untracked() {
        return;
    }
    open.set(true);
    let title = format!("{} · Data Explorer", table.name());
    // Window IDs are app-wide, including when two projects open the same table.
    static IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = IDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let host = table.clone();
    let owner = wb.side.data.owner;
    let window = crate::screens::place(desktop::window())
        .id(format!("data-explorer-{id}"))
        .title(title)
        .default_size(size(px(1040.0), px(680.0)))
        .on_open_change(move |_| {
            if owner.as_ref().is_some_and(Owner::is_live) {
                open.set(false);
            }
        })
        .content(move || {
            crate::screens::follow(&desktop::current_window());
            look::liquid::follow_window(desktop::current_window().into());
            let root = element_ref();
            super::follow_window_focus(root);
            let chooser = signal(None);
            view()
                .element_ref(&root)
                .size_full()
                .bg(p.bg)
                .text_color(p.text)
                .font_family(look::UI_FONT)
                .line_height(look::interface_line())
                .child(pane(&wb, &table, chooser))
                .child(folder_dialog::render_open(chooser))
        });
    let handle = desktop::open_window(window);
    if handle.is_none() {
        open.set(false);
    }
    *host.0.window.borrow_mut() = handle;
}

fn column_menu(wb: &Workbench, table: &Table, col: u32, at: Option<Point<Points>>) {
    let state = table.0.view.get_untracked();
    let pin = state.pinned.contains(&col);
    let select = table.clone();
    let pins = (wb.clone(), table.clone());
    let add = table.clone();
    let copy_table = (wb.clone(), table.clone());
    let clear = (wb.clone(), table.clone());
    // ⇧ held as the item is chosen adds it to the current sort (today's
    // "Hold ⇧ to add it to the current sort"; nsh's menus don't say, so
    // AppKit is asked which keys are down).
    let sort_item = |label: &str, descending| {
        let (wb, table) = (wb.clone(), table.clone());
        MenuItem::new(label).on_select(move || {
            let append = shift_down();
            table.change(&wb, true, |view| {
                if append {
                    view.sort.retain(|key| key.column != col);
                } else {
                    view.sort.clear();
                }
                view.sort.push(TableSort {
                    column: col,
                    descending,
                });
            })
        })
    };
    let menu = vec![
        MenuItem::new("Copy Column").on_select(move || {
            copy_table.1.copy_column(&copy_table.0, col);
        }),
        MenuItem::new("Select").on_select(move || {
            let Some(index) = select.shown_columns(false).iter().position(|i| *i == col) else {
                return;
            };
            let mut selection = DataTableSelection::default();
            selection.column = Some(index as u32 + 1);
            select.0.column_anchor.set(selection.column);
            select.set_selection(Some(selection));
        }),
        MenuItem::new(if pin { "Unpin" } else { "Pin" }).on_select(move || {
            pins.1.change(&pins.0, false, |view| {
                if pin {
                    view.pinned.retain(|c| *c != col);
                } else {
                    view.pinned.push(col);
                }
            })
        }),
        MenuItem::separator(),
        sort_item("Sort Ascending", false),
        sort_item("Sort Descending", true),
        MenuItem::new("Clear Sorting")
            .on_select(move || clear.1.change(&clear.0, true, |v| v.sort.clear())),
        MenuItem::new("Add Filter").on_select(move || edit_filter(&add, col, None)),
    ];
    if let Some(at) = at {
        drop(popup_menu_at(menu, at));
    } else {
        drop(popup_menu(menu));
    }
}

fn column_name(table: &Table, col: u32) -> String {
    table.0.columns.with(|all| {
        all.get(col as usize)
            .map(|spec| spec.name.clone())
            .unwrap_or_default()
    })
}

fn number_column(table: &Table, col: u32) -> bool {
    table.0.columns.with_untracked(|columns| {
        columns
            .get(col as usize)
            .is_some_and(|c| c.kind == "number")
    })
}

fn edit_filter(table: &Table, column: u32, replace: Option<usize>) {
    let previous = table
        .0
        .view
        .with_untracked(|view| replace.and_then(|i| view.filters.get(i).cloned()));
    let (op, value) = previous
        .map(|f| (f.op, f.values.join(", ")))
        .unwrap_or(("=".into(), String::new()));
    table.0.editing.set(Some(FilterEdit {
        column,
        replace,
        op,
        value,
    }));
}

fn chips(wb: &Workbench, table: &Table) -> impl IntoElement {
    let wb = wb.clone();
    let table = table.clone();
    dynamic(move || {
        let state = table.0.view.get();
        if state.filters.is_empty() && state.sort.is_empty() {
            return None;
        }
        let mut row = tool_row().flex_wrap();
        for (i, filter) in state.filters.iter().enumerate() {
            let open = table.clone();
            let col = filter.column;
            let remove = (wb.clone(), table.clone());
            row = row.child(
                look::capsule(look::tab_h())
                    .child(
                        action(filter_caption(&column_name(&table, col), filter))
                            .on_press(move || edit_filter(&open, col, Some(i))),
                    )
                    .child(
                        look::close_button()
                            .tooltip(look::tip("Remove filter"))
                            .on_press(move || {
                                remove.1.change(&remove.0, true, |v| {
                                    v.filters.remove(i);
                                })
                            }),
                    ),
            );
        }
        for (i, sort) in state.sort.iter().enumerate() {
            let flip = (wb.clone(), table.clone());
            let remove = (wb.clone(), table.clone());
            row = row.child(
                look::capsule(look::tab_h())
                    .child(
                        action(format!(
                            "{} {}",
                            column_name(&table, sort.column),
                            if sort.descending { "↓" } else { "↑" }
                        ))
                        .on_press(move || {
                            flip.1.change(&flip.0, true, |v| {
                                v.sort[i].descending = !v.sort[i].descending
                            })
                        }),
                    )
                    .child(
                        look::close_button()
                            .tooltip(look::tip("Remove sort"))
                            .on_press(move || {
                                remove.1.change(&remove.0, true, |v| {
                                    v.sort.remove(i);
                                })
                            }),
                    ),
            );
        }
        let clear = (wb.clone(), table.clone());
        Some(row.child(action("Clear all").on_press(move || {
            clear.1.change(&clear.0, true, |v| {
                v.sort.clear();
                v.filters.clear();
            })
        })))
    })
}

const OPERATORS: &[(&str, &str)] = &[
    ("=", "Equals"),
    ("!=", "Does not equal"),
    ("<", "Less than"),
    ("<=", "At most"),
    (">", "Greater than"),
    (">=", "At least"),
    ("between", "Between"),
    (TableFilter::NOT_BETWEEN, "Not between"),
    (TableFilter::ABS_GREATER, "Absolute value greater than"),
    ("in", "In"),
    ("not in", "Not in"),
    ("contains", "Contains"),
    ("missing", "Is missing"),
    ("present", "Is present"),
];

fn filter_caption(column: &str, filter: &TableFilter) -> String {
    match (filter.op.as_str(), filter.values.as_slice()) {
        (TableFilter::NOT_BETWEEN, [lower, upper]) => {
            format!("{column} not between {lower} and {upper}")
        }
        (TableFilter::ABS_GREATER, [limit]) => format!("|{column}| > {limit}"),
        (op, values) => format!("{column} {op} {}", values.join(", ")),
    }
}

fn filter_editor(wb: &Workbench, table: &Table) -> impl IntoElement {
    let editing = table.0.editing;
    let wb = wb.clone();
    let table = table.clone();
    when(
        move || editing.with(Option::is_some),
        move || {
            let context = (wb.clone(), table.clone());
            let enter = context.clone();
            tool_row()
                .bg(look::liquid::washed(look::palette().panel))
                .child(dynamic({
                    let table = table.clone();
                    move || {
                        editing.with(|e| {
                            e.as_ref()
                                .map(|e| note(column_name(&table, e.column), look::palette().text))
                        })
                    }
                }))
                .child(dynamic({
                    let table = table.clone();
                    move || {
                        let edit = editing.get()?;
                        let label = OPERATORS
                            .iter()
                            .find(|(op, _)| *op == edit.op)
                            .map_or("Equals", |(_, label)| label);
                        let numeric = number_column(&table, edit.column);
                        Some(
                            action(label)
                                .test_id("data-filter-operator")
                                .on_press(move || {
                                    drop(popup_menu(
                                        OPERATORS
                                            .iter()
                                            .filter(|(op, _)| {
                                                numeric || !TableFilter::requires_number(op)
                                            })
                                            .map(|(op, label)| {
                                                MenuItem::new(*label).on_select(move || {
                                                    editing.update(|e| {
                                                        if let Some(e) = e {
                                                            e.op = (*op).to_string();
                                                        }
                                                    })
                                                })
                                            })
                                            .collect(),
                                    ));
                                }),
                        )
                    }
                }))
                .child(
                    field()
                        .flex_1()
                        .min_w(px(0.0))
                        .test_id("data-filter-value")
                        .placeholder(move || {
                            editing
                                .with(|edit| match edit.as_ref().map(|e| e.op.as_str()) {
                                    Some("between" | TableFilter::NOT_BETWEEN) => "Lower, upper",
                                    Some(TableFilter::ABS_GREATER) => "Threshold",
                                    _ => "Value",
                                })
                                .to_string()
                        })
                        .value(move || {
                            editing
                                .with(|e| e.as_ref().map(|e| e.value.clone()).unwrap_or_default())
                        })
                        .on_change(move |s: &str| {
                            editing.update(|e| {
                                if let Some(e) = e {
                                    e.value = s.into();
                                }
                            })
                        })
                        .on_submit(move |_: &str| apply_filter(&enter.0, &enter.1)),
                )
                .child(action("Cancel").on_press(move || editing.set(None)))
                .child(
                    action("Apply")
                        .test_id("data-apply-filter")
                        .on_press(move || apply_filter(&context.0, &context.1)),
                )
        },
    )
}

fn filter_values(op: &str, input: &str) -> Result<Vec<String>, &'static str> {
    let mut values = match op {
        "missing" | "present" => vec![],
        "between" | TableFilter::NOT_BETWEEN | "in" | "not in" => {
            input.split(',').map(|s| s.trim().to_string()).collect()
        }
        _ => vec![input.into()],
    };
    if matches!(op, "between" | TableFilter::NOT_BETWEEN) && values.len() != 2 {
        return Err("Enter two limits separated by a comma.");
    }
    if TableFilter::requires_number(op) {
        for value in &mut values {
            *value = value.trim().replace('−', "-");
            if !value.parse::<f64>().is_ok_and(f64::is_finite) {
                return Err("Enter a finite number for each limit.");
            }
        }
    }
    Ok(values)
}

fn apply_filter(wb: &Workbench, table: &Table) {
    let Some(edit) = table.0.editing.get_untracked() else {
        return;
    };
    if TableFilter::requires_number(&edit.op) && !number_column(table, edit.column) {
        wb.notice.problem("Choose a number column for this filter.");
        return;
    }
    let values = match filter_values(&edit.op, &edit.value) {
        Ok(values) => values,
        Err(error) => {
            wb.notice.problem(error);
            return;
        }
    };
    table.0.editing.set(None);
    table.change(wb, true, |v| {
        let filter = TableFilter {
            column: edit.column,
            op: edit.op,
            values,
        };
        if let Some(i) = edit.replace {
            v.filters[i] = filter;
        } else {
            v.filters.push(filter);
        }
    });
}

fn column_panel(wb: &Workbench, table: &Table) -> View {
    let p = look::palette();
    let s = &table.0;
    let cols = s.columns;
    let style = s.view;
    let query = s.column_query;
    let opening = (wb.clone(), table.clone());
    let more_ref = element_ref();
    let list = (wb.clone(), table.clone());
    let filtered = computed(move || {
        let needle = query.get().trim().to_lowercase();
        cols.with(|all| {
            all.iter()
                .enumerate()
                .filter(|(_, c)| c.name.to_lowercase().contains(&needle))
                .map(|(i, c)| (i as u32, c.clone()))
                .collect::<Vec<_>>()
        })
    });
    view()
        .w(px(226.0))
        .max_w(relative(0.40))
        .flex_none()
        .min_h(px(0.0))
        .bg(crate::look::liquid::washed(p.panel))
        .child(
            tool_row()
                .child(
                    text("Columns")
                        .text_size(move || px(look::group_heading()))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.muted),
                )
                .child(view().flex_1())
                .child(
                    text(move || {
                        let all = cols.with(Vec::len);
                        format!(
                            "{} of {all}",
                            all.saturating_sub(style.with(|v| v.hidden.len()))
                        )
                    })
                    .text_size(move || px(look::small()))
                    .text_color(p.muted),
                )
                .child(
                    icon_action("column.select", "Show or hide columns")
                        .element_ref(&more_ref)
                        .on_press(move || {
                            let show = opening.clone();
                            let hide = opening.clone();
                            menu_under(
                                more_ref,
                                vec![
                                    MenuItem::new("Show All Columns").on_select(move || {
                                        show.1.change(&show.0, false, |v| v.hidden.clear())
                                    }),
                                    MenuItem::new("Hide All Columns").on_select(move || {
                                        hide.1.change(&hide.0, false, |v| {
                                            v.hidden.extend(0..cols.with_untracked(Vec::len) as u32)
                                        })
                                    }),
                                ],
                            );
                        }),
                ),
        )
        .child(
            field()
                .mx(px(look::PANE_PAD_X))
                .placeholder("Find column")
                .value(move || query.get())
                .on_change(move |value: &str| query.set(value.into())),
        )
        .child(scroll().flex_1().min_h(px(0.0)).child(view().child(each(
            move || filtered.get(),
            |(col, _)| *col,
            move |item, _| {
                let (col, spec) = item.get_untracked();
                column_row(&list.0, &list.1, col, spec)
            },
        ))))
}

/// A column's type, as its badge says.
fn data_type(spec: &TableColumn) -> DataType {
    match spec.kind.as_str() {
        // `integer`, `int64`, `Int64`, `uint8`… (today's `contains("int")`).
        "number" if spec.kind_detail.to_lowercase().contains("int") => DataType::Int,
        "number" => DataType::Num,
        "text" => DataType::Str,
        "category" => DataType::Cat,
        "logical" => DataType::Bool,
        "date" => DataType::Date,
        _ => DataType::Other,
    }
}

/// Whether column `col` is the one picked in the table: a whole column,
/// counted as "Select" counts them (the row numbers are the table's first).
fn column_picked(table: &Table, col: u32) -> bool {
    let Some(at) = table
        .0
        .selected
        .get()
        .filter(|s| s.row.is_none())
        .and_then(|s| s.column)
    else {
        return false;
    };
    at.checked_sub(1)
        .is_some_and(|i| table.shown_columns(true).get(i as usize) == Some(&col))
}

/// The "over twenty" note: a category, text or yes-or-no column with more
/// values than the panel colours (unless each row has its own), whose
/// values are listed.
fn too_many_values(ty: DataType, stats: &ColumnSummary, rows: u64) -> Option<String> {
    let distinct = stats.distinct?;
    (ty.has_values()
        && stats.levels.is_empty()
        && stats.histogram.is_empty()
        && !stats.top.is_empty()
        && distinct > data::MOST_VALUES as u64
        && distinct < rows)
        .then(|| {
            format!(
                "{distinct} values: the panel colours at most {} (a plot goes on in further \
                 colours), so the bars keep the type’s colour",
                data::MOST_VALUES
            )
        })
}

fn column_row(wb: &Workbench, table: &Table, col: u32, spec: TableColumn) -> View {
    let p = look::palette();
    let expanded = table.0.expanded;
    let state = table.0.view;
    let summaries = table.0.summaries;
    let shape = table.0.shape;
    let grid = table.0.grid;
    let fold = (wb.clone(), table.clone());
    let hide = (wb.clone(), table.clone());
    let value_filter = (wb.clone(), table.clone());
    let unfilter = (wb.clone(), table.clone());
    let picked = table.clone();
    let ty = data_type(&spec);
    let name = spec.name;
    let chip_name = name.clone();
    let hidden = move || state.with(|v| v.hidden.contains(&col));
    // Each type its colour on the badge, the little chart and the folded
    // histogram; a category's values the plot's D3 colours (Juanjose,
    // 2026-11-26; `look::data`).
    let head = tool_row()
        .h(move || px(look::row() + look::GAP_4))
        .mx(px(look::GAP_4))
        .px(px(look::PANE_PAD_X - look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .test_id(&format!("data-col-row-{col}"))
        .hover(move |s| s.bg(p.ink(look::LIST_HOVER)));
    // The column picked in the table is raised (Juanjose's answer 7).
    let head = look::selected_when(head, move || column_picked(&picked, col))
        .child(
            // Turns down while its statistics show (it never did).
            look::chevron_button(move || expanded.get() == Some(col))
                .label("Column statistics".to_string())
                .tooltip(look::tip("Column statistics"))
                .test_id(&format!("data-col-fold-{col}"))
                .on_press(move || {
                    if expanded.get_untracked() == Some(col) {
                        expanded.set(None);
                    } else {
                        expanded.set(Some(col));
                        fold.1.summary(&fold.0, col);
                    }
                }),
        )
        .child(
            note(ty.word(), ty.badge_text())
                .bg(ty.tint())
                .px(px(look::GAP_4))
                .rounded(px(look::CODE_RADIUS))
                .test_id(&format!("data-col-badge-{col}"))
                .style_when(hidden, |s| s.opacity(data::HIDDEN)),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(
                    note(name, p.text)
                        .number_of_lines(1)
                        .text_color(move || if hidden() { p.muted } else { p.text }),
                )
                .on_press(move || {
                    if let Some(api) = grid.api::<DataTableApi>() {
                        api.scroll_to_column(col.to_string(), Some(false));
                    }
                }),
        )
        // A sparkline of its values (today's summary.rs): the histogram's
        // bins, else its commonest values' shares; 3n wide and n high at
        // Interface size n, in the type's colour or each value's own.
        .child(dynamic(move || {
            let bars: Vec<(f32, AdaptiveColor)> = summaries.with(|all| {
                let c = all.get(&col)?;
                let bars: Vec<(f32, AdaptiveColor)> = if c.histogram.is_empty() {
                    c.top
                        .iter()
                        .take(8)
                        .map(|t| {
                            let colour = data::colour_of(&c.levels, &t.value);
                            (t.count as f32, colour.unwrap_or(ty.colour()))
                        })
                        .collect()
                } else {
                    c.histogram
                        .iter()
                        .map(|n| (*n as f32, ty.colour()))
                        .collect()
                };
                (!bars.is_empty()).then_some(bars)
            })?;
            let most = bars.iter().map(|b| b.0).fold(0.0_f32, f32::max).max(1.0);
            let mut line = view()
                .flex_row()
                .items_end()
                .flex_none()
                .w(move || px(3.0 * look::ui_size()))
                .h(move || px(look::ui_size()))
                .gap(px(1.0))
                .style_when(hidden, |s| s.opacity(data::HIDDEN))
                .test_id(&format!("sparkline-{col}"));
            for (i, (n, colour)) in bars.into_iter().take(16).enumerate() {
                let share = n / most;
                line = line.child(
                    view()
                        .flex_1()
                        .h(move || px((share * look::ui_size()).max(1.0)))
                        .rounded(px(1.0))
                        .bg(colour)
                        .test_id(&format!("data-col-bar-{col}-{i}")),
                );
            }
            Some(line)
        }))
        .child(dynamic(move || {
            let missing = summaries.with(|all| all.get(&col).map(|v| v.missing))?;
            let count = shape.get().0.max(1);
            let share = missing as f64 * 100.0 / count as f64;
            // Today's: "<0.1%" for a few missing among many.
            let label = if missing > 0 && share < 0.1 {
                "<0.1%".to_string()
            } else if share < 10.0 && share.fract() != 0.0 {
                format!("{share:.1}%")
            } else {
                format!("{share:.0}%")
            };
            Some(note(label, p.muted).tooltip(look::tip(&format!("{missing} missing"))))
        }))
        .child(dynamic(move || {
            let shown = !hidden();
            let ctx = hide.clone();
            action(if shown { "✓" } else { "□" })
                .test_id(&format!("data-col-shown-{col}"))
                .on_press(move || {
                    ctx.1.change(&ctx.0, false, |v| {
                        if shown {
                            v.hidden.insert(col);
                        } else {
                            v.hidden.remove(&col);
                        }
                    })
                })
        }));
    view().child(head).child(when(
        move || expanded.get() == Some(col),
        move || {
            let filter = value_filter.clone();
            let unfilter = unfilter.clone();
            let chip_name = chip_name.clone();
            dynamic(move || {
                let mut body = view().px(px(look::PANE_PAD_X)).gap(px(look::GAP_2));
                let Some(stats) = summaries.with(|all| all.get(&col).cloned()) else {
                    return body.child(note("Reading statistics…", p.muted));
                };
                if !stats.histogram.is_empty() {
                    let max = stats.histogram.iter().copied().max().unwrap_or(1).max(1) as f32;
                    let mut bars = view()
                        .flex_row()
                        .items_end()
                        .gap(px(look::GAP_2))
                        .h(move || px(look::row()))
                        .test_id(&format!("data-col-histogram-{col}"));
                    for count in stats.histogram.clone() {
                        bars = bars.child(
                            view()
                                .flex_1()
                                .h(px(look::row() * count as f32 / max))
                                .bg(ty.colour()),
                        );
                    }
                    body = body.child(bars);
                    if let (Some(min), Some(max)) = (stats.min, stats.max) {
                        body = body.child(note(format!("{min} – {max}"), p.muted));
                    }
                    if let (Some(mean), Some(median)) = (stats.mean, stats.median) {
                        body = body.child(note(
                            format!("Mean {mean:.3} · Median {median:.3}"),
                            p.muted,
                        ));
                    }
                }
                // The values this column is filtered to: each under its
                // "column = value ×" chip, raised and keeping its colour.
                let only: Vec<(usize, String)> = state.with(|v| {
                    v.filters
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| f.column == col && f.op == "=" && f.values.len() == 1)
                        .map(|(i, f)| (i, f.values[0].clone()))
                        .collect()
                });
                for (i, value) in only.iter().cloned() {
                    let remove = unfilter.clone();
                    body = body.child(
                        look::capsule(look::tab_h())
                            .self_start()
                            .pl(px(look::GAP_8))
                            .gap(px(look::GAP_2))
                            .test_id(&format!("data-col-chip-{col}"))
                            .child(note(format!("{chip_name} = {value}"), p.text))
                            .child(
                                look::close_button()
                                    .tooltip(look::tip("Remove filter"))
                                    .test_id(&format!("data-col-unfilter-{col}"))
                                    .on_press(move || {
                                        remove.1.change(&remove.0, true, |v| {
                                            v.filters.remove(i);
                                        })
                                    }),
                            ),
                    );
                }
                // Numbers show their histogram; other columns each common
                // value with its share bar (today's: one or the other), a
                // dot before it in its colour like a plot's legend.
                let rows = shape.get_untracked().0;
                let top = if stats.histogram.is_empty() {
                    stats.top.clone()
                } else {
                    Vec::new()
                };
                for (at, value) in top.into_iter().enumerate() {
                    let apply = filter.clone();
                    let share = (value.count as f32 / rows.max(1) as f32).clamp(0.0, 1.0);
                    let colour = data::colour_of(&stats.levels, &value.value);
                    let mut row = view()
                        .flex_row()
                        .items_center()
                        .gap(px(look::GAP_8))
                        .px(px(look::GAP_4))
                        .mx(px(-look::GAP_4))
                        .rounded(px(look::CONTROL_RADIUS))
                        .test_id(&format!("data-col-value-{col}-{at}"))
                        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)));
                    if let Some(colour) = colour {
                        row = row.child(
                            view()
                                .flex_none()
                                .w(move || px(look::ui_size() - 6.0))
                                .h(move || px(look::ui_size() - 6.0))
                                .mr(px(-look::GAP_2))
                                .rounded_full()
                                .bg(colour)
                                .test_id(&format!("data-col-dot-{col}-{at}")),
                        );
                    }
                    row = row
                        .child(
                            note(value.value.clone(), p.text)
                                .flex_1()
                                .min_w(px(0.0))
                                .number_of_lines(1),
                        )
                        .child(
                            view()
                                .w(px(60.0))
                                .h(px(6.0))
                                .rounded(px(3.0))
                                .bg(p.ink(8.0))
                                .child(
                                    view()
                                        .h_full()
                                        .w(px(60.0 * share))
                                        .rounded(px(3.0))
                                        .bg(colour.unwrap_or(ty.colour())),
                                ),
                        )
                        .child(note(value.count.to_string(), p.muted));
                    if only.iter().any(|(_, v)| *v == value.value) {
                        row = look::selected(row);
                    }
                    body = body.child(row.on_press(move || {
                        apply.1.change(&apply.0, true, |v| {
                            v.filters.push(TableFilter {
                                column: col,
                                op: "=".into(),
                                values: vec![value.value.clone()],
                            });
                        })
                    }));
                }
                if let Some(line) = too_many_values(ty, &stats, rows) {
                    body = body
                        .child(note(line, p.muted).test_id(&format!("data-col-too-many-{col}")));
                }
                body.child(note(
                    format!(
                        "{} distinct · {} missing",
                        stats.distinct.map_or("—".into(), |n| n.to_string()),
                        stats.missing
                    ),
                    p.muted,
                ))
            })
        },
    ))
}

/// Whether ⇧ is held now.
fn shift_down() -> bool {
    use nsh_platform_macos::objc2_app_kit::{NSEvent, NSEventModifierFlags};
    NSEvent::modifierFlags_class().contains(NSEventModifierFlags::Shift)
}

/// A menu under the button `anchor` is on, at its bottom left (today's
/// `menu_under`); at the pointer when it can't be measured.
fn menu_under(anchor: ElementRef, items: Vec<MenuItem>) {
    spawn(async move {
        match anchor.measure().await {
            Some(m) => drop(popup_menu_at(
                items,
                point(m.page.x, m.page.y + m.frame.size.height + px(2.0)),
            )),
            None => drop(popup_menu(items)),
        }
    });
}

fn export_menu(
    wb: &Workbench,
    table: &Table,
    anchor: ElementRef,
    chooser: Signal<Option<FolderDialog>>,
) {
    let code = table.0.code.get_untracked();
    let state = table.0.view.get_untracked();
    let upload = (wb.clone(), table.clone());
    let table_code = table.clone();
    menu_under(
        anchor,
        vec![
            MenuItem::new("Copy as Code").on_select(move || {
                drop(set_clipboard_text(code.clone()));
            }),
            MenuItem::new("Copy Filters as Code")
                .disabled(state.filters.is_empty())
                .on_select(move || {
                    if let Some(code) = filter_code(&table_code) {
                        drop(set_clipboard_text(code));
                    }
                }),
            MenuItem::new("Save as CSV…")
                .on_select(move || export_csv(&upload.0, &upload.1, chooser)),
        ],
    );
}

fn filter_code(table: &Table) -> Option<String> {
    let state = &table.0;
    sandhill_daemon::tables::filters_as_code(
        state.key.starts_with("r:"),
        &state.code.get_untracked(),
        state.matrix.get_untracked(),
        &state.columns.get_untracked(),
        &state.view.get_untracked().filters,
    )
}

pub(super) fn export_csv(wb: &Workbench, table: &Table, chooser: Signal<Option<FolderDialog>>) {
    let Some(daemon) = wb.daemon() else { return };
    let s = &table.0;
    let name = s.path.last().cloned().unwrap_or_else(|| "table".into());
    let name = format!("{name}.csv");
    let project = s.project.clone();
    let state = s.view.get_untracked();
    let (session, path, search) = (s.session.clone(), s.path.clone(), s.search.get_untracked());
    if wb.host != sandhill_link::LOCAL {
        folder_dialog::save_csv(wb, chooser, name, move |file, replace_mtime_ms| {
            Call::TableExportFile {
                session: session.clone(),
                path: path.clone(),
                sort: state.sort.clone(),
                filters: state.filters.clone(),
                search: search.clone(),
                file,
                replace_mtime_ms,
            }
        });
        return;
    }
    let answer = file_dialog()
        .file_name(name)
        .directory(project.clone().unwrap_or_default())
        .save_file();
    let wb = wb.clone();
    let done = wb.clone();
    wb.task(async move {
        let Ok(Some(file)) = answer.await else { return };
        match daemon
            .call::<Value>(Call::TableExport {
                session,
                path,
                sort: state.sort,
                filters: state.filters,
                search,
                file: file.display().to_string(),
            })
            .await
        {
            Ok(_) => {
                crate::panes::files::refresh(&done);
                done.notice.notice(format!("Saved {}", file.display()));
            }
            Err(e) => done
                .notice
                .problem(format!("Could not save the CSV: {e:#}")),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn numeric_filters_keep_each_finite_limit_and_its_order(
            lower in any::<f64>().prop_filter("finite", |v| v.is_finite()),
            upper in any::<f64>().prop_filter("finite", |v| v.is_finite()),
        ) {
            let typed = |v: f64| format!("{v:?}").replace('-', "−");
            let interval = format!(" {} , {} ", typed(lower), typed(upper));
            let bounds = filter_values(TableFilter::NOT_BETWEEN, &interval).unwrap();
            prop_assert_eq!(bounds.len(), 2);
            prop_assert_eq!(bounds[0].parse::<f64>().unwrap().to_bits(), lower.to_bits());
            prop_assert_eq!(bounds[1].parse::<f64>().unwrap().to_bits(), upper.to_bits());

            let magnitude = filter_values(TableFilter::ABS_GREATER, &typed(upper)).unwrap();
            prop_assert_eq!(magnitude.len(), 1);
            prop_assert_eq!(magnitude[0].parse::<f64>().unwrap().to_bits(), upper.to_bits());
        }

        #[test]
        fn outside_range_needs_exactly_two_limits(count in 0usize..8) {
            let input = vec!["1.5"; count].join(", ");
            prop_assert_eq!(filter_values(TableFilter::NOT_BETWEEN, &input).is_ok(), count == 2);
        }
    }

    #[test]
    fn numeric_filters_reject_missing_and_nonfinite_limits() {
        for value in ["", "NA", "NaN", "Inf", "1e999", "1,2"] {
            assert!(filter_values(TableFilter::ABS_GREATER, value).is_err());
            assert!(filter_values(TableFilter::NOT_BETWEEN, &format!("0, {value}")).is_err());
        }
    }

    /// Int64 and uint8 columns are badged int, as R's integer and pandas's
    /// int64 are (d8938084); decimals are numbers.
    #[test]
    fn whole_number_columns_of_every_width_are_badged_int() {
        let column = |kind: &str, detail: &str| TableColumn {
            name: "TP53".into(),
            kind: kind.into(),
            kind_detail: detail.into(),
        };
        for detail in [
            "int", "integer", "int64", "Int64", "uint8", "UInt32", "int32",
        ] {
            assert_eq!(
                data_type(&column("number", detail)),
                DataType::Int,
                "{detail}"
            );
        }
        for detail in ["dbl", "float64", "Float32", "numeric"] {
            assert_eq!(
                data_type(&column("number", detail)),
                DataType::Num,
                "{detail}"
            );
        }
    }
}
