//! The map tab's views: its tab in the explorer's row, its row of tools,
//! the Colour by panel with the legend, the map with the cell under the
//! pointer, the footer, and the map in a window of its own
//! (`docs/design/cell-map-plan.md`, 5.3, 5.4 and 5.7;
//! `docs/design/ui/cell-map/`).

use std::{cell::Cell, rc::Rc};

use nsh_core::element::desktop::{self, MenuItem, popup_menu, popup_menu_at};
use nsh_core::prelude::*;
use sandhill_proto::CellMapColumnKind;

use super::{Map, Maps, Status, cells, colour, gpu, legend_of, palette};
use crate::{
    look::{self, data::DataType},
    panes::side::{action, field, icon_action, note, tool_row},
    workbench::Workbench,
};

/// The map tabs in the explorer's row, after the tables'.
pub(crate) fn tabs(maps: &Maps) -> impl IntoElement + use<> {
    let list = maps.tabs;
    let active = maps.active;
    let closes = maps.clone();
    each(
        move || list.get(),
        |m| m.0.id,
        move |item, _| {
            let map = item.get_untracked();
            let id = map.0.id;
            let closes = closes.clone();
            look::capsule(look::tab_track())
                .child(
                    view()
                        .on_press(move || active.set(Some(id)))
                        .child(dynamic(move || {
                            look::tab(&map.title(), active.get() == Some(id))
                        })),
                )
                .child(
                    look::close_button()
                        .tooltip(look::tip("Close map"))
                        .test_id(&format!("close-map-{id}"))
                        .on_press(move || {
                            closes.close(id);
                        }),
                )
        },
    )
}

/// The map in the middle, or a note while it is in a window of its own.
pub(crate) fn pane(wb: &Workbench, map: &Map) -> View {
    let detached = map.0.detached;
    let (inline, here) = ((wb.clone(), map.clone()), (wb.clone(), map.clone()));
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(when(
            move || !detached.get(),
            move || body(&inline.0, &inline.1),
        ))
        .child(when(
            move || detached.get(),
            move || {
                let (wb, map) = here.clone();
                tool_row()
                    .child(note(
                        "This map is open in its own window.",
                        look::palette().muted,
                    ))
                    .child(action("Show Here").on_press(move || {
                        map.show_here();
                        wb.layout.reveal(crate::layout::Panel::Editor);
                        wb.side.data.maps.active.set(Some(map.0.id));
                    }))
            },
        ))
}

/// The tab's views: its row of tools, the panel and the map, the footer.
fn body(wb: &Workbench, map: &Map) -> View {
    let panel = map.0.panel;
    let side = (wb.clone(), map.clone());
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .test_id("cell-map")
        .child(strip(wb, map))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .child(when(
                    move || panel.get(),
                    move || colour_panel(&side.0, &side.1),
                ))
                .child(area(wb, map)),
        )
        .child(footer(map))
}

/// The row of tools, like the data explorer's: the panel's button, the
/// object's name with its state, the embedding menu; Fit, Read Again and
/// Open in a New Window at the right.
fn strip(wb: &Workbench, map: &Map) -> View {
    let p = look::palette();
    let s = &map.0;
    let (panel, ended, loading, note_now, status, detached) =
        (s.panel, s.ended, s.loading, s.note, s.status, s.detached);
    let menu_ref = element_ref();
    let (menu_wb, menu_map) = (wb.clone(), map.clone());
    let label_map = map.clone();
    let fits = map.clone();
    let reload = (wb.clone(), map.clone());
    let new_window = (wb.clone(), map.clone());
    crate::window::strip_row()
        .px(px(look::GAP_6))
        .gap(px(look::GAP_6))
        .test_id("cell-map-strip")
        .child(
            icon_action("column.select", "Show or hide the panel")
                .test_id("cell-map-toggle-panel")
                .on_press(move || panel.update(|show| *show = !*show)),
        )
        .child(
            note(map.name(), p.text)
                .font_weight(FontWeight::MEDIUM)
                .number_of_lines(1),
        )
        .child(dynamic(move || {
            look::dot(
                if ended.get()
                    || note_now.with(|n| n.as_deref().is_some_and(|n| n.starts_with("Could not")))
                    || matches!(status.get(), Status::Failed(_))
                {
                    p.err
                } else if loading.get()
                    || matches!(status.get(), Status::Reading(_) | Status::Waiting)
                {
                    p.warn
                } else {
                    p.ok
                },
            )
        }))
        .child(dynamic(move || {
            let label = embedding_label(&label_map)?;
            let (wb, map) = (menu_wb.clone(), menu_map.clone());
            Some(
                action(label)
                    .test_id("cell-map-embedding")
                    .element_ref(&menu_ref)
                    .on_press(move || embedding_menu(&wb, &map, menu_ref)),
            )
        }))
        .child(view().flex_1())
        .child(
            icon_action("fit", "Fit (⌘0)")
                .test_id("cell-map-fit")
                .on_press(move || fits.fit()),
        )
        .child(
            icon_action("refresh", "Read again")
                .test_id("cell-map-refresh")
                .on_press(move || reload.1.load(&reload.0, true)),
        )
        .child(
            icon_action("window.pop-out", "Open in a new window")
                .style_when(move || detached.get(), |s| s.hidden())
                .on_press(move || pop_out(&new_window.0, &new_window.1)),
        )
}

