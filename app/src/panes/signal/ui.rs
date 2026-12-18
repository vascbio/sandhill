//! The Signal tab's views (`docs/design/done/genome-browser-plan.md`, section
//! 5; drawings `gene` and `step` in `docs/design/ui/genome-browser/`):
//! the title bar's tab; the bar with the field, the place, − and +,
//! Groups | Every sample and ⋯; the ruler, the tracks on one scale, Open
//! regions and Genes, drawn on nsh's canvas; the line and label under the
//! pointer; the footer. Phase 2 adds the Changed regions row, the band on
//! the region chosen and the list under the tracks (`list`).

use std::rc::Rc;

use nsh_core::element::desktop::{self, MenuItem, popup_menu, popup_menu_at};
use nsh_core::prelude::*;
use sandhill_proto::SignalGene;

use super::place::{self, Window};
use super::{Column, Described, Row, SignalTab, device_said};
use crate::icons::icon;
use crate::layout::Panel;
use crate::look::{self, palette};
use crate::workbench::Workbench;

/// The names' column at the left of every row.
pub(super) const LABEL_W: f32 = 150.0;
/// A group's track at most, and a sample's, in points.
const GROUP_MOST: f64 = 320.0;
const SAMPLE_MOST: f64 = 120.0;
/// A sample's track at least, so a large study still fits.
const SAMPLE_LEAST: f64 = 16.0;
/// Gene lanes, at most, before names overlap.
const GENE_LANES: usize = 3;

/// The Signal's tab after the Guide's: the wave and "Signal" with its ×
/// for the project in front, the wave alone in another project's capsule.
pub fn tab(wb: &Workbench, picked: bool) -> AnyElement {
    let wb = wb.clone();
    dynamic(move || {
        let s = wb.signal.inner();
        if !s.open.get() {
            return None;
        }
        let p = palette();
        let on = s.shown.get();
        // On the dark pill while in front (Q1496 B).
        let pill = picked && on;
        let mark = if pill {
            look::on_pill()
        } else if on {
            p.text
        } else {
            p.muted
        };
        let lead = icon("signal", look::icon, mark).into_element();
        let (show, close) = (wb.clone(), wb.clone());
        let t = if picked {
            look::tab_with_icon("Signal", on, Some(lead))
                .h(move || px(look::title_tab_h()))
                .pr(px(3.0))
                .child(
                    view()
                        .size(px(16.0))
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .hover(move |s| s.bg(look::tab_x_hover(pill)))
                        .focus_visible(|s| look::focus_ring(s).rounded_full())
                        .test_id("signal-close")
                        .tooltip(look::tip("Close the Signal"))
                        .on_press(move || close.close_signal())
                        .child(icon("close", look::icon_small, look::tab_x(pill))),
                )
        } else {
            view().flex_row().items_center().px(px(5.0)).child(lead)
        };
        Some(
            view()
                .flex_row()
                .items_center()
                .child((!picked).then(look::capsule_divider))
                .child(
                    t.test_id("signal-tab")
                        .tooltip(look::tip("Signal"))
                        .on_press(move || show.show_signal(None)),
                ),
        )
    })
    .into_element()
}

/// The Signal in the editor's place while its tab is in front.
pub fn view_in_editor(wb: &Workbench) -> View {
    let tab = wb.signal.clone();
    let s = tab.inner();
    let (shown, detached) = (s.shown, s.detached);
    let l = wb.layout;
    let wb = wb.clone();
    look::pane()
        .flex_1()
        .min_h(move || px(look::strip()))
        .test_id("signal")
        .style_when(
            move || !shown.get() || !l.visible(Panel::Editor),
            |s| s.hidden(),
        )
        .child(dynamic(move || {
            if !shown.get() {
                return view();
            }
            if detached.get() {
                let (wb, tab) = (wb.clone(), tab.clone());
                return view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_6))
                    .px(px(look::PANE_PAD_X))
                    .py(px(look::PANE_PAD_Y))
                    .child(
                        text("The Signal is open in its own window.")
                            .text_size(move || px(look::small()))
                            .text_color(palette().muted),
                    )
                    .child(
                        crate::window::button("Show Here", false)
                            .test_id("signal-show-here")
                            .on_press(move || show_here(&wb, &tab)),
                    );
            }
            body(&wb, &tab)
        }))
}

/// The tab's body: the bar, the tracks, the footer.
fn body(wb: &Workbench, tab: &SignalTab) -> View {
    let s = tab.inner();
    let described = s.described;
    let (shown_wb, shown_tab) = (wb.clone(), tab.clone());
    bind_keys(wb, tab);
    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .child(bar(wb, tab))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .child(dynamic(move || match described.get() {
                    Described::Ready(_) => tracks(&shown_wb, &shown_tab),
                    Described::Reading | Described::Idle => quiet("Reading the tracks…", false),
                    Described::Failed(error) => quiet(&error, true),
                })),
        )
        .child(dynamic({
            let (wb, tab) = (wb.clone(), tab.clone());
            move || {
                matches!(described.get(), Described::Ready(_))
                    .then(|| super::list::list_area(&wb, &tab))
            }
        }))
        .child(footer(wb, tab))
        .child(dropdown(wb, tab))
        .child(super::copy::review_card(wb, tab))
}

fn quiet(said: &str, failed: bool) -> View {
    let p = palette();
    view()
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .child(
            text(said.to_string())
                .text_size(move || px(look::small()))
                .text_color(if failed { p.err } else { p.muted })
                .select_text(),
        )
}

/// ← and → move a third of a screen, ⌘F goes to the field, while the tab
/// shows; Escape leaves the field.
fn bind_keys(wb: &Workbench, tab: &SignalTab) {
    use nsh_core::keymap::When;
    let held = KeyOptions {
        when: When::NotEditing,
        repeat: true,
        ..Default::default()
    };
    for (key, third) in [("left", -1.0), ("right", 1.0)] {
        let tab = tab.clone();
        on_key_with(key, held, move |_| {
            let width = tab.inner().area.get_untracked().0;
            tab.pan_points(third * width / 3.0);
        });
    }
    // ↑ and ↓ step through the changed regions, giving way to a focused
    // view's own (the Terminal's, a tree's). While the list's table has
    // the keyboard, and no input or other view in the window has it,
    // they come before the table's own, so one press is one step and the
    // table's row follows the region chosen.
    for (key, by) in [("up", -1i64), ("down", 1)] {
        let (tab, wb) = (tab.clone(), wb.clone());
        on_key_with(key, held, move |_| tab.step(&wb, by));
    }
    let changes = &tab.inner().changes;
    let (table_keys, in_table) = (changes.table_keys, changes.in_table);
    let focus = use_context::<crate::panes::side::data::WindowFocus>();
    let (step_wb, step_tab) = (wb.clone(), tab.clone());
    effect(move || {
        let elsewhere = focus.is_some_and(|f| f.0.get()) && !in_table.get();
        if !table_keys.get() || elsewhere {
            return;
        }
        for (key, by) in [("up", -1i64), ("down", 1)] {
            let (tab, wb) = (step_tab.clone(), step_wb.clone());
            on_key_with(
                key,
                KeyOptions {
                    over_focused: nsh_core::keymap::OverFocused::Always,
                    ..held
                },
                move |_| tab.step(&wb, by),
            );
        }
    });
    let field = tab.inner().field;
    on_key_with(
        "mod+f",
        KeyOptions {
            when: When::Always,
            ..Default::default()
        },
        move |_| field.focus(),
    );
    let s = tab.inner();
    let (editing, found) = (s.editing, s.found);
    on_key_with(
        "escape",
        KeyOptions {
            when: When::Always,
            pass_through: true,
            ..Default::default()
        },
        move |_| {
            if editing.get_untracked() {
                found.set(Vec::new());
                field.blur();
            }
        },
    );
}

