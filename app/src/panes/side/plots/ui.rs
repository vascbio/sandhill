use base64::Engine as _;
use nsh_core::{
    element::desktop::{MenuItem, popup_menu, popup_menu_at},
    prelude::*,
};
use sandhill_daemon::outputs::ImageDisplaySize;

use super::{
    Item, Plots,
    fit::Sizing,
    original,
    save::{Options, Save, Unit},
};
use crate::look::Off as _;
use crate::{
    look, notebook,
    panes::side::{action, field, icon_action, note, tool_row},
    settings,
    workbench::{Picture, Workbench},
};

/// The row naming Plots: the size the newest plot is drawn at, and Clear.
/// Each plot's own buttons are on its card (Juanjose, 2026-11-28: one
/// scrolling list, the newest at the bottom).
pub fn tools(wb: &Workbench) -> View {
    let plots = &wb.side.plots;
    let items = plots.items;
    let clear = plots.confirm_clear;
    let sizes = wb.clone();
    let sizing = wb.side.plots.fit.sizing;
    view()
        // Takes the room left, but never less than its buttons.
        .flex_grow(1.0)
        .flex_shrink(0.0)
        .flex_row()
        .items_center()
        .justify_end()
        .child(dynamic(move || {
            let wb = sizes.clone();
            // A drawn bar button: a native one put its label above itself
            // in this strip.
            crate::viewers::bar_button(None, &sizing.get().label())
                .test_id("plot-size")
                .on_press(move || size_menu(&wb, None))
        }))
        .child(
            icon_action("delete", "Clear plots")
                .test_id("plot-clear")
                .off_when(move || items.with(Vec::is_empty))
                .on_press(move || clear.set(true)),
        )
}

/// The size menu, at the pointer or, for the checks, at `at`.
pub(super) fn size_menu(wb: &Workbench, at: Option<Point<Points>>) {
    let fit = wb.side.plots.fit.clone();
    let sizing = fit.sizing.get_untracked();
    let mut options = Vec::new();
    for (label, value) in [
        ("As drawn", Sizing::Drawn),
        ("Fit to pane", Sizing::Fit),
        (
            "3.5 × 3 in",
            Sizing::fixed(3.5, 3.0, 300).unwrap_or_default(),
        ),
        ("7 × 5 in", Sizing::fixed(7.0, 5.0, 300).unwrap_or_default()),
    ] {
        let (wb, fit) = (wb.clone(), fit.clone());
        options.push(
            MenuItem::new(label)
                .checked(value == sizing)
                .on_select(move || fit.set(&wb, value)),
        );
    }
    options.push(MenuItem::new("Custom…").on_select(move || {
        fit.fields.set(sizing.fields());
        fit.error.set(None);
        fit.changing.set(true);
    }));
    drop(match at {
        Some(at) => popup_menu_at(options, at),
        None => popup_menu(options),
    });
}

fn custom_size(wb: &Workbench) -> impl IntoElement {
    let wb = wb.clone();
    let fit = wb.side.plots.fit.clone();
    let open = fit.changing;
    when(
        move || open.get(),
        move || {
            let p = look::palette();
            let fields = fit.fields;
            let error = fit.error;
            let (wb, fit) = (wb.clone(), fit.clone());
            let input = |i: usize, title| {
                field()
                    .flex_1()
                    .min_w(px(0.0))
                    .placeholder(title)
                    .value(move || fields.with(|f| f[i].clone()))
                    .on_change(move |value: &str| fields.update(|f| f[i] = value.into()))
            };
            view()
                .absolute()
                .top_0()
                .right_0()
                .left_0()
                .z_index(2)
                .bg(p.panel)
                .rounded(px(look::CONTROL_RADIUS))
                .border_1()
                .border_color(p.line)
                .child(tool_row().child(note("Custom size · width × height (in), DPI", p.text)))
                .child(
                    tool_row()
                        .child(input(0, "Width"))
                        .child(input(1, "Height"))
                        .child(input(2, "DPI")),
                )
                .child(dynamic(move || {
                    error
                        .get()
                        .map(|msg| note(msg, p.err).mx(px(look::PANE_PAD_X)))
                }))
                .child(
                    tool_row()
                        .child(action("Cancel").on_press(move || open.set(false)))
                        .child(action("Apply").on_press(move || {
                            let [width, height, dpi] = fields.get_untracked();
                            let parsed = width
                                .trim()
                                .parse()
                                .ok()
                                .zip(height.trim().parse().ok())
                                .zip(dpi.trim().parse().ok())
                                .and_then(|((w, h), dpi)| Sizing::fixed(w, h, dpi));
                            if let Some(sizing) = parsed {
                                fit.set(&wb, sizing);
                            } else {
                                error.set(Some(
                                    "Enter a supported width, height and resolution.".into(),
                                ));
                            }
                        })),
                )
        },
    )
}