/// The embedding menu's button: "UMAP", or "PCA 2 and 3" for one with
/// more than two components.
fn embedding_label(map: &Map) -> Option<String> {
    let s = &map.0;
    let name = s.embedding.get()?;
    let [a, b] = s.components.get();
    let many = s.description.with(|d| {
        d.as_ref()
            .and_then(|d| d.embeddings.iter().find(|e| e.name == name))
            .is_some_and(|e| e.components > 2)
    });
    let said = cells::embedding_said(&name);
    Some(if many {
        format!("{said} {a} and {b} ▾")
    } else {
        format!("{said} ▾")
    })
}

/// The embeddings, the one shown ticked; one with more than two
/// components has a menu of the pairs to show.
fn embedding_menu(wb: &Workbench, map: &Map, anchor: ElementRef) {
    let s = &map.0;
    let Some(description) = s.description.get_untracked() else {
        return;
    };
    let shown = s.embedding.get_untracked();
    let now = s.components.get_untracked();
    let mut items = Vec::new();
    for e in &description.embeddings {
        let said = cells::embedding_said(&e.name);
        let label = if said == e.name {
            said
        } else {
            format!("{said} ({})", e.name)
        };
        let here = shown.as_deref() == Some(e.name.as_str());
        if e.components > 2 {
            let pairs = component_pairs(e.components);
            let subs = pairs.into_iter().map(|pair| {
                let (wb, map, name) = (wb.clone(), map.clone(), e.name.clone());
                MenuItem::new(format!("{} and {}", pair[0], pair[1]))
                    .checked(here && pair == now)
                    .on_select(move || map.set_embedding(&wb, name.clone(), pair))
            });
            items.push(MenuItem::submenu(label, subs.collect::<Vec<_>>()));
        } else {
            let (wb, map, name) = (wb.clone(), map.clone(), e.name.clone());
            items.push(
                MenuItem::new(label)
                    .checked(here)
                    .on_select(move || map.set_embedding(&wb, name.clone(), [1, 2])),
            );
        }
    }
    menu_under(anchor, items);
}

/// The pairs of components a menu offers: each with the next up to the
/// tenth, and 1 with 3.
fn component_pairs(components: u32) -> Vec<[u32; 2]> {
    let top = components.min(10);
    let mut pairs: Vec<[u32; 2]> = (1..top).map(|a| [a, a + 1]).collect();
    if top >= 3 {
        pairs.insert(1, [1, 3]);
    }
    pairs
}

/// A menu under the button `anchor` is on; at the pointer when it can't be
/// measured (the data explorer's `menu_under`).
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