/// The bar: the field, the place and its width, − and +, the spinner
/// while a read waits, Groups | Every sample and ⋯.
fn bar(wb: &Workbench, tab: &SignalTab) -> View {
    let p = palette();
    let s = tab.inner();
    let (text_now, field, editing, window, waiting, every) =
        (s.text, s.field, s.editing, s.window, s.waiting, s.every);
    let gene_more = s.gene_more;
    let (change_wb, change_tab) = (wb.clone(), tab.clone());
    let (submit_wb, submit_tab) = (wb.clone(), tab.clone());
    let (out, zoom_in) = (tab.clone(), tab.clone());
    let menu_ref = element_ref();
    let (menu_wb, menu_tab) = (wb.clone(), tab.clone());
    let input = nsh_core::element::input()
        .flex_1()
        .text_size(move || px(look::small()))
        .placeholder("Gene or place")
        .select_text_on_focus(true)
        .element_ref(&field)
        .test_id("signal-field")
        .value(move || text_now.get())
        .on_change(move |value: &str| {
            change_tab.inner().text.set(value.to_string());
            change_tab.inner().field_note.set(None);
            change_tab.suggest(&change_wb, value.to_string());
        })
        .on_submit(move |_: &str| submit_tab.go_to_typed(&submit_wb));
    field.on_focus_in(move || editing.set(true));
    field.on_focus_out(move || editing.set(false));
    let search = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .w(px(220.0))
        .flex_none()
        .h(move || px(look::control_card()))
        .px(px(look::GAP_8))
        .bg(p.cap_bg);
    // KokonutUI's field on the field's frame: its edge, and a darker edge
    // and a faint halo while it edits (Juanjose, 2026-12-18, Q1498 B).
    let search = look::field_frame(search)
        .child(icon("search", look::icon, p.muted))
        .child(input);
    let mode = |label: &'static str, on: bool, id: &'static str| {
        view()
            .test_id(id)
            .rounded_full()
            .focus_visible(look::focus_ring)
            .on_press(move || every.set(on))
            .child(dynamic(move || look::tab(label, every.get() == on)))
    };
    crate::window::editor_bar_row()
        .test_id("signal-bar")
        .gap(px(look::GAP_8))
        .child(search)
        .child(dynamic(move || {
            let w = window.get()?;
            Some(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_6))
                    .flex_shrink(1.0)
                    .min_w(px(0.0))
                    .child(
                        text(w.said())
                            .text_size(move || px(look::small()))
                            .tabular_nums()
                            .number_of_lines(1)
                            .select_text()
                            .test_id("signal-place"),
                    )
                    .child(
                        text(place::width_said(w.width))
                            .text_size(move || px(look::small()))
                            .text_color(p.muted)
                            .number_of_lines(1),
                    )
                    // After a gene search, how many of its changed regions
                    // lie farther away, while its window is in view; the
                    // first to give way in a crowded bar (2026-12-14).
                    .children(
                        gene_more
                            .get()
                            .filter(|(at, _)| at.same_as(&w))
                            .map(|(_, said)| {
                                text(said)
                                    .text_size(move || px(look::small()))
                                    .text_color(p.muted)
                                    .number_of_lines(1)
                                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                                    .flex_shrink(1.0)
                                    .min_w(px(0.0))
                                    .test_id("signal-gene-more")
                            }),
                    ),
            )
        }))
        .child(
            crate::viewers::bar_button(None, "−")
                .tooltip(look::tip("Zoom out"))
                .test_id("signal-zoom-out")
                .on_press(move || out.zoom(2.0, 0.5)),
        )
        .child(
            crate::viewers::bar_button(None, "+")
                .tooltip(look::tip("Zoom in"))
                .test_id("signal-zoom-in")
                .on_press(move || zoom_in.zoom(0.5, 0.5)),
        )
        .child(dynamic(move || {
            waiting.get().then(|| {
                // How long it has waited, from 3 seconds (Q1294).
                let since = crate::workbench::now_ms();
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_4))
                    .test_id("signal-waiting")
                    .child(look::motion::spinner(look::icon_small))
                    .child(
                        look::motion::wait_time_since(move || Some(since), |t| t)
                            .text_size(move || px(look::small()))
                            .text_color(palette().muted),
                    )
            })
        }))
        .child(view().flex_1())
        .child(
            look::capsule(look::tab_track())
                .flex_none()
                .child(mode("Groups", false, "signal-groups"))
                .child(mode("Every sample", true, "signal-every")),
        )
        .child(save_button(wb, tab))
        .child(dynamic(move || {
            // Shown in its own window: no ⋯ there.
            let (wb, tab) = (menu_wb.clone(), menu_tab.clone());
            Some(
                look::icon_button("more", false, || false)
                    .label("More".to_string())
                    .tooltip(look::tip("More"))
                    .element_ref(&menu_ref)
                    .test_id("signal-more")
                    .on_press(move || more_menu(&wb, &tab, menu_ref)),
            )
        }))
        .child(dynamic(move || {
            let _ = editing.get();
            None::<View>
        }))
}

/// Save as Figure…: R draws the stretch on screen, kept with Find changed
/// regions and opened in the plot window (phase 3). Dimmed until the step
/// has run, and while a figure draws.
fn save_button(wb: &Workbench, tab: &SignalTab) -> View {
    let (wb, tab) = (wb.clone(), tab.clone());
    view().flex_none().child(dynamic(move || {
        let blocked = wb.signal_figure_blocked();
        let drawing = matches!(
            tab.inner().saving.get(),
            Some(
                crate::quick::guided::signal_figures::Saving::Drawing(_)
                    | crate::quick::guided::signal_figures::Saving::Waiting(_)
            )
        );
        let ready = blocked.is_none() && !drawing && tab.inner().window.get().is_some();
        let (save_wb, save_tab) = (wb.clone(), tab.clone());
        let button = crate::window::button("Save as Figure…", false)
            .test_id("signal-save-figure")
            .label("Save as Figure".to_string())
            .on_press(move || {
                if let Some(view) = save_tab.saved_view(&save_wb) {
                    save_wb.signal_save_figure(view);
                }
            });
        let button = if ready {
            button
        } else {
            button.opacity(0.5).disabled(true)
        };
        Some(match blocked {
            Some(why) => button.tooltip(look::tip(why)),
            None => button,
        })
    }))
}