/// Plots (Juanjose, 2026-11-28): every plot in one list that scrolls, each
/// on a card, a new one below the others and brought into view; no
/// thumbnails. The newest fills the room the pane shows, as its session
/// drew it (Juanjose, 2026-12-04), or drawn again to fit the pane or at the
/// size picked.
pub fn pane(wb: &Workbench) -> View {
    let p = look::palette();
    let state = wb.side.plots.clone();
    let history = state.items;
    let confirm = state.confirm_clear;
    let clear = state.clone();
    let room = state.fit.room;
    let fit_wb = wb.clone();
    let observed = state.clone();
    effect(move || {
        let size = observed.fit.sizing.get();
        let room = room.get();
        if fit_wb.layout.right_tab.get() == crate::layout::RightTab::Plots
            && let Some(item) = observed.current(true)
        {
            observed.fit.preview(&fit_wb, item, room, size);
        }
    });
    // The list's height, which the newest plot fills.
    let shown = signal(0.0_f32);
    // A new plot comes into view, at the list's foot, once the cards are
    // laid out; and again when Plots shows, if one came while it was hidden.
    let foot = element_ref();
    let newest = computed(move || history.with(|items| items.last().map(Item::key)));
    let showing_wb = wb.clone();
    let showing = computed(move || showing_wb.layout.showing(crate::layout::RightTab::Plots));
    effect(move || {
        if newest.get().is_none() || !showing.get() {
            return;
        }
        spawn(async move {
            for wait in [150_u64, 300] {
                timer(std::time::Duration::from_millis(wait)).await;
                foot.reveal(RevealOptions::default());
            }
        });
    });
    let cards_wb = wb.clone();
    view()
        .flex_1()
        .min_h(px(0.0))
        .test_id("plots-pane")
        .child(dynamic(move || {
            history.with(Vec::is_empty).then(|| {
                note("Plots that R and Python draw show here when sent from the Console, or drawn in a script or by an agent.", p.muted)
                    .mx(px(look::PANE_PAD_X))
                    .my(px(look::PANE_PAD_Y))
            })
        }))
        .child(
            scroll()
                .flex_1()
                .min_h(px(0.0))
                .test_id("plot-list")
                .on_layout(move |frame: &Bounds<Points>| {
                    let h = frame.size.height.0.round();
                    if (shown.get_untracked() - h).abs() > 0.5 {
                        shown.set(h);
                    }
                })
                .child(
                    view()
                        .p(px(CARD_MARGIN))
                        .gap(px(CARD_MARGIN))
                        .child(each(
                            move || history.get(),
                            Item::key,
                            move |item, i| {
                                card(&cards_wb, item.get_untracked(), i.get_untracked(), newest, shown)
                                    .into_element()
                            },
                        ))
                        .child(view().h(px(1.0)).element_ref(&foot)),
                ),
        )
        .child(custom_size(wb))
        .child(when(move || confirm.get(), move || {
            let clear = clear.clone();
            // Asked in its row (the shared rules): what will happen, Cancel,
            // then the red verb (it was red text); Escape is Cancel.
            look::on_escape(move || confirm.set(false));
            tool_row().bg(p.ink(look::ROW_HOVER))
                .child(note("Clear plot history? Every plot in the list goes.", p.text).flex_1())
                .child(crate::window::button("Cancel", false).on_press(move || confirm.set(false)))
                .child(crate::window::danger_button("Clear").test_id("plots-clear-yes").on_press(move || {
                    clear.cleared.set(Some(crate::workbench::now_ms()));
                    clear.items.update(Vec::clear);
                    clear.selected.set(None);
                    confirm.set(false);
                }))
        }))
}