/// The panel at the left: the object's columns, as the data explorer's
/// Columns panel lists them; the one the map is coloured by opens to its
/// legend.
fn colour_panel(wb: &Workbench, map: &Map) -> View {
    let p = look::palette();
    let s = &map.0;
    let (description, query, panel) = (s.description, s.query, s.panel);
    let list = (wb.clone(), map.clone());
    let filtered = computed(move || {
        let needle = query.get().trim().to_lowercase();
        description.with(|d| {
            d.as_ref().map_or_else(Vec::new, |d| {
                d.columns
                    .iter()
                    .filter(|c| c.name.to_lowercase().contains(&needle))
                    .map(|c| (c.name.clone(), c.kind))
                    .collect::<Vec<_>>()
            })
        })
    });
    view()
        .w(px(226.0))
        .max_w(relative(0.40))
        .flex_none()
        .min_h(px(0.0))
        .bg(p.panel)
        .test_id("cell-map-panel")
        .child(
            tool_row()
                .child(
                    text("Colour by")
                        .text_size(move || px(look::group_heading()))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.muted),
                )
                .child(view().flex_1())
                .child(
                    icon_action("column.select", "Hide the panel")
                        .on_press(move || panel.set(false)),
                ),
        )
        .child(
            field()
                .mx(px(look::PANE_PAD_X))
                .mb(px(look::GAP_4))
                .placeholder("Find column")
                .value(move || query.get())
                .on_change(move |value: &str| query.set(value.into())),
        )
        .child(dynamic(move || {
            let empty = description.with(|d| d.as_ref().is_some_and(|d| d.columns.is_empty()));
            empty.then(|| {
                note("This object has no columns to colour by.", p.muted).mx(px(look::PANE_PAD_X))
            })
        }))
        .child(
            scroll()
                .flex_1()
                .min_h(px(0.0))
                .child(view().pb(px(look::GAP_8)).child(each(
                    move || filtered.get(),
                    |(name, _)| name.clone(),
                    move |item, _| {
                        let (name, kind) = item.get_untracked();
                        column_row(&list.0, &list.1, name, kind)
                    },
                ))),
        )
}

/// A column: its fold chevron, its type badge and its name, ticked while
/// the map is coloured by it; a press colours by it, a press on the one
/// in use folds its legend.
fn column_row(wb: &Workbench, map: &Map, name: String, kind: CellMapColumnKind) -> View {
    let p = look::palette();
    let s = &map.0;
    let (colour, legend_open) = (s.colour, s.legend);
    let ty = match kind {
        CellMapColumnKind::Category => DataType::Cat,
        CellMapColumnKind::Number => DataType::Num,
    };
    let picked = {
        let name = name.clone();
        move || colour.with(|c| c.as_deref() == Some(name.as_str()))
    };
    let open = {
        let picked = picked.clone();
        move || picked() && legend_open.get()
    };
    let (fold, press) = ((wb.clone(), map.clone()), (wb.clone(), map.clone()));
    let (fold_name, press_name) = (name.clone(), name.clone());
    let head = tool_row()
        .h(move || px(look::row() + look::GAP_4))
        .mx(px(look::GAP_4))
        .px(px(look::PANE_PAD_X - look::GAP_4))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .test_id(&format!("cell-map-column-{name}"))
        .hover(move |s| s.bg(p.ink(look::LIST_HOVER)));
    let tick = picked.clone();
    let shows = open.clone();
    view()
        .child(
            look::selected_when(head, picked)
                .child(
                    look::chevron_button(open)
                        .label("Values".to_string())
                        .tooltip(look::tip("Values"))
                        .on_press(move || fold.1.set_colour(&fold.0, &fold_name)),
                )
                .child(
                    note(ty.word(), ty.badge_text())
                        .bg(ty.tint())
                        .px(px(look::GAP_4))
                        .rounded(px(look::CODE_RADIUS)),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(note(name, p.text).number_of_lines(1))
                        .on_press(move || press.1.set_colour(&press.0, &press_name)),
                )
                .child(dynamic(move || {
                    tick().then(|| {
                        crate::icons::icon("check", look::icon_small as fn() -> f32, p.muted)
                    })
                })),
        )
        .child(when(shows, {
            let map = map.clone();
            move || legend(&map)
        }))
}