/// ⋯: Open in a New Window, Copy the Place and Copy the Tracks to This
/// Mac (phase 4).
fn more_menu(wb: &Workbench, tab: &SignalTab, anchor: ElementRef) {
    let (pop_wb, pop_tab, copy_tab) = (wb.clone(), tab.clone(), tab.clone());
    let mut items = Vec::new();
    if !tab.inner().detached.get_untracked() {
        items.push(
            MenuItem::new("Open in a New Window").on_select(move || pop_out(&pop_wb, &pop_tab)),
        );
    }
    items.push(MenuItem::new("Copy the Place").on_select(move || {
        if let Some(w) = copy_tab.inner().window.get_untracked() {
            drop(set_clipboard_text(w.said()));
        }
    }));
    if let Some(d) = tab.description_untracked() {
        let (tracks_wb, tracks_tab) = (wb.clone(), tab.clone());
        items.push(
            MenuItem::new(super::copy::menu_label(&d))
                .on_select(move || tracks_tab.copy_review(&tracks_wb)),
        );
    }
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

/// The genes found for what is typed, under the field; ↵ goes to the
/// first. "No gene named KLK33" when none is.
fn dropdown(wb: &Workbench, tab: &SignalTab) -> View {
    let p = palette();
    let s = tab.inner();
    let (found, note, editing) = (s.found, s.field_note, s.editing);
    let (wb, tab) = (wb.clone(), tab.clone());
    view()
        .absolute()
        .top(move || px(look::side_bar() + 2.0))
        .left(px(look::PANE_PAD_X))
        .w(px(320.0))
        .child(dynamic(move || {
            if let Some(note) = note.get() {
                return Some(
                    look::popup_surface()
                        .px(px(look::GAP_8))
                        .py(px(look::GAP_6))
                        .test_id("signal-field-note")
                        .child(
                            text(note)
                                .text_size(move || px(look::small()))
                                .text_color(p.err),
                        ),
                );
            }
            let list = found.get();
            if list.is_empty() || !editing.get() {
                return None;
            }
            let mut menu = look::menu().test_id("signal-found");
            for gene in list {
                let (go_tab, go_wb, field) = (tab.clone(), wb.clone(), tab.inner().field);
                let said = format!(
                    "{}  {}",
                    gene.name,
                    place::place_said(&gene.chromosome, gene.start, gene.end)
                );
                menu = menu.child(
                    look::menu_row(None, &said, None, false)
                        .test_id(&format!("signal-found-{}", gene.name))
                        .on_press(move || {
                            go_tab.go_to_gene(&go_wb, &gene);
                            field.blur();
                        }),
                );
            }
            let _ = &wb;
            Some(menu)
        }))
}

/// The ruler and the tracks, Open regions and Genes under them, with the
/// line and label under the pointer.
fn tracks(wb: &Workbench, tab: &SignalTab) -> View {
    let s = tab.inner();
    let (area, window, pointer) = (s.area, s.window, s.pointer);
    let rows_wb = wb.clone();
    let rows_tab = tab.clone();
    let rows = computed(move || rows_tab.rows(&rows_wb));
    // Every row's columns in view, worked out once a picture.
    let drawn_tab = tab.clone();
    let drawn = computed(move || {
        let (width, _) = area.get();
        let Some(w) = window.get() else {
            return Drawn::default();
        };
        let list = rows.get();
        let columns: Vec<Vec<Column>> = list
            .iter()
            .map(|row| drawn_tab.columns(row, &w, width))
            .collect();
        let highest = list
            .iter()
            .zip(&columns)
            .filter(|(row, _)| !row.faint)
            .flat_map(|(_, cs)| cs.iter())
            .filter(|c| c.to > w.start && c.from < w.end() && !c.mean.is_nan())
            .map(|c| f64::from(c.mean))
            .fold(0.0, f64::max);
        Drawn {
            window: Some(w),
            columns: Rc::new(columns),
            top: place::scale_top(highest),
        }
    });
    let (grant_tab, move_tab, release_tab, end_tab) =
        (tab.clone(), tab.clone(), tab.clone(), tab.clone());
    let (wheel_tab, pinch_tab, hover_tab, leave_tab) =
        (tab.clone(), tab.clone(), tab.clone(), tab.clone());
    let start = Rc::new(std::cell::RefCell::new(None::<Window>));
    let start2 = start.clone();
    let body_tab = tab.clone();
    let label_tab = tab.clone();
    let room = computed(move || area.get().1.round() as i64);
    let listed = s.changes.listed;
    let has_changed = computed(move || matches!(listed.get(), super::changed::Listed::Ready(_)));
    let stack_wb = wb.clone();
    let lanes_tab = tab.clone();
    let lanes = computed(move || {
        let Some(w) = window.get() else { return 1 };
        let width = area.get().0;
        gene_lanes(&lanes_tab.genes_in_view(&w), &w, width).1
    });
    let line_area = area;
    let rows_view = view()
        .relative()
        .w_full()
        .on_mouse_move(move |e: &MouseEvent| {
            let x = f64::from(e.position.x.0 - LABEL_W);
            let width = hover_tab.inner().area.get_untracked().0;
            hover_tab
                .inner()
                .pointer
                .set((x >= 0.0 && x <= width).then_some(x));
        })
        .on_mouse_leave(move |_: &MouseEvent| leave_tab.inner().pointer.set(None))
        // Two fingers on a trackpad move sideways; a mouse wheel and
        // ⌘-scroll zoom about the pointer.
        .on_wheel(move |e: &WheelEvent| {
            let x = f64::from(e.position.x.0 - LABEL_W);
            let width = wheel_tab.inner().area.get_untracked().0.max(1.0);
            match e.delta {
                WheelDelta::Points(d) if !e.modifiers.cmd && !e.modifiers.ctrl => {
                    let (dx, dy) = (f64::from(d.x.0), f64::from(d.y.0));
                    if dx.abs() > dy.abs() {
                        wheel_tab.pan_points(-dx);
                    }
                }
                delta => {
                    let dy = f64::from(delta.points(px(16.0)).y.0);
                    wheel_tab.zoom((dy / 200.0).exp(), (x / width).clamp(0.0, 1.0));
                }
            }
        })
        .on_pinch(move |e: &PinchEvent| {
            let x = f64::from(e.position.x.0 - LABEL_W);
            let width = pinch_tab.inner().area.get_untracked().0.max(1.0);
            let factor = 1.0 / (1.0 + f64::from(e.delta.0)).max(0.05);
            pinch_tab.zoom(factor, (x / width).clamp(0.0, 1.0));
        })
        // A drag moves the tracks, once the pointer moves.
        .claim_touches(TouchClaim::on_move())
        .keep_touches(true)
        .on_responder_grant(move |_: &ResponderEvent| {
            *start.borrow_mut() = grant_tab.inner().window.get_untracked();
            grant_tab.inner().dragging.set(true);
        })
        .on_responder_move(move |e: &ResponderEvent| {
            if let Some(from) = start2.borrow().clone() {
                let width = move_tab.inner().area.get_untracked().0.max(1.0);
                let bases = -f64::from(e.gesture.delta.x.0) * from.width / width;
                move_tab.pan_from(&from, bases);
            }
        })
        .on_responder_release(move |_: &ResponderEvent| release_tab.inner().dragging.set(false))
        .on_responder_terminate(move |_: &ResponderEvent| end_tab.inner().dragging.set(false))
        // Made again as the rows, the room or the genes' lanes change: a
        // tab opened behind another is measured once it shows.
        .child(dynamic(move || {
            let list = rows.get();
            let total = room.get() as f64;
            let changed = has_changed.get();
            Some(stack(
                &stack_wb,
                &body_tab,
                &list,
                total,
                (lanes.get(), changed),
                drawn,
            ))
        }))
        // The band on the changed region chosen.
        .child(super::list::band(tab))
        // The line down every row under the pointer.
        .child(dynamic(move || {
            let x = pointer.get()?;
            let _ = line_area.get();
            Some(
                view()
                    .absolute()
                    .top(px(0.0))
                    .bottom(px(0.0))
                    .left(px(LABEL_W + x as f32))
                    .w(px(1.0))
                    .bg(palette().ink(45.0))
                    .pointer_events(PointerEvents::None),
            )
        }))
        .child(dynamic(move || pointer_label(&label_tab, rows, drawn)));
    // The room the rows share, measured; the rows take what they need of
    // it, and the line under the pointer stops at the last.
    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .overflow_hidden()
        .test_id("signal-tracks")
        .on_layout(move |bounds: &Bounds<Points>| {
            let size = (
                f64::from(bounds.size.width.0 - LABEL_W).max(0.0),
                f64::from(bounds.size.height.0),
            );
            let now = area.get_untracked();
            if (now.0 - size.0).abs() > 0.5 || (now.1 - size.1).abs() > 0.5 {
                area.set(size);
            }
        })
        .child(rows_view)
}

/// Every row's columns in view and the one scale.
#[derive(Clone, Default)]
struct Drawn {
    window: Option<Window>,
    columns: Rc<Vec<Vec<Column>>>,
    top: f64,
}

impl PartialEq for Drawn {
    fn eq(&self, other: &Self) -> bool {
        self.window == other.window
            && Rc::ptr_eq(&self.columns, &other.columns)
            && self.top == other.top
    }
}

/// The rows' heights: the ruler, the tracks sharing what is left (a
/// group's twice a sample's), Open regions and Genes; `changed` is the
/// Changed regions row's, none before Find changed regions has run.
fn heights(total: f64, rows: &[Row], gene_lanes: usize, changed: f64) -> (f64, Vec<f64>, f64, f64) {
    let ruler = f64::from(look::row());
    let regions = f64::from(look::row());
    let genes = f64::from(look::row()) * (0.9 + 0.8 * gene_lanes.max(1) as f64);
    let left = (total - ruler - regions - changed - genes - 4.0).max(60.0);
    let units: f64 = rows
        .iter()
        .map(|r| if r.group_row { 2.0 } else { 1.0 })
        .sum::<f64>()
        .max(1.0);
    let unit = left / units;
    let tracks = rows
        .iter()
        .map(|r| {
            if r.group_row {
                (unit * 2.0).clamp(SAMPLE_LEAST * 2.0, GROUP_MOST)
            } else {
                unit.clamp(SAMPLE_LEAST, SAMPLE_MOST)
            }
        })
        .collect();
    (ruler, tracks, regions, genes)
}

/// The rows, top to bottom; Changed regions once Find changed regions
/// has run.
fn stack(
    wb: &Workbench,
    tab: &SignalTab,
    rows: &[Row],
    total: f64,
    (lanes, changed): (usize, bool),
    drawn: Memo<Drawn>,
) -> View {
    let s = tab.inner();
    let changed_h = if changed {
        super::list::changed_row_height()
    } else {
        0.0
    };
    let (ruler_h, track_h, regions_h, genes_h) = heights(total, rows, lanes, changed_h);
    s.rows_shown.set(rows.len());
    let mut column = view().w_full().child(ruler(tab, ruler_h));
    for (at, (row, h)) in rows.iter().zip(track_h).enumerate() {
        column = column.child(track(tab, row.clone(), at, h, drawn));
    }
    column
        .child(regions_row(tab, regions_h))
        .child(changed.then(|| super::list::changed_row(wb, tab, changed_h)))
        .child(genes_row(tab, genes_h))
}

/// The names' column of a row.
pub(super) fn label_cell(h: f64) -> View {
    view()
        .w(px(LABEL_W))
        .flex_none()
        .h(px(h as f32))
        .px(px(look::PANE_PAD_X))
        .border_r(px(look::HAIRLINE))
        .border_r_color(palette().line)
        .relative()
}

pub(super) fn row_frame(h: f64, test: &str) -> View {
    view()
        .flex_row()
        .w_full()
        .h(px(h as f32))
        .flex_none()
        .border_b(px(look::HAIRLINE))
        .border_b_color(palette().line)
        .test_id(test)
}

/// The ruler: the chromosome's name at the left, round places along it.
fn ruler(tab: &SignalTab, h: f64) -> View {
    let p = palette();
    let s = tab.inner();
    let (window, area) = (s.window, s.area);
    let name = dynamic(move || {
        let w = window.get()?;
        Some(
            text(w.chromosome)
                .text_size(move || px(look::small()))
                .number_of_lines(1)
                .absolute()
                .bottom(px(look::GAP_4))
                .left(px(look::PANE_PAD_X)),
        )
    });
    let marks = canvas(move || {
        let Some(w) = window.get() else {
            return Painter::new();
        };
        let width = area.get().0;
        let line = colour_now(p.ink(30.0));
        let step = place::ruler_step(w.width / width.max(1.0), 110.0);
        let minor = step / 5.0;
        let mut paint = Painter::new().fill_color(line);
        for at in place::ruler_marks(w.start, w.end(), minor) {
            let x = ((at - w.start) / w.width * width) as f32;
            let major = (at / step).round() * step == at;
            let tall = if major { 7.0 } else { 3.0 };
            paint = paint.fill_rect(x, h as f32 - tall, 1.0, tall);
        }
        paint
    })
    .absolute()
    .top(px(0.0))
    .left(px(0.0))
    .size_full()
    .pointer_events(PointerEvents::None);
    let numbers = dynamic(move || {
        let w = window.get()?;
        let width = area.get().0;
        let step = place::ruler_step(w.width / width.max(1.0), 110.0);
        let mut layer = view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .pointer_events(PointerEvents::None);
        for at in place::ruler_marks(w.start, w.end(), step) {
            let said = place::grouped(at as u64);
            // Centred over the mark, at about the small size's digit width.
            let half = said.chars().count() as f32 * look::small() * 0.3;
            let x = ((at - w.start) / w.width * width) as f32 - half;
            // A number that would be cut at either edge is left out.
            if x < 0.0 || x + 2.0 * half > width as f32 {
                continue;
            }
            layer = layer.child(
                text(said)
                    .text_size(move || px(look::small()))
                    .text_color(p.muted)
                    .tabular_nums()
                    .number_of_lines(1)
                    .absolute()
                    .top(px(look::GAP_4))
                    .left(px(x)),
            );
        }
        Some(layer)
    });
    row_frame(h, "signal-ruler")
        .child(label_cell(h).child(name))
        .child(
            view()
                .flex_1()
                .relative()
                .overflow_hidden()
                .child(marks)
                .child(numbers),
        )
}

/// One track: its name, the scale at the left, the signal as filled
/// columns on the one scale.
fn track(tab: &SignalTab, row: Row, at: usize, h: f64, drawn: Memo<Drawn>) -> View {
    let p = palette();
    let s = tab.inner();
    let (area, away) = (s.area, s.away);
    let colour = row.colour;
    let bold = row.group_row;
    let faint = row.faint;
    // Room on the right for the scale's numbers: a long name (ENCODE's
    // GM12878_CTCF_rep1 in Every sample) ends in "…" before them.
    let name = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .mt(px(look::GAP_4))
        .pr(px(look::GAP_12 * 2.0))
        .min_w(px(0.0))
        .child(
            look::dot(colour)
                .flex_none()
                .opacity(if faint { 0.4 } else { 1.0 }),
        )
        .child(
            text(row.name.clone())
                .text_size(move || px(look::label()))
                .font_weight(if bold {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if faint { p.muted } else { p.text })
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .min_w(px(0.0))
                .flex_shrink(1.0),
        );
    let under = row.under.clone().filter(|_| h >= 40.0).map(|said| {
        text(said)
            .text_size(move || px(look::small()))
            .text_color(p.muted)
            .number_of_lines(1)
            .ml(px(look::GAP_12 + 2.0))
    });
    let scale = dynamic(move || {
        let top = drawn.get().top;
        Some(
            view()
                .absolute()
                .top(px(look::GAP_2))
                .bottom(px(look::GAP_2))
                .right(px(look::GAP_4))
                .justify_between()
                .items_end()
                .child(
                    text(place::scale_said(top))
                        .text_size(move || px(look::small()))
                        .text_color(p.muted)
                        .tabular_nums(),
                )
                .child(
                    text("0")
                        .text_size(move || px(look::small()))
                        .text_color(p.muted),
                ),
        )
    });
    let spoken = format!("{}, signal track", row.name);
    let draw_tab = tab.clone();
    let signal_canvas = canvas(move || {
        let d = drawn.get();
        let Some(w) = d.window.as_ref() else {
            return Painter::new();
        };
        let width = area.get().0;
        let Some(columns) = d.columns.get(at) else {
            return Painter::new();
        };
        draw_tab.inner().drawn.set(draw_tab.inner().drawn.get() + 1);
        let alpha = if faint {
            0.3
        } else if bold {
            1.0
        } else {
            0.75
        };
        let fill = colour_now(colour).alpha(alpha);
        filled(columns, w, width, h - 2.0, d.top, fill)
    })
    .absolute()
    .top(px(1.0))
    .left(px(0.0))
    .size_full()
    .pointer_events(PointerEvents::None)
    .accessible(true)
    .label(spoken);
    let say_tab = tab.clone();
    let say_row = row.clone();
    let state = dynamic(move || {
        let failure = say_tab.row_failure(&say_row);
        // Part of the view not read: nothing kept for it at any detail.
        let d = drawn.get();
        let empty = match (d.window.as_ref(), d.columns.get(at)) {
            (Some(w), Some(columns)) => {
                let read: f64 = columns
                    .iter()
                    .map(|c| (c.to.min(w.end()) - c.from.max(w.start)).max(0.0))
                    .sum();
                read < w.width * 0.99
            }
            _ => true,
        };
        let said = failure.or_else(|| (empty && away.get()).then(|| "Not read yet".to_string()))?;
        Some(
            text(said)
                .text_size(move || px(look::small()))
                .text_color(p.muted)
                .absolute()
                .top(px(look::GAP_4))
                .left(px(look::GAP_8)),
        )
    });
    row_frame(h, &format!("signal-track-{}", row.name))
        .child(label_cell(h).child(name).child(under).child(scale))
        .child(
            view()
                .flex_1()
                .relative()
                .overflow_hidden()
                .child(signal_canvas)
                .child(state),
        )
}

/// The columns as one filled outline from the baseline, in points.
fn filled(columns: &[Column], w: &Window, width: f64, h: f64, top: f64, fill: Hsla) -> Painter {
    let mut paint = Painter::new().fill_color(fill).begin_path();
    let base = h as f32;
    let mut open = false;
    let mut last_x = 0.0f32;
    let to_x = |b: f64| ((b - w.start) / w.width * width) as f32;
    for c in columns {
        let (x0, x1) = (to_x(c.from), to_x(c.to));
        if x1 < -2.0 || x0 > width as f32 + 2.0 {
            continue;
        }
        if c.mean.is_nan() {
            if open {
                paint = paint.line_to(last_x, base).close_path();
                open = false;
            }
            continue;
        }
        let y = base - ((f64::from(c.mean) / top).clamp(0.0, 1.0) * h) as f32;
        if !open {
            paint = paint.move_to(x0, base);
            open = true;
        }
        paint = paint.line_to(x0, y).line_to(x1, y);
        last_x = x1;
    }
    if open {
        paint = paint.line_to(last_x, base).close_path();
    }
    paint.fill()
}

/// Open regions: the consensus regions as grey bars.
fn regions_row(tab: &SignalTab, h: f64) -> View {
    let p = palette();
    let s = tab.inner();
    let (window, area) = (s.window, s.area);
    // ChIP-seq's merged peaks, where ATAC-seq has open regions.
    let label = if tab
        .description()
        .is_some_and(|d| d.tracks.iter().any(|t| t.control.is_some()))
    {
        "Peaks"
    } else {
        "Open regions"
    };
    let regions_tab = tab.clone();
    let bars = canvas(move || {
        let Some(w) = window.get() else {
            return Painter::new();
        };
        let width = area.get().0;
        let fill = colour_now(p.ink(38.0));
        let mut paint = Painter::new().fill_color(fill);
        for (start, end) in regions_tab.regions_in_view(&w) {
            let x0 = ((f64::from(start) - w.start) / w.width * width).max(-2.0);
            let x1 = ((f64::from(end) - w.start) / w.width * width).min(width + 2.0);
            paint = paint.fill_rect(
                x0 as f32,
                (h / 2.0 - 3.0) as f32,
                ((x1 - x0) as f32).max(1.0),
                5.0,
            );
        }
        paint
    })
    .absolute()
    .top(px(0.0))
    .left(px(0.0))
    .size_full()
    .pointer_events(PointerEvents::None)
    .accessible(true)
    .label(label.to_string());
    row_frame(h, "signal-open-regions")
        .child(
            label_cell(h).justify_center().child(
                text(label)
                    .text_size(move || px(look::label()))
                    .number_of_lines(1),
            ),
        )
        .child(view().flex_1().relative().overflow_hidden().child(bars))
}

/// The stretch a gene is drawn over: its transcript's, first exon to
/// last, else the gene's.
fn drawn_span(gene: &SignalGene) -> (u32, u32) {
    place::drawn_span(gene)
}

/// Where a gene's line is drawn in a view `width` points wide: the part
/// of it in view, or none when the line is outside the view. A gene can
/// overlap the view while the transcript drawn for it doesn't (FKBP5's
/// MANE transcript ends before its gene does), and then nothing of it
/// shows, its name neither.
fn line_in_view(gene: &SignalGene, w: &Window, width: f64) -> Option<(f64, f64)> {
    let (start, end) = drawn_span(gene);
    let x0 = (f64::from(start) - w.start) / w.width * width;
    let x1 = (f64::from(end) - w.start) / w.width * width;
    let (from, to) = (x0.max(0.0), x1.min(width));
    (from < to).then_some((from, to))
}

/// Where each gene in view goes: a lane each, so names don't overlap;
/// and how many lanes.
/// And whether each has room for its name (a gene past the last lane
/// is drawn without one). A name starts where its line comes into view,
/// so it only shows beside its line; a gene whose line is out of view
/// takes no lane and has no name.
fn gene_lanes(genes: &[SignalGene], w: &Window, width: f64) -> (Vec<usize>, usize, Vec<bool>) {
    let far = w.width > place::GENES_AS_BARS;
    let mut ends: Vec<f64> = Vec::new();
    let mut lanes = Vec::with_capacity(genes.len());
    let mut named = Vec::with_capacity(genes.len());
    for gene in genes {
        let Some((from, to)) = line_in_view(gene, w, width) else {
            lanes.push(0);
            named.push(false);
            continue;
        };
        let label = if far {
            0.0
        } else {
            gene.name.chars().count() as f64 * 7.0 + 18.0
        };
        let right = to.max(from + label);
        let free = ends.iter().position(|end| *end + 8.0 < from);
        let lane = free.unwrap_or_else(|| {
            if ends.len() < GENE_LANES {
                ends.push(f64::NEG_INFINITY);
            }
            ends.len() - 1
        });
        let has_room = free.is_some() || ends[lane] == f64::NEG_INFINITY;
        if has_room {
            ends[lane] = ends[lane].max(right);
        }
        lanes.push(lane);
        named.push(has_room);
    }
    let count = ends.len().max(1);
    (lanes, count, named)
}

/// Genes: one transcript each, a line for its length, boxes for its
/// exons (taller where it codes), arrows for its direction, its name
/// under it; far out, protein-coding genes as plain bars.
fn genes_row(tab: &SignalTab, h: f64) -> View {
    let p = palette();
    let s = tab.inner();
    let (window, area, reading, failed, described) = (
        s.window,
        s.area,
        s.genes_reading,
        s.genes_failed,
        s.described,
    );
    let (draw_tab, names_tab) = (tab.clone(), tab.clone());
    let lane_h = (h - 6.0) / ((h / f64::from(look::row()) - 0.9) / 0.8).round().max(1.0);
    let shapes = canvas(move || {
        let Some(w) = window.get() else {
            return Painter::new();
        };
        let width = area.get().0;
        let genes = draw_tab.genes_in_view(&w);
        let (lanes, _, _) = gene_lanes(&genes, &w, width);
        let ink = colour_now(p.text).alpha(0.8);
        let far = w.width > place::GENES_AS_BARS;
        let mut paint = Painter::new().fill_color(ink);
        let to_x = |b: u32| ((f64::from(b) - w.start) / w.width * width) as f32;
        for (gene, lane) in genes.iter().zip(lanes) {
            let mid = (6.0 + lane as f64 * lane_h + 8.0) as f32;
            let (start, end) = drawn_span(gene);
            let (x0, x1) = (to_x(start).max(-2.0), to_x(end).min(width as f32 + 2.0));
            if far {
                paint = paint.fill_rect(x0, mid - 2.0, (x1 - x0).max(1.0), 4.0);
                continue;
            }
            paint = paint.fill_rect(x0, mid - 0.5, (x1 - x0).max(1.0), 1.0);
            for &(start, end) in &gene.exons {
                let (e0, e1) = (to_x(start), to_x(end));
                paint = paint.fill_rect(e0, mid - 3.0, (e1 - e0).max(1.0), 6.0);
                if let Some((c0, c1)) = gene.coding {
                    let (s, e) = (start.max(c0), end.min(c1));
                    if s < e {
                        let (s0, s1) = (to_x(s), to_x(e));
                        paint = paint.fill_rect(s0, mid - 5.0, (s1 - s0).max(1.0), 10.0);
                    }
                }
            }
            // Arrows along the line, every 40 points, the way it reads.
            let forward = gene.strand != "-";
            if gene.strand != "." {
                let mut x = x0 + 20.0;
                while x < x1 - 8.0 {
                    let tip = if forward { 3.0 } else { -3.0 };
                    paint = paint
                        .stroke_color(ink)
                        .line_width(1.0)
                        .begin_path()
                        .move_to(x - tip, mid - 3.0)
                        .line_to(x, mid)
                        .line_to(x - tip, mid + 3.0)
                        .stroke();
                    x += 40.0;
                }
            }
        }
        paint
    })
    .absolute()
    .top(px(0.0))
    .left(px(0.0))
    .size_full()
    .pointer_events(PointerEvents::None);
    let names = dynamic(move || {
        let w = window.get()?;
        if w.width > place::GENES_AS_BARS {
            return None;
        }
        let width = area.get().0;
        let genes = names_tab.genes_in_view(&w);
        let (lanes, _, named) = gene_lanes(&genes, &w, width);
        let mut layer = view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .pointer_events(PointerEvents::None);
        for ((gene, lane), named) in genes.iter().zip(lanes).zip(named) {
            if !named {
                continue;
            }
            // Where its line comes into view: never beside nothing.
            let Some((from, _)) = line_in_view(gene, &w, width) else {
                continue;
            };
            let x = from as f32;
            let arrow = match gene.strand.as_str() {
                "+" => " →",
                "-" => " ←",
                _ => "",
            };
            layer = layer.child(
                text(format!("{}{arrow}", gene.name))
                    .text_size(move || px(look::small()))
                    .italic()
                    .number_of_lines(1)
                    .absolute()
                    .top(px((6.0 + lane as f64 * lane_h + 14.0) as f32))
                    .left(px(x)),
            );
        }
        Some(layer)
    });
    let state = dynamic(move || {
        let said = if let Some(error) = failed.get() {
            error
        } else if reading.get() {
            let annotation = match described.get() {
                Described::Ready(d) => d.genes.annotation.clone(),
                _ => String::new(),
            };
            format!("Making the gene file from {annotation}…")
        } else {
            match described.get() {
                Described::Ready(d) => d.genes.error.clone()?,
                _ => return None,
            }
        };
        Some(
            text(said)
                .text_size(move || px(look::small()))
                .text_color(p.muted)
                .absolute()
                .top(px(look::GAP_4))
                .left(px(look::GAP_8)),
        )
    });
    let annotation = dynamic(move || {
        let Described::Ready(d) = described.get() else {
            return None;
        };
        Some(
            text(d.genes.annotation.clone())
                .text_size(move || px(look::small()))
                .text_color(p.muted)
                .number_of_lines(1),
        )
    });
    row_frame(h, "signal-genes")
        .child(
            label_cell(h)
                .pt(px(look::GAP_6))
                .child(
                    text("Genes")
                        .text_size(move || px(look::label()))
                        .number_of_lines(1),
                )
                .child(annotation),
        )
        .child(
            view()
                .flex_1()
                .relative()
                .overflow_hidden()
                .child(shapes)
                .child(names)
                .child(state),
        )
}

/// The small floating label by the pointer: the place and each group's
/// height there, and its highest when a hill is narrower than a column.
fn pointer_label(tab: &SignalTab, rows: Memo<Vec<Row>>, drawn: Memo<Drawn>) -> Option<View> {
    let p = palette();
    let s = tab.inner();
    let x = s.pointer.get()?;
    let width = s.area.get().0;
    let d = drawn.get();
    let w = d.window.clone()?;
    let base = w.start + x / width.max(1.0) * w.width;
    let list = rows.get();
    let mut label = look::float_surface()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .px(px(look::GAP_8))
        .h(move || px(look::control_card()))
        .absolute()
        .top(px(look::row() + look::GAP_6))
        .pointer_events(PointerEvents::None)
        .test_id("signal-pointer-label")
        .child(
            text(format!(
                "{}:{}",
                w.chromosome,
                place::grouped(base as u64 + 1)
            ))
            .text_size(move || px(look::small()))
            .tabular_nums(),
        );
    for (row, columns) in list.iter().zip(d.columns.iter()) {
        if !row.group_row {
            continue;
        }
        let Some(c) = columns.iter().find(|c| c.from <= base && base < c.to) else {
            continue;
        };
        let mut said = format!("{} {}", row.name, place::value_said(c.mean));
        if !c.max.is_nan() && !c.mean.is_nan() && c.max > c.mean * 1.1 + 0.05 {
            said.push_str(&format!(", highest {}", place::value_said(c.max)));
        }
        label = label.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(look::dot(row.colour))
                .child(
                    text(said)
                        .text_size(move || px(look::small()))
                        .text_color(p.text)
                        .tabular_nums(),
                ),
        );
    }
    // Beside the line, on its left near the right edge.
    let at = LABEL_W + x as f32;
    Some(if x > width * 0.6 {
        label.right(px((width as f32 + LABEL_W) - at + 8.0))
    } else {
        label.left(px(at + 8.0))
    })
}

/// The footer: the samples and groups at the left, or what the
/// connection is doing; what the heights mean, the genome and where the
/// files are at the right.
fn footer(wb: &Workbench, tab: &SignalTab) -> View {
    let p = palette();
    let s = tab.inner();
    let (described, away) = (s.described, s.away);
    let list_head = tab.clone();
    let host = wb.host.clone();
    let regions_wb = wb.clone();
    let saving = s.saving;
    // When Save as Figure began, for its time from 3 seconds (Q1294).
    let saving_since = look::motion::since_when(move || {
        use crate::quick::guided::signal_figures::Saving;
        saving.with(|s| matches!(s, Some(Saving::Waiting(_) | Saving::Drawing(_))))
    });
    let left = dynamic(move || {
        // Save as Figure's drawing, or why it didn't draw.
        if let Some(state) = saving.get() {
            use crate::quick::guided::signal_figures::Saving;
            let (said, failed) = match state {
                Saving::Waiting(said) | Saving::Drawing(said) => (said, false),
                Saving::Failed(said) => (said, true),
            };
            let mut row = view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .min_w(px(0.0))
                .test_id("signal-saving");
            row = if failed {
                row.child(icon("warning", look::icon_small, p.warn))
            } else {
                row.child(look::motion::spinner(look::icon_small))
            };
            return Some(
                row.child(
                    text(said)
                        .text_size(move || px(look::small()))
                        .text_color(p.muted)
                        .number_of_lines(1)
                        .select_text(),
                )
                .children((!failed).then(|| {
                    look::motion::wait_time_since(move || saving_since.get(), |t| t)
                        .text_size(move || px(look::small()))
                        .text_color(p.muted)
                })),
            );
        }
        if away.get() {
            return Some(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_6))
                    .test_id("signal-away")
                    .child(icon("warning", look::icon_small, p.warn))
                    .child(
                        text(format!(
                            "Not connected to {}. Showing what was read before.",
                            device_said(&host)
                        ))
                        .text_size(move || px(look::small()))
                        .text_color(p.muted),
                    ),
            );
        }
        let Described::Ready(d) = described.get() else {
            return None;
        };
        // Once Find changed regions has run: the comparison and its counts.
        if let Some(head) = list_head.inner().changes.head() {
            return Some(
                view().child(
                    text(head.said())
                        .text_size(move || px(look::small()))
                        .text_color(p.muted)
                        .number_of_lines(1)
                        .test_id("signal-footer-comparison"),
                ),
            );
        }
        let samples = d
            .tracks
            .iter()
            .filter(|t| t.sample.is_some() && t.control.is_none())
            .count();
        let controls = d.tracks.iter().filter(|t| t.control.is_some()).count();
        let mut groups: Vec<&str> = Vec::new();
        for t in &d.tracks {
            if !groups.contains(&t.group.as_str()) {
                groups.push(&t.group);
            }
        }
        let regions = regions_wb
            .with_quick(|q| {
                q.analysis
                    .as_ref()
                    .and_then(|a| a.reads.as_ref())
                    .and_then(|r| r.pipeline.as_deref())
                    .and_then(|p| p.atac.as_ref())
                    .map(|atac| atac.outputs.region_count)
            })
            .flatten()
            .unwrap_or(0);
        let with_controls = if controls > 0 {
            format!(
                " and {controls} {}",
                if controls == 1 { "control" } else { "controls" }
            )
        } else {
            String::new()
        };
        let mut said = format!(
            "{samples} {}{with_controls} in {} {}",
            if samples == 1 { "sample" } else { "samples" },
            groups.len(),
            if groups.len() == 1 { "group" } else { "groups" }
        );
        if regions > 0 {
            said.push_str(&format!(
                " · {} {}",
                place::grouped(regions as u64),
                if controls > 0 {
                    "peaks"
                } else {
                    "open regions"
                }
            ));
        }
        Some(
            view().child(
                text(said)
                    .text_size(move || px(look::small()))
                    .text_color(p.muted)
                    .number_of_lines(1),
            ),
        )
    });
    let device = device_said(&wb.host);
    // CUT&RUN and CUT&Tag (drawn as `signal-own`): nf-core scales by
    // fragments, or by the E. coli reads when they were named.
    let scale = wb
        .with_quick_untracked(|q| {
            match q
                .analysis
                .as_ref()
                .and_then(|analysis| analysis.chip())
                .filter(|chip| chip.method.is_cut())
                .map(|chip| chip.spike_in)
            {
                Some(sandhill_proto::ChipSpikeIn::EColi) => "Signal scaled by the E. coli spike-in",
                Some(_) => "Signal per million fragments",
                None => "Signal per million reads",
            }
        })
        .unwrap_or("Signal per million reads");
    let right = dynamic(move || {
        let Described::Ready(d) = described.get() else {
            return None;
        };
        Some(
            text(format!("{scale} · {} · on {device}", d.genome))
                .text_size(move || px(look::small()))
                .text_color(p.muted)
                .number_of_lines(1),
        )
    });
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .h(move || px(look::row()))
        .px(px(look::PANE_PAD_X))
        .gap(px(look::GAP_8))
        .border_t(px(look::HAIRLINE))
        .border_t_color(p.line)
        .test_id("signal-footer")
        .child(left)
        .child(view().flex_1())
        .child(right)
}