/// The room around and between the plots' cards.
const CARD_MARGIN: f32 = 10.0;
/// A card's rows over and under its plot: its buttons, and where it came
/// from with Export.
const CARD_CHROME: f32 = 30.0 + 30.0;

/// One plot's card: zoom and copy over it, the plot (the newest filling
/// the list's room), and where it came from, how long ago and Export under
/// it. A double click opens it in the zoom window too.
fn card(
    wb: &Workbench,
    item: Item,
    i: usize,
    newest: Memo<Option<String>>,
    shown: Signal<f32>,
) -> View {
    let p = look::palette();
    let pictures = wb.pictures;
    let state = wb.side.plots.clone();
    let room = state.fit.room;
    let fitted = state.fit.displayed;
    let key = item.key();
    let pic = notebook::image_key(&item.image);
    let display_size = item.display_size();
    let source = item.origin();
    let ts = item.plot.ts_ms;
    let is_newest = {
        let key = key.clone();
        computed(move || newest.with(|n| n.as_deref() == Some(key.as_str())))
    };
    // All of the newest card shows with the list at its foot: its rows and
    // edges, the room above it and the room, mark and padding under it.
    let stage_h = move || (shown.get() - CARD_CHROME - 2.0 - 3.0 * CARD_MARGIN - 1.0).max(160.0);
    let (zoom, copy, export, double) = (wb.clone(), wb.clone(), wb.clone(), wb.clone());
    let (zoom_item, copy_item, export_item, double_item) =
        (item.clone(), item.clone(), item.clone(), item.clone());
    let fit_key = key.clone();
    view()
        .test_id(&format!("plot-card-{i}"))
        .rounded(px(look::RADIUS))
        .border_1()
        .border_color(p.line)
        .bg(p.chunk)
        .overflow_hidden()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_end()
                .h(px(30.0))
                .px(px(look::GAP_4))
                .gap(px(look::GAP_2))
                .child(
                    icon_action("zoom", "Zoom plot")
                        .test_id("plot-zoom")
                        .on_press(move || zoom.side.plots.open(&zoom, &zoom_item)),
                )
                .child(
                    icon_action("edit.copy", "Copy plot")
                        .test_id("plot-copy")
                        .on_press(move || copy_plot(&copy, copy_item.clone())),
                ),
        )
        .child(
            view()
                .px(px(CARD_MARGIN))
                .items_center()
                .justify_center()
                .overflow_hidden()
                .test_id("plot-stage")
                .style_with(move |s| {
                    if is_newest.get() {
                        s.h(px(stage_h()))
                    } else {
                        s
                    }
                })
                .on_layout(move |frame: &Bounds<Points>| {
                    if is_newest.get_untracked() {
                        let extent = (frame.size.width.0.round(), frame.size.height.0.round());
                        if extent != room.get_untracked() {
                            room.set(extent);
                        }
                    }
                })
                .on_press(move |event: &PressEvent| {
                    if event.clicks == 2 {
                        double.side.plots.open(&double, &double_item);
                    }
                })
                .child(dynamic(move || {
                    let preview = fitted.with(|value| {
                        value
                            .as_ref()
                            .filter(|(id, _)| id == &fit_key)
                            .map(|(_, src)| src.clone())
                    });
                    image_of(
                        pictures.with(|all| all.get(&pic).cloned()),
                        preview,
                        display_size,
                        stage_h(),
                    )
                })),
        )
        .child(
            tool_row()
                .h(px(30.0))
                .child(note(source, p.muted))
                .child(note(age(ts), p.faint))
                .child(view().flex_1())
                .child(
                    crate::viewers::bar_button(Some("share"), "Export")
                        .test_id("plot-export")
                        .on_press(move || export.side.plots.open(&export, &export_item)),
                ),
        )
}