/// The colouring's legend: a category's values with a dot and a count
/// each (pointing at one dims every other cell, a press hides or shows
/// its cells), or a number's colour bar between its 1st and 99th
/// percentiles.
fn legend(map: &Map) -> View {
    let p = look::palette();
    let s = &map.0;
    let (values, description, colour) = (s.values, s.description, s.colour);
    let (hidden, pointed) = (s.hidden, s.pointed);
    let saver = map.clone();
    view()
        .pl(px(look::PANE_PAD_X + 20.0))
        .pr(px(look::PANE_PAD_X))
        .pb(px(look::GAP_4))
        .test_id("cell-map-legend")
        .child(dynamic(move || {
            let values = values.get()?;
            let given = colour.with(|c| {
                description.with(|d| {
                    d.as_ref()
                        .zip(c.as_ref())
                        .and_then(|(d, c)| d.columns.iter().find(|col| &col.name == c))
                        .and_then(|col| col.colors.clone())
                })
            });
            match &*values {
                cells::Values::Number(n) => Some(colour_bar(n)),
                cells::Values::Category(c) => {
                    let light = legend_of(&values, given.as_deref(), false);
                    let dark = legend_of(&values, given.as_deref(), true);
                    let mut list = view().gap(px(0.0));
                    for (i, ((label, count, l), (_, _, d))) in
                        light.into_iter().zip(dark).enumerate()
                    {
                        let saver = saver.clone();
                        let off = {
                            let label = label.clone();
                            move || hidden.with(|h| h.contains(&label))
                        };
                        let off_text = off.clone();
                        let flip = label.clone();
                        list = list.child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(look::GAP_6))
                                .h(move || px(look::dense_row()))
                                .px(px(look::GAP_4))
                                .rounded(px(look::CONTROL_RADIUS))
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.ink(look::LIST_HOVER)))
                                .test_id(&format!("cell-map-value-{i}"))
                                .on_mouse_enter(move |_: &MouseEvent| pointed.set(Some(i as u32)))
                                .on_mouse_leave(move |_: &MouseEvent| {
                                    if pointed.get_untracked() == Some(i as u32) {
                                        pointed.set(None)
                                    }
                                })
                                .on_press(move || {
                                    hidden.update(|h| {
                                        if !h.remove(&flip) {
                                            h.insert(flip.clone());
                                        }
                                    });
                                    saver.save_soon();
                                })
                                .child(
                                    view()
                                        .size(px(8.0))
                                        .rounded_full()
                                        .flex_none()
                                        .bg(colour::adaptive(l, d))
                                        .style_when(off, |s| s.opacity(look::data::HIDDEN)),
                                )
                                .child(
                                    note(label, p.text)
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .number_of_lines(1)
                                        .text_color(
                                            move || if off_text() { p.muted } else { p.text },
                                        ),
                                )
                                .child(
                                    note(crate::images::mix::grouped(count), p.muted)
                                        .tabular_nums(),
                                ),
                        );
                    }
                    if c.missing > 0 {
                        list = list.child(missing_line(c.missing));
                    }
                    Some(list)
                }
            }
        }))
}

/// A number's colour bar, faint grey to teal, with the 1st and 99th
/// percentiles under its ends.
fn colour_bar(n: &cells::Numbers) -> View {
    let p = look::palette();
    const STOPS: usize = 32;
    let mut bar = view()
        .flex_row()
        .h(px(10.0))
        .rounded(px(look::CODE_RADIUS))
        .overflow_hidden()
        .mt(px(look::GAP_4));
    for i in 0..STOPS {
        let t = i as f64 / (STOPS - 1) as f64;
        bar = bar.child(view().flex_1().h_full().bg(colour::adaptive(
            colour::scale_at(t, false),
            colour::scale_at(t, true),
        )));
    }
    let mut out = view()
        .gap(px(look::GAP_2))
        .test_id("cell-map-colour-bar")
        .child(bar)
        .child(
            view()
                .flex_row()
                .child(note(cells::number_said(n.low), p.muted).tabular_nums())
                .child(view().flex_1())
                .child(note(cells::number_said(n.high), p.muted).tabular_nums()),
        )
        .child(note("1st to 99th percentile", p.faint));
    if n.missing > 0 {
        out = out.child(missing_line(n.missing));
    }
    out
}

fn missing_line(count: u64) -> View {
    let p = look::palette();
    view().pt(px(look::GAP_2)).child(note(
        format!("{} without a value", crate::images::mix::grouped(count)),
        p.muted,
    ))
}