/// `colour` as the appearance draws it now (tracked by the canvas).
pub(super) fn colour_now(colour: AdaptiveColor) -> Hsla {
    if nsh_core::element::dark() {
        colour.dark
    } else {
        colour.light
    }
}

/// The Signal in a window of its own, as a table's Open in a New Window.
pub(super) fn pop_out(wb: &Workbench, tab: &SignalTab) {
    let p = palette();
    let open = tab.inner().detached;
    if open.get_untracked() {
        return;
    }
    open.set(true);
    let title = wb
        .project_path()
        .map(|path| format!("{} · Signal", crate::welcome::base_name(&path)))
        .unwrap_or_else(|| "Signal".into());
    let owner = Owner::current();
    let (wb, tab) = (wb.clone(), tab.clone());
    let host = tab.clone();
    let window = crate::screens::place(desktop::window())
        .id("signal-window".to_string())
        .title(title)
        .default_size(size(px(1280.0), px(800.0)))
        .on_open_change(move |_| {
            if owner.is_live() {
                open.set(false);
            }
        })
        .content(move || {
            crate::screens::follow(&desktop::current_window());
            view()
                .size_full()
                .bg(p.content)
                .text_color(p.text)
                .font_family(look::UI_FONT)
                .line_height(look::interface_line())
                .child(body(&wb, &tab))
        });
    let handle = desktop::open_window(window);
    if handle.is_none() {
        open.set(false);
    }
    *host.inner().window_handle.borrow_mut() = handle;
}