fn image_of(
    picture: Option<Picture>,
    alternate: Option<String>,
    display_size: ImageDisplaySize,
    max_height: f32,
) -> AnyElement {
    let p = look::palette();
    if let Some(url) = alternate {
        return image(url)
            .size_full()
            .object_fit(ResizeMode::Contain)
            .into_element();
    }
    match picture {
        Some(Picture::Ready(url, size)) => {
            crate::plot_image::render(url, display_size, size, Some(max_height)).into_element()
        }
        Some(Picture::Failed(err)) => {
            note(format!("Could not show the plot: {err}"), p.err).into_element()
        }
        _ => note("Loading the plot…", p.muted).into_element(),
    }
}

fn age(ts: i64) -> String {
    let seconds = crate::workbench::now_ms().saturating_sub(ts).max(0) / 1000;
    match seconds {
        0..=59 => "Just now".into(),
        60..=3599 => format!("{} min ago", seconds / 60),
        3600..=86399 => format!("{} hr ago", seconds / 3600),
        _ => format!("{} days ago", seconds / 86400),
    }
}

fn copy_plot(wb: &Workbench, item: Item) {
    let Some(d) = wb.daemon() else {
        return;
    };
    let notice = wb.notice;
    wb.task(async move {
        let result = async {
            let data = original(&d, &item).await?;
            if item.mime == "image/svg+xml" {
                let png = crate::media::rasterize_svg_bytes(data.as_bytes())?;
                Ok(crate::workbench::data_url(
                    "image/png",
                    &base64::engine::general_purpose::STANDARD.encode(png),
                ))
            } else {
                Ok::<_, anyhow::Error>(crate::workbench::data_url(&item.mime, &data))
            }
        }
        .await;
        match result {
            Ok(url) => set_clipboard_image(url),
            Err(e) => notice.problem(format!("Could not copy the plot: {e:#}")),
        }
    });
}

pub fn zoom(wb: &Workbench) -> impl IntoElement {
    let plots = wb.side.plots.clone();
    let open = plots.zoomed;
    let wb = wb.clone();
    when(
        move || open.with(Option::is_some),
        move || zoom_card(&wb, &plots),
    )
}