/// The map's area: the map once it can show, else what it waits for.
fn area(wb: &Workbench, map: &Map) -> View {
    let s = &map.0;
    let (status, no_gpu) = (s.status, s.no_gpu);
    let showing = computed(move || status.get() == Status::Shown);
    let drawn = (wb.clone(), map.clone());
    let p = look::palette();
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .relative()
        .bg(p.bg)
        .child(when(
            move || showing.get(),
            move || surface(&drawn.0, &drawn.1),
        ))
        // The words over it: what the map waits for, or that the
        // graphics card hasn't answered (the map stays under them, so it
        // shows as soon as the card does).
        .child(dynamic(move || {
            let (title, line) = if showing.get() {
                if !no_gpu.get() {
                    return None;
                }
                (
                    "This Mac's graphics card didn't answer".to_string(),
                    "The map needs it to draw the cells.".to_string(),
                )
            } else {
                words(&status.get())
            };
            Some(
                look::empty_state(&title, &line, Vec::new())
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .bg(p.bg)
                    .test_id("cell-map-state"),
            )
        }))
}

/// What the map says while it can't show.
fn words(status: &Status) -> (String, String) {
    let grouped = crate::images::mix::grouped;
    match status {
        Status::Reading(Some(n)) => (
            format!(
                "Reading {} {}…",
                grouped(*n),
                if *n == 1 { "cell" } else { "cells" }
            ),
            String::new(),
        ),
        Status::Reading(None) => ("Reading the object…".into(), String::new()),
        Status::Waiting => (
            "Waiting for the session".into(),
            "It is running code. The map reads the object when the run finishes.".into(),
        ),
        Status::Ended => (
            "The session has ended".into(),
            "Start it again and run your code to see the map.".into(),
        ),
        Status::NoEmbedding => (
            "This object has no embedding yet".into(),
            "Run UMAP or t-SNE on it; the map shows after the run.".into(),
        ),
        Status::TooLarge(n) => (
            "This object has too many cells for the map".into(),
            format!(
                "It has {} cells; the map shows up to {}.",
                grouped(*n),
                grouped(sandhill_proto::CELLMAP_MAX_CELLS)
            ),
        ),
        Status::Failed(why) => ("Could not read the object".into(), why.clone()),
        Status::Shown => (String::new(), String::new()),
    }
}

/// No frame from the graphics card `after` the map has a size: the map
/// says so over itself, and looks again each second, so a card that
/// answers late (a window behind others, a locked screen) clears it.
fn watch_gpu(
    scene: std::sync::Arc<gpu::Scene>,
    no_gpu: Signal<bool>,
    live: Rc<Cell<bool>>,
    after: std::time::Duration,
) {
    set_timeout(after, move || {
        if !live.get() {
            return;
        }
        if scene.answered() {
            if no_gpu.get_untracked() {
                no_gpu.set(false);
            }
            return;
        }
        if !no_gpu.get_untracked() {
            no_gpu.set(true);
        }
        watch_gpu(scene, no_gpu, live, std::time::Duration::from_secs(1));
    });
}