/// Show Here: the window closes and the tab shows in the editor again.
fn show_here(wb: &Workbench, tab: &SignalTab) {
    if let Some(handle) = tab.inner().window_handle.borrow_mut().take() {
        drop(handle);
    }
    tab.inner().detached.set(false);
    wb.show_signal(None);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gene(name: &str, start: u32, end: u32) -> SignalGene {
        SignalGene {
            name: name.into(),
            start,
            end,
            strand: "+".into(),
            ..Default::default()
        }
    }

    #[test]
    fn genes_whose_names_would_touch_take_another_lane() {
        let w = Window {
            chromosome: "chr19".into(),
            start: 50_840_000.0,
            width: 44_000.0,
        };
        // KLK3, KLKP1 and KLK2 as drawn: apart, one lane.
        let apart = [
            gene("KLK3", 50_854_914, 50_860_767),
            gene("KLKP1", 50_862_000, 50_867_000),
            gene("KLK2", 50_873_000, 50_880_000),
        ];
        assert_eq!(
            gene_lanes(&apart, &w, 1360.0),
            (vec![0, 0, 0], 1, vec![true, true, true])
        );
        // Two that overlap go one under the other; never past three lanes.
        let over = [
            gene("A", 50_850_000, 50_860_000),
            gene("B", 50_851_000, 50_861_000),
            gene("C", 50_852_000, 50_862_000),
            gene("D", 50_853_000, 50_863_000),
        ];
        let (lanes, count, named) = gene_lanes(&over, &w, 1360.0);
        assert_eq!(lanes[..3], [0, 1, 2]);
        assert_eq!(count, GENE_LANES);
        // The fourth has no lane of its own: drawn, but not named over
        // another's name.
        assert_eq!(named, [true, true, true, false]);
    }

    /// FKBP5 at its fifth changed region (phase 2's picture): the gene
    /// overlaps the view, but the transcript drawn for it ends before the
    /// view starts, so no line shows and no name either.
    #[test]
    fn a_gene_whose_line_is_out_of_view_has_no_name() {
        let w = Window {
            chromosome: "chr6".into(),
            start: 35_715_933.0,
            width: 13_300.0,
        };
        let mut fkbp5 = gene("FKBP5", 35_572_944, 35_728_622);
        fkbp5.strand = "-".into();
        fkbp5.exons = vec![(35_573_584, 35_576_000), (35_686_000, 35_688_915)];
        assert_eq!(line_in_view(&fkbp5, &w, 1360.0), None);
        let (_, count, named) = gene_lanes(std::slice::from_ref(&fkbp5), &w, 1360.0);
        assert_eq!((count, named), (1, vec![false]));
        // Its line in view: named, where the line starts in view.
        fkbp5.exons.push((35_700_000, 35_728_622));
        let (from, to) = line_in_view(&fkbp5, &w, 1360.0).unwrap();
        assert_eq!(from, 0.0);
        assert!(to > 1000.0);
        assert_eq!(gene_lanes(&[fkbp5], &w, 1360.0).2, vec![true]);
    }

    proptest::proptest! {
        /// A name shows only beside its line: for any genes and view, a
        /// named gene's name starts on the part of its drawn line in view.
        #[test]
        fn a_name_only_shows_where_its_line_is_drawn(
            view_start in 0u32..1_000_000,
            view_width in 40u32..3_000_000,
            width in 100.0f64..3000.0,
            genes in proptest::collection::vec(
                (0u32..4_000_000, 1u32..400_000, proptest::collection::vec((0u32..400_000, 1u32..20_000), 0..6)),
                0..12,
            ),
        ) {
            let w = Window {
                chromosome: "chr1".into(),
                start: f64::from(view_start),
                width: f64::from(view_width),
            };
            let genes: Vec<SignalGene> = genes
                .into_iter()
                .map(|(start, length, exons)| {
                    let end = start + length;
                    let mut exons: Vec<(u32, u32)> = exons
                        .into_iter()
                        .map(|(at, long)| {
                            let s = (start + at).min(end - 1);
                            (s, (s + long).min(end))
                        })
                        .collect();
                    exons.sort_unstable();
                    SignalGene { exons, ..gene("G", start, end) }
                })
                .collect();
            let (lanes, count, named) = gene_lanes(&genes, &w, width);
            proptest::prop_assert_eq!(lanes.len(), genes.len());
            proptest::prop_assert!((1..=GENE_LANES).contains(&count));
            for (gene, named) in genes.iter().zip(named) {
                let (start, end) = drawn_span(gene);
                let x0 = (f64::from(start) - w.start) / w.width * width;
                let x1 = (f64::from(end) - w.start) / w.width * width;
                match line_in_view(gene, &w, width) {
                    Some((from, to)) => {
                        proptest::prop_assert!(from >= 0.0 && to <= width && from < to);
                        proptest::prop_assert!(from >= x0 && to <= x1);
                    }
                    None => {
                        proptest::prop_assert!(!named);
                        proptest::prop_assert!(x1 <= 0.0 || x0 >= width || x1 <= x0);
                    }
                }
            }
        }
    }

    #[test]
    fn groups_get_twice_a_samples_height_within_the_limits() {
        let row = |group_row| Row {
            name: String::new(),
            under: None,
            group: String::new(),
            colour: AdaptiveColor::new(crate::look::hex(0), crate::look::hex(0)),
            paths: vec![],
            group_row,
            faint: false,
            control: false,
            scale: 1.0,
        };
        let rows = [row(true), row(false), row(false), row(true), row(false)];
        // Room for all: a group twice a sample.
        let (_, h, _, _) = heights(500.0, &rows, 1, 0.0);
        assert!((h[0] - 2.0 * h[1]).abs() < 1e-9, "{h:?}");
        // Much room: each stops at its most.
        let (_, h, _, _) = heights(3000.0, &rows, 1, 0.0);
        assert_eq!((h[0], h[1]), (GROUP_MOST, SAMPLE_MOST));
        // Little room: never under the least.
        let (_, h, _, _) = heights(100.0, &rows, 1, 0.0);
        assert!(h.iter().all(|x| *x >= SAMPLE_LEAST));
        let (_, h, _, _) = heights(2000.0, &[row(true)], 1, 0.0);
        assert_eq!(h[0], GROUP_MOST);
    }
}