fn zoom_card(wb: &Workbench, plots: &Plots) -> View {
    let p = look::palette();
    let s = &plots.zoom_save;
    let bounds = s.position;
    let drag = s.drag_origin;
    let layout = wb.layout;
    // The window shrinking pulls the card back inside it (Juanjose,
    // 2026-11-23), as today's zoom.rs bounds it on every render.
    effect(move || {
        let (width, height) = layout.window.get();
        let (x, y, w, h) = bounds.get_untracked();
        let (w, h) = (w.min(width), h.min(height));
        let inside = (
            x.clamp(0.0, (width - w).max(0.0)),
            y.clamp(0.0, (height - h).max(0.0)),
            w,
            h,
        );
        if inside != (x, y, w, h) {
            bounds.set(inside);
        }
    });
    let settings = s.settings;
    let item = s.item;
    let for_preview = (wb.clone(), s.clone());
    let close = (plots.zoomed, s.clone());
    let back = wb.clone();
    let next = wb.clone();
    let pictures = wb.pictures;
    let preview = s.preview;
    let room = s.room;
    let status = s.note;
    let can = s.can;
    let narrow = computed(move || bounds.get().2 < 720.0);
    // The card's own surface, as the rest of the card.
    let strip = tool_row()
        .bg(p.bg)
        // Moved by its title, following the pointer (the touch responder,
        // as nsh's resize handles; once the pointer moves, so the title's
        // buttons keep their presses), with the regular arrow.
        .cursor(Cursor::Default)
        .claim_touches(TouchClaim::on_move())
        .keep_touches(true)
        .on_responder_grant(move |_: &ResponderEvent| drag.set(bounds.get_untracked()))
        .on_responder_move(move |e: &ResponderEvent| {
            let (x, y, w, h) = drag.get_untracked();
            let (width, height) = layout.window.get_untracked();
            bounds.set((
                (x + e.gesture.delta.x.0).clamp(0.0, (width - w).max(0.0)),
                (y + e.gesture.delta.y.0).clamp(0.0, (height - h).max(0.0)),
                w,
                h,
            ));
        })
        .child(
            icon_action("previous", "Previous plot")
                .on_press(move || back.side.plots.step(-1, true, &back)),
        )
        .child(
            icon_action("next", "Next plot").on_press(move || next.side.plots.step(1, true, &next)),
        )
        .child(
            text(move || {
                item.with(|i| {
                    i.as_ref()
                        .map_or("Plot".into(), |i| format!("Plot · {}", i.origin()))
                })
            })
            .text_size(move || px(look::body()))
            .flex_1()
            .number_of_lines(1),
        )
        .child(
            icon_action("settings", "Show or hide save settings")
                .test_id("plot-settings")
                .on_press(move || {
                    settings.update(|s| *s = !*s);
                    crate::settings::save_side_preference(
                        "plotSettingsShown",
                        settings.get_untracked().into(),
                    );
                }),
        )
        .child(
            look::close_button()
                .tooltip(look::tip("Close plot"))
                .test_id("plot-zoom-close")
                .on_press(move || {
                    close.1.close();
                    close.0.set(None);
                }),
        );
    let overlay = view().absolute().inset(px(0.0)).z_index(9).child(
        view()
            .absolute()
            .inset(px(0.0))
            .bg(p.ink(7.0))
            .on_press(|| {}),
    );
    let card = view()
        .absolute()
        .z_index(1)
        .left(move || px(bounds.get().0))
        .top(move || px(bounds.get().1))
        .w(move || px(bounds.get().2))
        .h(move || px(bounds.get().3))
        .rounded(px(look::RADIUS))
        .border_1()
        .border_color(p.line)
        .shadow_lg()
        .bg(p.bg)
        .overflow_hidden()
        .test_id("plot-zoom-card")
        .child(strip)
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .style_when(move || narrow.get(), |v| v.flex_col())
                .child(
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .min_w(px(0.0))
                        .p(px(look::GAP_8))
                        .child(
                            view()
                                .flex_1()
                                .min_h(px(0.0))
                                .items_center()
                                .justify_center()
                                .on_layout(move |frame: &Bounds<Points>| {
                                    let (w, h) = (frame.size.width.0, frame.size.height.0);
                                    if w > 1.0
                                        && h > 1.0
                                        && for_preview.1.room.get_untracked() != (w, h)
                                    {
                                        for_preview.1.room.set((w, h));
                                        for_preview.1.preview(&for_preview.0);
                                    }
                                })
                                .child(dynamic(move || {
                                    let Some(item) = item.get() else {
                                        return view().into_element();
                                    };
                                    let key = notebook::image_key(&item.image);
                                    image_of(
                                        pictures.with(|all| all.get(&key).cloned()),
                                        preview.get(),
                                        item.display_size(),
                                        room.get().1,
                                    )
                                })),
                        )
                        .child(dynamic(move || {
                            let msg = status
                                .get()
                                .or_else(|| {
                                    can.get().and_then(|v| {
                                        (!v.can).then(|| {
                                            format!(
                                                "Saved as drawn. {}",
                                                v.reason.unwrap_or_default()
                                            )
                                        })
                                    })
                                })
                                .unwrap_or_else(|| {
                                    "Drag the title to move. Drag an edge to resize.".into()
                                });
                            note(msg, p.muted).test_id("plot-save-status")
                        })),
                )
                .child(when(move || settings.get(), {
                    let context = (wb.clone(), s.clone());
                    move || export_settings(&context.0, &context.1, narrow)
                })),
        );
    let mut card = card;
    for (horizontal, vertical) in [
        (-1, 0),
        (1, 0),
        (0, -1),
        (0, 1),
        (-1, -1),
        (-1, 1),
        (1, -1),
        (1, 1),
    ] {
        card = card.child(edge(s, layout, horizontal, vertical));
    }
    overlay.child(card)
}