/// The map itself, drawn by the graphics card, with the ring and tooltip
/// of the cell under the pointer over it.
fn surface(wb: &Workbench, map: &Map) -> impl IntoElement + use<> {
    let _ = wb;
    let s = &map.0;
    let (canvas, hover, drawn, keys, no_gpu) = (s.canvas, s.hover, s.drawn, s.keys, s.no_gpu);
    let root = element_ref();
    root.on_focus_in(move || keys.set(true));
    root.on_focus_out(move || keys.set(false));
    keys.set(false);
    cleanup(move || keys.set(false));
    bind_keys(map);
    follow_palette(map);
    // The graphics card is watched from the map's first size on (a map
    // with no room draws nothing to answer for).
    let live = Rc::new(Cell::new(true));
    let watching = Rc::new(Cell::new(false));
    {
        let ends = live.clone();
        cleanup(move || ends.set(false));
    }
    let scene = s.scene.clone();
    let look_map = map.clone();
    let spoken = map.clone();
    let (moves, leaves, wheel, pinch, grant, drag) = (
        map.clone(),
        map.clone(),
        map.clone(),
        map.clone(),
        map.clone(),
        map.clone(),
    );
    let start = Rc::new(Cell::new(None::<cells::MapView>));
    let start2 = start.clone();
    gpu::surface(
        s.scene.clone(),
        move || look_map.look(),
        || colour::background(dark()),
        move || drawn.get(),
    )
    .size_full()
    .element_ref(&root)
    .focusable(true)
    .test_id("cell-map-view")
    .accessible(true)
    .label(move || SharedString::from(spoken_label(&spoken)))
    .on_layout(move |bounds: &Bounds<Points>| {
        let size = (
            f64::from(bounds.size.width.0),
            f64::from(bounds.size.height.0),
        );
        let now = canvas.get_untracked();
        if (now.0 - size.0).abs() > 0.5 || (now.1 - size.1).abs() > 0.5 {
            canvas.set(size);
        }
        if size.0 >= 1.0 && size.1 >= 1.0 && !watching.replace(true) {
            watch_gpu(
                scene.clone(),
                no_gpu,
                live.clone(),
                std::time::Duration::from_secs(4),
            );
        }
    })
    // A click gives the map the keyboard (the arrows, ⌘0, ⌘+ and ⌘−).
    .on_press(move || root.focus())
    .on_mouse_move(move |e: &MouseEvent| {
        moves.point_at((f64::from(e.position.x.0), f64::from(e.position.y.0)))
    })
    .on_mouse_leave(move |_: &MouseEvent| {
        if leaves.0.hover.get_untracked().is_some() {
            leaves.0.hover.set(None)
        }
    })
    // A trackpad's two fingers (and a Magic Mouse) pan, as Apple's Maps
    // does; a mouse wheel and ⌘-scroll zoom about the pointer.
    .on_wheel(move |e: &WheelEvent| {
        wheel.0.wheels.set(wheel.0.wheels.get() + 1);
        let at = (f64::from(e.position.x.0), f64::from(e.position.y.0));
        match e.delta {
            WheelDelta::Points(d) if !e.modifiers.cmd && !e.modifiers.ctrl => {
                wheel.pan(f64::from(d.x.0), f64::from(d.y.0))
            }
            delta => {
                let dy = f64::from(delta.points(px(16.0)).y.0);
                wheel.zoom((-dy / 200.0).exp(), at)
            }
        }
    })
    .on_pinch(move |e: &PinchEvent| {
        pinch.0.pinches.set(pinch.0.pinches.get() + 1);
        let at = (f64::from(e.position.x.0), f64::from(e.position.y.0));
        pinch.zoom(1.0 + f64::from(e.delta.0), at)
    })
    // A drag pans, once the pointer moves.
    .claim_touches(TouchClaim::on_move())
    .keep_touches(true)
    .on_responder_grant(move |_: &ResponderEvent| {
        start.set(grant.fitted(false).map(|(_, view)| view))
    })
    .on_responder_move(move |e: &ResponderEvent| {
        if let Some(from) = start2.get() {
            drag.pan_from(
                from,
                f64::from(e.gesture.delta.x.0),
                f64::from(e.gesture.delta.y.0),
            );
        }
    })
    .child(dynamic({
        let map = map.clone();
        move || {
            let (cell, at) = hover.get()?;
            Some(pointed_cell(&map, cell, at))
        }
    }))
}

/// The arrows pan, ⌘0 fits, ⌘+ and ⌘− zoom, bound while the map has the
/// keyboard.
fn bind_keys(map: &Map) {
    use nsh_core::keymap::{OverFocused, When};
    let keys = map.0.keys;
    let map = map.clone();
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
        let held = KeyOptions {
            repeat: true,
            ..once
        };
        const STEP: f64 = 48.0;
        for (key, dx, dy) in [
            ("left", STEP, 0.0),
            ("right", -STEP, 0.0),
            ("up", 0.0, STEP),
            ("down", 0.0, -STEP),
        ] {
            let map = map.clone();
            on_key_with(key, held, move |_| map.pan(dx, dy));
        }
        let fits = map.clone();
        on_key_with("mod+0", once, move |_| fits.fit());
        for (key, factor) in [("mod+plus", 1.5), ("mod+minus", 1.0 / 1.5)] {
            let map = map.clone();
            on_key_with(key, held, move |_| {
                let (w, h) = map.0.canvas.get_untracked();
                map.zoom(factor, (w / 2.0, h / 2.0))
            });
        }
    });
}

