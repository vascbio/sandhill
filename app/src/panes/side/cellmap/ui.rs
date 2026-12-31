//! The map tab's views: its tab in the explorer's row, its row of tools,
//! the Colour by panel with the legend, the map with the cell under the
//! pointer, the footer, and the map in a window of its own
//! (`docs/design/done/cell-map-plan.md`, 5.3, 5.4 and 5.7;
//! `docs/design/ui/cell-map/`).

use std::{cell::Cell, rc::Rc};

use nsh_core::element::desktop::{self, MenuItem, popup_menu, popup_menu_at};
use nsh_core::prelude::*;
use sandhill_proto::CellMapColumnKind;

use super::reads::Colouring;
use super::{Map, Maps, Status, cells, colour, genes, gpu, legend_of, palette, pick_ui, saving_ui};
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
        .child(footer(wb, map))
}

/// The row of tools, like the data explorer's: the panel's button, the
/// object's name with its state, the embedding menu; the lasso, Labels,
/// Fit, Save as Figure, Read Again and Open in a New Window at the right.
fn strip(wb: &Workbench, map: &Map) -> View {
    let p = look::palette();
    let s = &map.0;
    let (panel, ended, loading, trouble) = (s.panel, s.ended, s.loading, s.trouble);
    let (status, pending, detached) = (s.status, s.pending, s.detached);
    let menu_ref = element_ref();
    let (menu_wb, menu_map) = (wb.clone(), map.clone());
    let label_map = map.clone();
    let fits = map.clone();
    let (labels, named) = (s.labels, (wb.clone(), map.clone()));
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
                if ended.get() || trouble.get() || matches!(status.get(), Status::Failed(_)) {
                    p.err
                } else if loading.get()
                    || pending.with(|w| w.as_ref().is_some_and(|w| !w.failed && !w.brief))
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
        .child(pick_ui::lasso_button(map))
        .child(
            look::icon_button("cellmap.names", false, move || labels.get())
                .label("Write names on the map".to_string())
                .tooltip(look::tip("Write names on the map"))
                .test_id("cell-map-labels")
                .on_press(move || {
                    let on = !named.1.0.labels.get_untracked();
                    named.1.set_labels(&named.0, on)
                }),
        )
        .child(
            icon_action("fit", "Fit (⌘0)")
                .test_id("cell-map-fit")
                .on_press(move || fits.fit()),
        )
        .child(saving_ui::figure_button(wb, map))
        .child(
            icon_action("refresh", "Read again")
                .test_id("cell-map-refresh")
                .on_press(move || reload.1.look_again(&reload.0, true)),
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

/// A row of the panel's list.
#[derive(Clone, Debug, PartialEq)]
enum Row {
    Heading(&'static str),
    Column(String, CellMapColumnKind),
    /// A gene: its colouring, its name as people know it, and what tells
    /// it from others called the same.
    Gene(Colouring, String, Option<String>),
    Words(String),
}

/// The most genes the panel lists at once; more letters find the rest.
const MOST_GENES: usize = 50;

/// What the panel lists: the columns, with the genes shown last above
/// them; or, with something typed, the columns and genes it finds.
fn rows(map: &Map) -> Vec<Row> {
    let s = &map.0;
    let query = s.query.get();
    let needle = query.trim().to_lowercase();
    let matrix = s.matrix.get();
    let columns = s.description.with(|d| {
        let columns = d.iter().flat_map(|d| &d.columns);
        columns
            .filter(|c| c.name.to_lowercase().contains(&needle))
            .map(|c| Row::Column(c.name.clone(), c.kind))
            .collect::<Vec<_>>()
    });
    let mut rows = Vec::new();
    if needle.is_empty() {
        let recent = s.recent.get();
        if !recent.is_empty() {
            rows.push(Row::Heading("Genes"));
            rows.extend(recent.into_iter().map(|(colouring, said)| {
                let from = match &colouring {
                    Colouring::Gene { matrix: m, .. } if Some(m) != matrix.as_ref() => {
                        Some(genes::matrix_said(m))
                    }
                    _ => None,
                };
                Row::Gene(colouring, said, from)
            }));
            rows.push(Row::Heading("Columns"));
        }
        rows.extend(columns);
        return rows;
    }
    let Some(matrix) = matrix else {
        if columns.is_empty() {
            rows.push(Row::Words(format!(
                "No column has {} in its name",
                query.trim()
            )));
        }
        rows.extend(columns);
        return rows;
    };
    let found = s.genes.with(|genes| {
        let genes = genes.as_ref()?;
        let found = genes.find(&query, MOST_GENES);
        let row = |i: &usize| {
            let gene = genes.get(*i)?;
            let colouring = gene.colouring(&genes.matrix);
            Some(Row::Gene(colouring, gene.said().to_string(), gene.beside()))
        };
        let rows: Vec<Row> = found.genes.iter().filter_map(row).collect();
        Some((rows, found.more))
    });
    if !columns.is_empty() {
        rows.push(Row::Heading("Columns"));
        rows.extend(columns);
    }
    match found {
        None => rows.push(Row::Words("The genes' names are not read yet".into())),
        Some((found, more)) => {
            if !found.is_empty() {
                rows.push(Row::Heading("Genes"));
                rows.extend(found);
            }
            if more > 0 {
                let more = crate::images::mix::grouped(more as u64);
                rows.push(Row::Words(format!("{more} more; type more of the name")));
            }
        }
    }
    if rows.is_empty() {
        let (what, matrix) = (query.trim(), genes::matrix_said(&matrix));
        rows.push(Row::Words(format!(
            "No column or gene in {matrix} has {what} in its name"
        )));
    }
    rows
}

/// What Enter in the panel's field colours by: the gene or the column
/// called just that, else the first one listed.
fn best(map: &Map) -> Option<Colouring> {
    let s = &map.0;
    let query = s.query.get_untracked();
    let whole = query.trim().to_lowercase();
    if whole.is_empty() {
        return None;
    }
    let gene = s.genes.with_untracked(|genes| {
        let genes = genes.as_ref()?;
        Some(genes.named(&query)?.colouring(&genes.matrix))
    });
    let mut listed = untracked(|| rows(map))
        .into_iter()
        .filter_map(|row| match row {
            Row::Column(name, _) => Some(Colouring::Column { name }),
            Row::Gene(colouring, ..) => Some(colouring),
            Row::Heading(_) | Row::Words(_) => None,
        })
        .collect::<Vec<_>>();
    gene.or_else(|| {
        let named = |c: &Colouring| !c.is_gene() && c.name().to_lowercase() == whole;
        listed.iter().position(named).map(|i| listed.remove(i))
    })
    .or_else(|| (!listed.is_empty()).then(|| listed.remove(0)))
}

/// The panel at the left: a field that finds a column or a gene, where
/// the genes are read from, the genes shown last and the object's columns,
/// as the data explorer's Columns panel lists them; the one the map is
/// coloured by opens to its legend.
fn colour_panel(wb: &Workbench, map: &Map) -> View {
    let p = look::palette();
    let s = &map.0;
    let (description, query, panel, matrix) = (s.description, s.query, s.panel, s.matrix);
    let list = (wb.clone(), map.clone());
    let of = map.clone();
    let listed = computed(move || rows(&of));
    let enter = (wb.clone(), map.clone());
    view()
        .w(px(226.0))
        .max_w(relative(0.40))
        .flex_none()
        .min_h(px(0.0))
        .bg(crate::look::liquid::washed(p.panel))
        .test_id("cell-map-panel")
        .child(
            tool_row()
                .child(heading("Colour by"))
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
                .placeholder("Find column or gene")
                .test_id("cell-map-find")
                .value(move || query.get())
                .on_change(move |value: &str| query.set(value.into()))
                .submit_behavior(nsh_core::SubmitBehavior::Submit)
                .on_submit(move |_: &str| {
                    if let Some(colouring) = best(&enter.1) {
                        query.set(String::new());
                        if !enter.1.0.reads.borrow().shows(&colouring) {
                            enter.1.colour_by(&enter.0, colouring);
                        }
                    }
                }),
        )
        .child(matrix_button(wb, map))
        .child(dynamic(move || {
            let empty = description.with(|d| d.as_ref().is_some_and(|d| d.columns.is_empty()))
                && matrix.with(Option::is_none);
            empty.then(|| {
                note("This object has no columns to colour by.", p.muted).mx(px(look::PANE_PAD_X))
            })
        }))
        .child(
            scroll()
                .flex_1()
                .min_h(px(0.0))
                .child(view().pb(px(look::GAP_8)).child(each(
                    move || listed.get(),
                    |row| format!("{row:?}"),
                    move |item, _| {
                        let (wb, map) = &list;
                        match item.get_untracked() {
                            Row::Heading(words) => view()
                                .px(px(look::PANE_PAD_X))
                                .pt(px(look::GAP_8))
                                .pb(px(look::GAP_2))
                                .child(heading(words)),
                            Row::Words(words) => view()
                                .px(px(look::PANE_PAD_X))
                                .py(px(look::GAP_4))
                                .child(note(words, p.muted)),
                            Row::Column(name, kind) => {
                                let ty = match kind {
                                    CellMapColumnKind::Category => DataType::Cat,
                                    CellMapColumnKind::Number => DataType::Num,
                                };
                                let id = format!("cell-map-column-{name}");
                                let colouring = Colouring::column(&name);
                                colouring_row(wb, map, colouring, (ty, ty.word()), name, None)
                                    .test_id(&id)
                            }
                            Row::Gene(colouring, said, beside) => {
                                let id = format!("cell-map-gene-{said}");
                                let badge = (DataType::Num, "gene");
                                colouring_row(wb, map, colouring, badge, said, beside).test_id(&id)
                            }
                        }
                    },
                ))),
        )
}

fn heading(words: &str) -> Text {
    text(words.to_string())
        .text_size(move || px(look::group_heading()))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(look::palette().muted)
}

/// "Genes from raw ▾": the matrices of an object that has several, the
/// one its own tools plot from first.
fn matrix_button(wb: &Workbench, map: &Map) -> impl IntoElement + use<> {
    let s = &map.0;
    let (description, matrix) = (s.description, s.matrix);
    let anchor = element_ref();
    let several =
        computed(move || description.with(|d| d.as_ref().is_some_and(|d| d.matrices.len() > 1)));
    let (wb, map) = (wb.clone(), map.clone());
    dynamic(move || {
        let now = matrix.get().filter(|_| several.get())?;
        let (wb, map) = (wb.clone(), map.clone());
        let label = format!("Genes from {} ▾", genes::matrix_said(&now));
        Some(
            view()
                .flex_row()
                .px(px(look::PANE_PAD_X - look::GAP_8))
                .mb(px(look::GAP_4))
                .child(
                    action(label)
                        .test_id("cell-map-matrix")
                        .element_ref(&anchor)
                        .on_press(move || matrix_menu(&wb, &map, anchor)),
                ),
        )
    })
}

fn matrix_menu(wb: &Workbench, map: &Map, anchor: ElementRef) {
    let s = &map.0;
    let now = s.matrix.get_untracked();
    let items = s.description.with_untracked(|d| {
        let matrices = d.iter().flat_map(|d| &d.matrices);
        matrices
            .map(|m| {
                let (wb, map, matrix) = (wb.clone(), map.clone(), m.matrix.clone());
                let (said, genes) = (genes::matrix_said(&matrix), m.genes);
                let genes = crate::images::mix::grouped(genes);
                MenuItem::new(format!("{said} ({genes} genes)"))
                    .checked(now.as_ref() == Some(&matrix))
                    .on_select(move || map.set_matrix(&wb, matrix.clone()))
            })
            .collect()
    });
    menu_under(anchor, items);
}

/// A column or a gene: its fold chevron, its badge and its name, ticked
/// while the map is coloured by it, with the running mark while the map
/// waits for it; a press colours by it, a press on the one in use folds
/// its legend.
fn colouring_row(
    wb: &Workbench,
    map: &Map,
    colouring: Colouring,
    (ty, badge): (DataType, &str),
    said: String,
    beside: Option<String>,
) -> View {
    let p = look::palette();
    let s = &map.0;
    let (coloured, legend_open, pending) = (s.coloured, s.legend, s.pending);
    let mine = colouring.clone();
    let shown =
        computed(move || coloured.with(|c| c.as_ref().is_some_and(|c| c.colouring == mine)));
    let mine = colouring.clone();
    let waited = computed(move || {
        pending.with(|w| {
            let w = w.as_ref().filter(|w| !w.failed);
            w.is_some_and(|w| w.colouring.as_ref() == Some(&mine))
        })
    });
    let open = move || shown.get() && legend_open.get();
    let press = {
        let (wb, map) = (wb.clone(), map.clone());
        move || map.colour_by(&wb, colouring.clone())
    };
    let fold = press.clone();
    let head = tool_row()
        .h(move || px(look::row() + look::GAP_4))
        .mx(px(look::GAP_4))
        .px(px(look::PANE_PAD_X - look::GAP_4))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |s| s.bg(p.ink(look::LIST_HOVER)));
    view()
        .child(
            look::selected_when(head, move || shown.get())
                .child(
                    look::chevron_button(open)
                        .label("Values".to_string())
                        .tooltip(look::tip("Values"))
                        .on_press(fold),
                )
                .child(
                    note(badge, ty.badge_text())
                        .bg(ty.tint())
                        .px(px(look::GAP_4))
                        .rounded(px(look::CODE_RADIUS)),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex_row()
                        .items_center()
                        .gap(px(look::GAP_6))
                        .child(note(said, p.text).number_of_lines(1))
                        .child(beside.map(|b| {
                            note(b, p.muted)
                                .flex_1()
                                .min_w(px(0.0))
                                .number_of_lines(1)
                                .tabular_nums()
                        }))
                        .on_press(press),
                )
                .child(dynamic(move || {
                    if waited.get() {
                        let mark = look::motion::running_dot(look::icon_small());
                        return Some(view().child(mark));
                    }
                    shown.get().then(|| {
                        let size = look::icon_small as fn() -> f32;
                        view().child(crate::icons::icon("check", size, p.muted))
                    })
                })),
        )
        .child(when(open, {
            let map = map.clone();
            move || legend(&map)
        }))
}

/// The colouring's legend: a category's values with a dot and a count
/// each (pointing at one dims every other cell, a press hides or shows
/// its cells), or the colour bar of a number or a gene with its ends.
fn legend(map: &Map) -> View {
    let p = look::palette();
    let s = &map.0;
    let (values, coloured) = (s.values, s.coloured);
    let (hidden, pointed) = (s.hidden, s.pointed);
    let saver = map.clone();
    view()
        .pl(px(look::PANE_PAD_X + 20.0))
        .pr(px(look::PANE_PAD_X))
        .pb(px(look::GAP_4))
        .test_id("cell-map-legend")
        .child(dynamic(move || {
            let values = values.get()?;
            let shade = coloured.get()?;
            let given = shade.colours;
            match &*values {
                cells::Values::Number(n) => {
                    let from = match &shade.colouring {
                        Colouring::Gene { matrix, .. } => Some(genes::matrix_said(matrix)),
                        Colouring::Column { .. } => None,
                    };
                    Some(colour_bar(n, from))
                }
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

/// A number's colour bar, faint grey to teal, with the numbers of its ends
/// under them and what those are; for a gene also where it was read `from`
/// and how many cells have it.
fn colour_bar(n: &cells::Numbers, from: Option<String>) -> View {
    let p = look::palette();
    let grouped = crate::images::mix::grouped;
    let cells = n.values.len() as u64;
    let mut out = view().gap(px(look::GAP_2)).test_id("cell-map-colour-bar");
    if n.missing == cells {
        return out.child(note("No cell has a value", p.muted));
    }
    if n.ends == cells::Ends::Same {
        let same = cells::number_said(n.low);
        out = out.child(note(format!("{same} in every cell"), p.muted).tabular_nums());
    } else {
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
        let ends = match n.ends {
            cells::Ends::Percentiles => "1st to 99th percentile",
            _ => "Lowest to highest",
        };
        out = out
            .child(bar)
            .child(
                view()
                    .flex_row()
                    .child(note(cells::number_said(n.low), p.muted).tabular_nums())
                    .child(view().flex_1())
                    .child(note(cells::number_said(n.high), p.muted).tabular_nums()),
            )
            .child(note(ends, p.muted));
    }
    if let Some(from) = from {
        let above = format!("In {} of {} cells", grouped(n.above), grouped(cells));
        out = out
            .child(note(above, p.muted).tabular_nums())
            .child(note(format!("From {from}"), p.muted));
    }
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
    let waits = map.clone();
    let sends = (wb.clone(), map.clone());
    let saves = sends.clone();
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
        .child(when(move || showing.get(), move || waiting(&waits)))
        .child(when(
            move || showing.get(),
            move || pick_ui::send_popup(&sends.0, &sends.1),
        ))
        .child(when(
            move || showing.get(),
            move || saving_ui::figure_popup(&saves.0, &saves.1),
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

/// What was asked for and isn't on the map yet, or can't be: said at the
/// foot of the map, which keeps the colours it has. The × takes it back.
/// What there is to say of the cells picked is over it.
fn waiting(map: &Map) -> View {
    let p = look::palette();
    let pending = map.0.pending;
    let map = map.clone();
    view()
        .absolute()
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(look::GAP_12))
        .items_center()
        .gap(px(look::GAP_6))
        .pointer_events(PointerEvents::BoxNone)
        .child(pick_ui::said(&map))
        .child(dynamic(move || {
            let w = pending.get().filter(|w| !w.brief)?;
            let map = map.clone();
            let mark = if w.failed {
                look::dot(p.warn)
            } else {
                look::motion::running_dot(look::BUSY_DOT)
            };
            let close = look::close_button()
                .label("Keep the map as it is".to_string())
                .tooltip(look::tip("Keep the map as it is"))
                .test_id("cell-map-give-up")
                .on_press(move || map.give_up());
            Some(foot_note(Some(mark), w.words, close).test_id("cell-map-waiting"))
        }))
}

/// Words at the foot of the map, after their mark, with a × that takes
/// them away.
pub(super) fn foot_note(mark: Option<View>, words: String, close: View) -> View {
    look::float_on(view(), look::CONTROL_RADIUS)
        .max_w(relative(0.9))
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .pl(px(look::GAP_8))
        .pr(px(look::GAP_4))
        .py(px(look::GAP_2))
        .child(mark)
        .child(
            note(words, look::palette().text)
                .flex_shrink(1.0)
                .number_of_lines(3),
        )
        .child(close)
}

/// A category's names over the map, each at the middle of its cells, on a
/// little of the map's background so that they read over dots of any
/// colour. The pointer goes through them.
fn names_on_map(map: &Map) -> View {
    let p = look::palette();
    let s = &map.0;
    let (canvas, moving) = (s.canvas, s.moving);
    let of = map.clone();
    let placed = computed(move || {
        let Some((_, view)) = of.fitted(true).filter(|_| !moving.get()) else {
            return Vec::new();
        };
        let (dot, _) = of
            .look()
            .map(|look| (look.dot, look.alpha))
            .unwrap_or_default();
        of.names_at(view, canvas.get(), dot, name_size)
    });
    let ground = |dark| {
        let mut ground = colour::background(dark);
        ground[3] = 0.78;
        ground
    };
    view()
        .absolute()
        .size_full()
        .overflow_hidden()
        .pointer_events(PointerEvents::None)
        .test_id("cell-map-names")
        .child(each(
            move || placed.get(),
            |placed| placed.name.clone(),
            move |item, _| {
                let Placed {
                    name, size: (w, h), ..
                } = item.get_untracked();
                view()
                    .absolute()
                    .left(move || px(item.get().at.0 as f32))
                    .top(move || px(item.get().at.1 as f32))
                    .w(px(w as f32))
                    .h(px(h as f32))
                    .items_center()
                    .justify_center()
                    .rounded(px(look::CODE_RADIUS))
                    .bg(colour::adaptive(ground(false), ground(true)))
                    .test_id(&format!("cell-map-name-{name}"))
                    .child(
                        note(name, p.text)
                            .font_weight(FontWeight::MEDIUM)
                            .number_of_lines(1),
                    )
            },
        ))
}

/// A name as it goes on the map: its top left corner and its size.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Placed {
    pub name: String,
    pub at: (f64, f64),
    pub size: (f64, f64),
}

impl Map {
    /// The names on the map as they fit in a view of `size` points.
    pub(super) fn names_at(
        &self,
        view: cells::MapView,
        size: (f64, f64),
        dot: f64,
        room: impl Fn(&str) -> (f64, f64),
    ) -> Vec<Placed> {
        let s = &self.0;
        let Some(written) = s.written.get().filter(|_| s.labels.get()) else {
            return Vec::new();
        };
        // The hidden values are the column's that the cells are coloured by.
        let hides = s.coloured.with(|c| {
            let c = c.as_ref().map(|c| &c.colouring);
            c.is_some_and(|c| !c.is_gene() && c.name() == written.column)
        });
        let hidden = s.hidden;
        let gone = |label: &str| label.is_empty() || (hides && hidden.with(|h| h.contains(label)));
        let names = written.names.iter().enumerate();
        let names = names.filter(|(_, (label, ..))| !gone(label));
        let names = names.filter_map(|(label, (said, cells, middle))| {
            let cells::Middle { at: [x, y], reach } = (*middle)?;
            let reach = reach.map(|r| f64::from(r) * view.scale);
            let room = room(said);
            Some(cells::Name {
                label,
                at: view.to_screen((f64::from(x), f64::from(y)), size),
                size: room,
                cells: *cells,
                above: cells::name_above(room, (reach[0], reach[1]), dot),
            })
        });
        (cells::write_names(names.collect(), size).into_iter())
            .map(|(label, at)| {
                let name = written.names[label].0.clone();
                let size = room(&name);
                Placed { name, at, size }
            })
            .collect()
    }
}

/// The room a name takes on the map, a little more than its letters need.
fn name_size(name: &str) -> (f64, f64) {
    const MOST: f64 = 170.0;
    let em = f64::from(look::small());
    let pad = f64::from(look::GAP_4) * 2.0;
    ((letters(name) * em + pad).min(MOST), em * 1.5)
}

/// About how wide a name's letters are, for letters one point high.
pub(super) fn letters(name: &str) -> f64 {
    name.chars()
        .map(|c| match c {
            // Chinese, Japanese and Korean letters are as wide as tall.
            '\u{1100}'.. => 1.05,
            'A'..='Z' | 'm' | 'w' | '+' => 0.72,
            _ => 0.58,
        })
        .sum()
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
    let s = &map.0;
    let lasso = s.picking.lasso;
    let (canvas, hover, drawn, keys, no_gpu) = (s.canvas, s.hover, s.drawn, s.keys, s.no_gpu);
    let root = element_ref();
    root.on_focus_in(move || keys.set(true));
    root.on_focus_out(move || keys.set(false));
    keys.set(false);
    cleanup(move || keys.set(false));
    s.picking.view.set(Some(root));
    bind_keys(map);
    pick_ui::bind_escape(wb, map);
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
    // Where the button went down: a loop begins there, not where the
    // pointer was once it had moved.
    let down = Rc::new(Cell::new((0.0, 0.0)));
    let pressed = down.clone();
    let (ends, stops) = ((wb.clone(), map.clone()), map.clone());
    let place = |at: Point<Points>| (f64::from(at.x.0), f64::from(at.y.0));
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
    // A drag pans, once the pointer moves; with the lasso or its keys it
    // draws around cells.
    .cursor(move || {
        if lasso.get() {
            Cursor::Crosshair
        } else {
            Cursor::Default
        }
    })
    .claim_touches(TouchClaim::on_move().ask(move |asked: &ClaimRequest| {
        let (at, moved) = (asked.event.location, asked.event.gesture.delta);
        pressed.set(place(point(at.x - moved.x, at.y - moved.y)));
        asked.claim();
    }))
    .keep_touches(true)
    .on_responder_grant(move |e: &ResponderEvent| {
        if grant.begin_loop(down.get(), e.modifiers.shift, e.modifiers.alt) {
            grant.draw_loop(place(e.location));
            start.set(None);
        } else {
            start.set(grant.fitted(false).map(|(_, view)| view));
        }
    })
    .on_responder_release(move |_: &ResponderEvent| ends.1.end_loop(&ends.0))
    .on_responder_terminate(move |_: &ResponderEvent| stops.0.picking.drawing.set(None))
    .on_responder_move(move |e: &ResponderEvent| {
        if drag.is_drawing() {
            drag.draw_loop(place(e.location));
        } else if let Some(from) = start2.get() {
            drag.pan_from(
                from,
                f64::from(e.gesture.delta.x.0),
                f64::from(e.gesture.delta.y.0),
            );
        }
    })
    .child(names_on_map(map))
    .child(pick_ui::drawing(map))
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
    let (values, coloured, hidden, pointed, drawn) =
        (s.values, s.coloured, s.hidden, s.pointed, s.drawn);
    let scene = s.scene.clone();
    effect(move || {
        let values = values.get();
        let given = coloured.with(|c| c.as_ref().and_then(|c| c.colours.clone()));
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
    if let Some(c) = coloured_said(map) {
        said.push_str(&format!(", coloured by {c}"));
    }
    let picked = map
        .0
        .picking
        .pick
        .with(|p| p.as_ref().map(|p| p.cells.len()));
    if let Some(picked) = picked {
        said.push_str(&format!(", {} picked", crate::images::mix::grouped(picked)));
    }
    said
}

/// What colours the cells: "leiden", or "CD3E in raw".
fn coloured_said(map: &Map) -> Option<String> {
    map.0.coloured.with(|c| {
        let c = c.as_ref()?;
        Some(match &c.colouring {
            Colouring::Gene { matrix, .. } => {
                format!("{} in {}", c.said, genes::matrix_said(matrix))
            }
            Colouring::Column { .. } => c.said.clone(),
        })
    })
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
        let given = s
            .coloured
            .with_untracked(|c| c.as_ref().and_then(|c| c.colours.clone()));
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

/// The footer: the cells picked and what the map waits for at the left;
/// what colours it, the cells and the embedding shown at the right.
fn footer(wb: &Workbench, map: &Map) -> View {
    let p = look::palette();
    let s = &map.0;
    let (note_now, points, embedding, components) = (s.note, s.points, s.embedding, s.components);
    let grouped = crate::images::mix::grouped;
    let of = map.clone();
    let shape = move |said: String| {
        note(said, p.muted)
            .tabular_nums()
            .number_of_lines(1)
            .min_w(px(0.0))
            .test_id("cell-map-shape")
    };
    tool_row()
        // As tall without a pick's buttons, so that the map keeps its size
        // when there is one.
        .h(move || px(look::control_card() + look::GAP_4))
        .py(px(0.0))
        .px(px(look::PANE_PAD_X))
        .child(pick_ui::picked(wb, map))
        // The note gives way: how the map is coloured is always said.
        .child(view().flex_1().min_w(px(0.0)).child(dynamic(move || {
            note_now.get().map(|n| {
                let whole = look::tip(&n);
                let line = note(n, p.muted).number_of_lines(1);
                line.tooltip(whole).test_id("cell-map-note")
            })
        })))
        .child(dynamic(move || {
            let (cells, missing) =
                points.with(|p| p.as_ref().map(|p| (p.len() as u64, p.missing)))?;
            let name = embedding.get()?;
            let [a, b] = components.get();
            let colouring = coloured_said(&of);
            // Beside a pick, which says how many cells there are, and under
            // the menu that says where: only what isn't said there.
            if of.0.picking.pick.with(Option::is_some) {
                let said = colouring.map(|c| format!("Coloured by {c}"))?;
                return Some(shape(said));
            }
            let mut said = format!(
                "{} {} · {} {a} and {b}",
                grouped(cells),
                if cells == 1 { "cell" } else { "cells" },
                cells::embedding_said(&name)
            );
            if missing > 0 {
                said.push_str(&format!(" · {} without a position", grouped(missing)));
            }
            if let Some(colouring) = colouring {
                said = format!("Coloured by {colouring} · {said}");
            }
            Some(shape(said))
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
            look::liquid::follow_window(desktop::current_window().into());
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