fn edge(save: &Save, layout: crate::layout::Layout, hor: i8, ver: i8) -> View {
    use nsh_core::geometry::Axis;
    let bounds = save.position;
    let drag = save.drag_origin;
    let grip = 5.0;
    let holder = view().absolute().z_index(2);
    let holder = match hor {
        -1 => holder.left(px(0.0)).w(px(grip)),
        1 => holder.right(px(0.0)).w(px(grip)),
        _ => holder.left(px(grip)).right(px(grip)),
    };
    let holder = match ver {
        -1 => holder.top(px(0.0)).h(px(grip)),
        1 => holder.bottom(px(0.0)).h(px(grip)),
        _ => holder.top(px(grip)).bottom(px(grip)),
    };
    if hor != 0 && ver != 0 {
        // A corner: both sides at once, following the pointer, with the
        // diagonal resize pointer.
        holder
            .cursor(if hor == ver {
                Cursor::NwseResize
            } else {
                Cursor::NeswResize
            })
            .claim_touches(TouchClaim::on_start())
            .keep_touches(true)
            .on_responder_grant(move |_: &ResponderEvent| drag.set(bounds.get_untracked()))
            .on_responder_move(move |e: &ResponderEvent| {
                let page = layout.window.get_untracked();
                bounds.set(resized(
                    drag.get_untracked(),
                    page,
                    hor,
                    ver,
                    e.gesture.delta.x.0,
                    e.gesture.delta.y.0,
                ));
            })
    } else {
        holder.child(
            nsh_base::resize_handle()
                .size_full()
                .axis(if hor == 0 {
                    Axis::Vertical
                } else {
                    Axis::Horizontal
                })
                .on_drag_start(move || drag.set(bounds.get_untracked()))
                .on_drag_move(move |delta: &Points| {
                    let page = layout.window.get_untracked();
                    bounds.set(resized(
                        drag.get_untracked(),
                        page,
                        hor,
                        ver,
                        delta.0,
                        delta.0,
                    ));
                }),
        )
    }
}

fn resized(
    frame: (f32, f32, f32, f32),
    page: (f32, f32),
    hor: i8,
    ver: i8,
    dx: f32,
    dy: f32,
) -> (f32, f32, f32, f32) {
    let change = |start: f32, span: f32, page: f32, dir: i8, delta: f32, min: f32| {
        let end = (start + span).min(page);
        if dir < 0 {
            let next = (start + delta).clamp(0.0, (end - min).max(0.0));
            (next, end - next)
        } else {
            let left = (page - start).max(1.0);
            let next = if dir == 0 { span } else { span + delta };
            (start, next.clamp(min.min(left), left))
        }
    };
    let (x, w) = change(frame.0, frame.2, page.0, hor, dx, 420.0);
    let (y, h) = change(frame.1, frame.3, page.1, ver, dy, 350.0);
    (x, y, w, h)
}