/// Gives the graphics card the colouring's palette, again when the
/// appearance, the hidden values or the pointed one change.
fn follow_palette(map: &Map) {
    let s = &map.0;
    let (values, description, colour, hidden, pointed, drawn) = (
        s.values,
        s.description,
        s.colour,
        s.hidden,
        s.pointed,
        s.drawn,
    );
    let scene = s.scene.clone();
    effect(move || {
        let values = values.get();
        let given = colour.with(|c| {
            description.with(|d| {
                d.as_ref()
                    .zip(c.as_ref())
                    .and_then(|(d, c)| d.columns.iter().find(|col| &col.name == c))
                    .and_then(|col| col.colors.clone())
            })
        });
        let colours = palette(
            values.as_deref(),
            given.as_deref(),
            &hidden.get(),
            pointed.get(),
            dark(),
        );
        scene.set_palette(colours);
        untracked(|| drawn.update(|n| *n += 1));
    });
}

/// What VoiceOver says of the map: "Cell map of adata, 2,638 cells,
/// coloured by cell_type".
fn spoken_label(map: &Map) -> String {
    let s = &map.0;
    let cells = s
        .points
        .with(|p| p.as_ref().map(|p| p.len() as u64))
        .unwrap_or(0);
    let mut said = format!(
        "Cell map of {}, {} {}",
        map.name(),
        crate::images::mix::grouped(cells),
        if cells == 1 { "cell" } else { "cells" }
    );
    if let Some(c) = s.colour.get() {
        said.push_str(&format!(", coloured by {c}"));
    }
    said
}

/// The cell under the pointer: a thin ring around it in the text colour,
/// and a one-line tooltip with its name and value beside the pointer.
fn pointed_cell(map: &Map, cell: u32, at: (f64, f64)) -> View {
    let p = look::palette();
    let s = &map.0;
    let Some((fit, now)) = map.fitted(false) else {
        return view();
    };
    let Some(points) = s.points.get_untracked() else {
        return view();
    };
    let canvas = s.canvas.get_untracked();
    let [x, y] = points.xy[cell as usize];
    let (sx, sy) = now.to_screen((f64::from(x), f64::from(y)), canvas);
    let (dot, _) = cells::dots(points.drawn(), now.scale / fit.scale);
    let r = dot / 2.0 + 3.0;
    let (name, value) = map.said(cell);
    // The cell's colour, for the dot beside its value.
    let swatch = s.values.with_untracked(|v| {
        let v = v.as_ref()?;
        let key = v.key(cell as usize) as usize;
        let given = s.colour.with_untracked(|c| {
            s.description.with_untracked(|d| {
                d.as_ref()
                    .zip(c.as_ref())
                    .and_then(|(d, c)| d.columns.iter().find(|col| &col.name == c))
                    .and_then(|col| col.colors.clone())
            })
        });
        let empty = Default::default();
        let light = palette(Some(v), given.as_deref(), &empty, None, false);
        let dark = palette(Some(v), given.as_deref(), &empty, None, true);
        Some(colour::adaptive(*light.get(key)?, *dark.get(key)?))
    });
    // Beside the pointer, below and to the right; to the left near the
    // right edge, above near the bottom.
    let chars = name.chars().count() + value.as_ref().map_or(0, |v| v.chars().count() + 3);
    let width = 24.0 + chars as f64 * 7.2;
    let height = 26.0;
    let mut tx = at.0 + 14.0;
    if tx + width > canvas.0 - 4.0 {
        tx = (at.0 - 14.0 - width).max(4.0);
    }
    let mut ty = at.1 + 16.0;
    if ty + height > canvas.1 - 4.0 {
        ty = (at.1 - 16.0 - height).max(4.0);
    }
    let mut tip = look::float_on(view(), look::CONTROL_RADIUS)
        .absolute()
        .left(px(tx as f32))
        .top(px(ty as f32))
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .px(px(look::GAP_8))
        .py(px(look::GAP_4))
        .pointer_events(PointerEvents::None)
        .test_id("cell-map-tooltip")
        .child(
            text(name)
                .font_family(look::mono_family())
                .text_size(move || px(look::small()))
                .text_color(p.text)
                .number_of_lines(1),
        );
    if let Some(value) = value {
        if let Some(swatch) = swatch {
            tip = tip.child(view().size(px(8.0)).rounded_full().flex_none().bg(swatch));
        }
        tip = tip.child(
            text(value)
                .text_size(move || px(look::small()))
                .text_color(p.text)
                .tabular_nums()
                .number_of_lines(1),
        );
    }
    view()
        .absolute()
        .size_full()
        .pointer_events(PointerEvents::None)
        .child(
            view()
                .absolute()
                .left(px((sx - r) as f32))
                .top(px((sy - r) as f32))
                .size(px((2.0 * r) as f32))
                .rounded_full()
                .border_1()
                .border_color(p.text)
                .pointer_events(PointerEvents::None)
                .test_id("cell-map-ring"),
        )
        .child(tip)
}