fn export_settings(wb: &Workbench, save: &Save, narrow: Memo<bool>) -> View {
    let p = look::palette();
    let choosable = save.can;
    let options = save.options;
    let status = save.replace;
    let busy = save.working;
    let ask_format = (wb.clone(), save.clone());
    let toggle_follow = (wb.clone(), save.clone());
    let toggle_raster = (wb.clone(), save.clone());
    let toggle_redraw = (wb.clone(), save.clone());
    let toggle_recipe = (wb.clone(), save.clone());
    let choose = (wb.clone(), save.clone());
    let save_it = (wb.clone(), save.clone());
    let unit = (wb.clone(), save.clone());
    let room = save.room;
    let formats = view()
        .flex_row()
        .gap(px(look::GAP_2))
        .child(dynamic(move || {
            let mut group = look::capsule(look::tab_track());
            let format = options.with(|o| o.format.clone());
            let redraw = choosable.with(|c| c.as_ref().is_some_and(|c| c.can));
            let names: Vec<&str> = if redraw {
                vec!["png", "svg", "pdf"]
            } else {
                vec![&format]
            };
            for &name in &names {
                let selected = name == format;
                let name = name.to_string();
                let label = name.to_ascii_uppercase();
                let ctx = ask_format.clone();
                group = group.child(
                    view()
                        .on_press(move || ctx.1.update(&ctx.0, |o| o.format = name.clone(), false))
                        .child(look::tab(&label, selected)),
                );
            }
            group
        }));
    let sizing = view()
        .gap(px(look::GAP_4))
        .child(note("Size", p.text).font_weight(FontWeight::MEDIUM))
        .child(
            view()
                .flex_row()
                .gap(px(look::GAP_4))
                .child(input_option(
                    wb,
                    save,
                    "Width",
                    "plot-width",
                    |o| &o.width,
                    |o, s| o.width = s,
                    true,
                ))
                .child(input_option(
                    wb,
                    save,
                    "Height",
                    "plot-height",
                    |o| &o.height,
                    |o, s| o.height = s,
                    true,
                ))
                .child(dynamic(move || {
                    let context = unit.clone();
                    action(options.with(|o| o.unit.label()))
                        .test_id("plot-unit")
                        .on_press(move || {
                            drop(popup_menu(
                                [Unit::Pixels, Unit::Inches, Unit::Centimetres]
                                    .into_iter()
                                    .map(|u| {
                                        let context = context.clone();
                                        MenuItem::new(u.label()).on_select(move || {
                                            context.1.update(&context.0, |o| o.change_unit(u), true)
                                        })
                                    })
                                    .collect(),
                            ));
                        })
                })),
        )
        .child(input_option(
            wb,
            save,
            "Resolution (dpi)",
            "plot-dpi",
            |o| &o.dpi,
            |o, s| o.dpi = s,
            true,
        ))
        .child(check(
            "Size follows window",
            move || options.with(|o| o.follow),
            move || {
                toggle_follow.1.update(
                    &toggle_follow.0,
                    |o| {
                        if o.follow {
                            (o.width, o.height) = o.room_fields(room.get_untracked());
                        }
                        o.follow = !o.follow;
                    },
                    true,
                );
            },
        ))
        .child(when(
            move || options.with(|o| o.format == "pdf"),
            move || {
                let context = toggle_raster.clone();
                check(
                    "Rasterize",
                    move || options.with(|o| o.rasterize),
                    move || {
                        context
                            .1
                            .update(&context.0, |o| o.rasterize = !o.rasterize, false);
                    },
                )
                .tooltip(look::tip("Draw the plot as pixels at the resolution above"))
            },
        ))
        .child(note("Preview", p.text).font_weight(FontWeight::MEDIUM))
        .child(check(
            "Redraw preview",
            move || options.with(|o| o.redraw),
            move || {
                toggle_redraw
                    .1
                    .update(&toggle_redraw.0, |o| o.redraw = !o.redraw, true);
            },
        ));
    let files = view()
        .gap(px(look::GAP_4))
        .child(note("Save to", p.text).font_weight(FontWeight::MEDIUM))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(input_option(
                    wb,
                    save,
                    "Folder",
                    "plot-folder",
                    |o| &o.folder,
                    |o, s| o.folder = s,
                    false,
                ))
                .child(action("Choose…").on_press(move || choose.1.choose_folder(&choose.0))),
        )
        .child(input_option(
            wb,
            save,
            "File name",
            "plot-name",
            |o| &o.name,
            |o, s| o.name = s,
            false,
        ))
        .child(check(
            "Save recipe beside it",
            move || options.with(|o| o.recipe),
            move || {
                toggle_recipe
                    .1
                    .update(&toggle_recipe.0, |o| o.recipe = !o.recipe, false);
                settings::save_side_preference(
                    "plotRecipe",
                    options.with_untracked(|o| o.recipe).into(),
                );
            },
        ));
    view()
        .flex_none()
        .w(px(260.0))
        .min_h(px(0.0))
        .bg(p.panel)
        .style_when(move || narrow.get(), |s| s.w_full().h(px(175.0)))
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .p(px(look::PANE_PAD_X))
                    .gap(px(look::GAP_8))
                    .style_when(move || narrow.get(), |s| s.flex_row())
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .gap(px(look::GAP_4))
                            .child(note("Format", p.text).font_weight(FontWeight::MEDIUM))
                            .child(formats)
                            .child(sizing.style_when(
                                move || choosable.with(|v| v.as_ref().is_none_or(|v| !v.can)),
                                |s| s.hidden(),
                            )),
                    )
                    .child(
                        files
                            .min_w(px(0.0))
                            .style_when(move || narrow.get(), |s| s.flex_1()),
                    ),
            ),
        )
        .child(dynamic(move || {
            let label = if busy.get() {
                "Saving…"
            } else if status.with(Option::is_some) {
                "Replace"
            } else {
                "Save"
            };
            let (wb, save) = save_it.clone();
            action(label)
                .mx(px(look::PANE_PAD_X))
                .mb(px(look::PANE_PAD_Y))
                .bg(p.accent_a(0.16))
                .disabled(busy.get())
                .test_id("plot-save-file")
                .on_press(move || save.save(&wb))
        }))
}

fn input_option(
    wb: &Workbench,
    save: &Save,
    label: &str,
    id: &'static str,
    get: fn(&Options) -> &String,
    set: fn(&mut Options, String),
    preview: bool,
) -> View {
    let p = look::palette();
    let options = save.options;
    let room = save.room;
    let (wb, save) = (wb.clone(), save.clone());
    view()
        .flex_1()
        .min_w(px(0.0))
        .gap(px(look::GAP_2))
        .child(note(label, p.muted))
        .child(
            field()
                .w_full()
                .test_id(id)
                .label(label.to_string())
                .value(move || {
                    options.with(|o| {
                        if o.follow && matches!(id, "plot-width" | "plot-height") {
                            let (w, h) = o.room_fields(room.get());
                            if id == "plot-width" { w } else { h }
                        } else {
                            get(o).clone()
                        }
                    })
                })
                .disabled(move || {
                    matches!(id, "plot-width" | "plot-height") && options.with(|o| o.follow)
                })
                .on_change(move |value: &str| {
                    save.update(&wb, |o| set(o, value.to_string()), preview)
                }),
        )
}

fn check(
    label: &'static str,
    value: impl Fn() -> bool + 'static,
    toggle: impl Fn() + 'static,
) -> View {
    let p = look::palette();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_4))
        .h(move || px(look::control_row()))
        .cursor_pointer()
        .on_press(toggle)
        .label(label)
        .child(text(move || if value() { "☑" } else { "☐" }).text_color(p.accent))
        .child(note(label, p.text))
}