/// The footer: what the map waits for at the left; the cells and the
/// embedding shown at the right.
fn footer(map: &Map) -> View {
    let p = look::palette();
    let s = &map.0;
    let (note_now, points, embedding, components) = (s.note, s.points, s.embedding, s.components);
    let grouped = crate::images::mix::grouped;
    tool_row()
        .min_h(px(0.0))
        .px(px(look::PANE_PAD_X))
        .my(px(look::GAP_4))
        .child(dynamic(move || {
            note_now
                .get()
                .map(|n| note(n, p.muted).number_of_lines(1).test_id("cell-map-note"))
        }))
        .child(view().flex_1())
        .child(dynamic(move || {
            let (cells, missing) =
                points.with(|p| p.as_ref().map(|p| (p.len() as u64, p.missing)))?;
            let name = embedding.get()?;
            let [a, b] = components.get();
            let mut said = format!(
                "{} {} · {} {a} and {b}",
                grouped(cells),
                if cells == 1 { "cell" } else { "cells" },
                cells::embedding_said(&name)
            );
            if missing > 0 {
                said.push_str(&format!(" · {} without a position", grouped(missing)));
            }
            Some(note(said, p.muted).tabular_nums().test_id("cell-map-shape"))
        }))
}

/// The map in a window of its own, as a table's Open in a New Window.
pub(super) fn pop_out(wb: &Workbench, map: &Map) {
    let p = look::palette();
    let open = map.0.detached;
    if open.get_untracked() {
        return;
    }
    open.set(true);
    let title = format!("{} · Cell Map", map.title());
    static IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = IDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let owner = wb.side.data.maps.owner;
    let (wb, map) = (wb.clone(), map.clone());
    let host = map.clone();
    let window = crate::screens::place(desktop::window())
        .id(format!("cell-map-{id}"))
        .title(title)
        .default_size(size(px(1040.0), px(720.0)))
        .on_open_change(move |_| {
            if owner.as_ref().is_some_and(Owner::is_live) {
                open.set(false);
            }
        })
        .content(move || {
            crate::screens::follow(&desktop::current_window());
            view()
                .size_full()
                .bg(p.bg)
                .text_color(p.text)
                .font_family(look::UI_FONT)
                .line_height(look::interface_line())
                .child(body(&wb, &map))
        });
    let handle = desktop::open_window(window);
    if handle.is_none() {
        open.set(false);
    }
    *host.0.window.borrow_mut() = handle;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_pairs_go_up_in_steps() {
        assert_eq!(component_pairs(2), vec![[1, 2]]);
        assert_eq!(component_pairs(3), vec![[1, 2], [1, 3], [2, 3]]);
        assert_eq!(component_pairs(50).len(), 10);
        assert_eq!(component_pairs(50).last(), Some(&[9, 10]));
    }

    #[test]
    fn the_maps_states_are_said_plainly() {
        assert_eq!(
            words(&Status::Reading(Some(2_000_000))).0,
            "Reading 2,000,000 cells…"
        );
        assert_eq!(words(&Status::Waiting).0, "Waiting for the session");
        assert_eq!(words(&Status::Ended).0, "The session has ended");
        assert_eq!(
            words(&Status::NoEmbedding).0,
            "This object has no embedding yet"
        );
    }
}
