use base64::Engine as _;
use nsh_core::{
    element::desktop::{MenuItem, popup_menu},
    prelude::*,
};
use sandhill_daemon::outputs::ImageDisplaySize;

use super::{
    Item, PlotWindow, original,
    save::{Column, Options, Save, Unit},
};
use crate::look::Off as _;
use crate::{
    look, notebook,
    panes::side::{action, field, icon_action, note, tool_row},
    settings,
    workbench::{Picture, Workbench},
};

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

/// Copies a plot as its session drew it; an SVG goes as a PNG.
pub(crate) fn copy(wb: &Workbench, item: Item) {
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

/// The plot window over the window, while a plot is open in it.
pub fn window(wb: &Workbench) -> impl IntoElement {
    let window = wb.plot_window.clone();
    let open = window.zoomed;
    let wb = wb.clone();
    when(
        move || open.with(Option::is_some),
        move || zoom_card(&wb, &window),
    )
}

fn zoom_card(wb: &Workbench, window: &PlotWindow) -> View {
    let p = look::palette();
    let s = &window.save;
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
    let close = window.clone();
    let back = wb.clone();
    let next = wb.clone();
    let copy_wb = wb.clone();
    // Where the plot is among its session's plots: "3 of 12" (question
    // 823), and whether Previous and Next lead anywhere.
    let place = {
        let window = window.clone();
        computed(move || window.place())
    };
    let pictures = wb.pictures;
    let preview = s.preview;
    let room = s.room;
    let status = s.note;
    let can = s.can;
    let narrow = computed(move || bounds.get().2 < 720.0);
    // The card's own surface, as the rest of the card.
    let strip = tool_row()
        .bg(look::liquid::bared(p.bg))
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
                .test_id("plot-previous")
                .off_when(move || place.get().is_none_or(|(at, _)| at <= 1))
                .on_press(move || back.plot_window.step(&back, -1)),
        )
        .child(
            icon_action("next", "Next plot")
                .test_id("plot-next")
                .off_when(move || place.get().is_none_or(|(at, of)| at >= of))
                .on_press(move || next.plot_window.step(&next, 1)),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(
                    text(move || {
                        item.with(|i| {
                            i.as_ref()
                                .map_or("Plot".into(), |i| format!("Plot · {}", i.origin()))
                        })
                    })
                    .text_size(move || px(look::body()))
                    .flex_shrink(1.0)
                    .number_of_lines(1),
                )
                .child(
                    text(move || {
                        place
                            .get()
                            .map_or_else(String::new, |(at, of)| format!("{at} of {of}"))
                    })
                    .text_size(move || px(look::small()))
                    .text_color(p.faint)
                    .flex_shrink(0.0)
                    .test_id("plot-place"),
                ),
        )
        // Copy beside the settings button (the plan's section 2).
        .child(
            icon_action("edit.copy", "Copy plot")
                .test_id("plot-window-copy")
                .on_press(move || {
                    if let Some(item) = item.get_untracked() {
                        copy(&copy_wb, item);
                    }
                }),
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
                    close.close();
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
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .shadow_lg()
        .bg(p.bg)
        .style_with(look::liquid::skin(look::liquid::Part::Dialog))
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
    // A Guide figure is drawn again by its step: no following the window,
    // no live preview, no recipe (docs/design/figure-options-plan.md).
    let guide = save.guide;
    let formats = view()
        .flex_row()
        .gap(px(look::GAP_2))
        .child(dynamic(move || {
            let mut group = look::capsule(look::tab_track());
            let format = options.with(|o| o.format.clone());
            let redraw = choosable.with(|c| c.as_ref().is_some_and(|c| c.can));
            let names: Vec<&str> = if redraw {
                vec!["png", "svg", "pdf", "tiff"]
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
                        .on_press(move || ctx.1.update(&ctx.0, |o| o.change_format(&name), true))
                        .child(look::tab(&label, selected)),
                );
            }
            group
        }));
    let tiff_note = when(
        move || options.with(|o| o.format == "tiff"),
        move || {
            note("TIFF: compressed without loss, colours in RGB.", p.muted)
                .test_id("plot-tiff-note")
        },
    );
    // A journal's columns, or a width typed (Q1076).
    let mut widths = view().gap(px(look::GAP_2));
    for column in Column::ALL.map(Some).into_iter().chain([None]) {
        widths = widths.child(width_choice(wb, save, column));
    }
    let sizing = view()
        .gap(px(look::GAP_4))
        .child(note("Size", p.text).font_weight(FontWeight::MEDIUM))
        .child(widths)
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
                    |o, s| {
                        o.width = s;
                        o.column = None;
                    },
                    true,
                ))
                .child(input_option(
                    wb,
                    save,
                    "Height",
                    "plot-height",
                    |o| &o.height,
                    |o, s| {
                        o.height = s;
                        o.height_typed = true;
                    },
                    true,
                ))
                .child(dynamic(move || {
                    let context = unit.clone();
                    action(options.with(|o| o.unit.label()))
                        .test_id("plot-unit")
                        .on_press(move || {
                            drop(popup_menu(
                                Unit::ALL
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
        // R keeps text at its size in points whatever the width.
        .child(
            note(
                "Nature asks for text of 5 to 7 points at a journal’s width. Text keeps its size in points whatever the width.",
                p.muted,
            )
            .test_id("plot-text-note"),
        )
        .child(input_option(
            wb,
            save,
            "Resolution (dpi)",
            "plot-dpi",
            |o| &o.dpi,
            |o, s| {
                o.dpi = s;
                o.dpi_typed = true;
            },
            true,
        ))
        .child(dynamic(move || {
            guide
                .with(|g| {
                    g.as_ref()
                        .map(|g| note(g.note.clone(), p.muted).test_id("plot-guide-note"))
                })
                .map_or_else(view, |n| view().child(n))
        }))
        .child(
            check(
                "Size follows window",
                move || options.with(|o| o.follow),
                move || {
                    toggle_follow.1.update(
                        &toggle_follow.0,
                        |o| {
                            if o.follow {
                                (o.width, o.height) = o.room_fields(room.get_untracked());
                            } else {
                                // The window's size, no journal's column.
                                o.column = None;
                            }
                            o.follow = !o.follow;
                        },
                        true,
                    );
                },
            )
            .style_when(move || guide.with(Option::is_some), |s| s.hidden()),
        )
        .child(when(
            // A Guide figure's PDF is drawn again by R, never as pixels.
            move || options.with(|o| o.format == "pdf") && guide.with(Option::is_none),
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
        .child(
            note("Preview", p.text)
                .font_weight(FontWeight::MEDIUM)
                .style_when(move || guide.with(Option::is_some), |s| s.hidden()),
        )
        .child(
            check(
                "Redraw preview",
                move || options.with(|o| o.redraw),
                move || {
                    toggle_redraw
                        .1
                        .update(&toggle_redraw.0, |o| o.redraw = !o.redraw, true);
                },
            )
            .style_when(move || guide.with(Option::is_some), |s| s.hidden()),
        );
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
        .child(
            check(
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
            )
            .style_when(move || guide.with(Option::is_some), |s| s.hidden()),
        );
    view()
        .flex_none()
        .w(px(260.0))
        .min_h(px(0.0))
        .bg(look::liquid::bared(p.panel))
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
                            .child(tiff_note)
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
            crate::window::button(label, true)
                .self_end()
                .mx(px(look::PANE_PAD_X))
                .mb(px(look::PANE_PAD_Y))
                .role(AccessibilityRole::Button)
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
                        } else if id == "plot-width" {
                            o.width_field()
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

/// One of Save's widths: a journal's column with its millimetres, or with
/// `None` the width typed.
fn width_choice(wb: &Workbench, save: &Save, column: Option<Column>) -> View {
    let p = look::palette();
    let options = save.options;
    let room = save.room;
    let (wb, save) = (wb.clone(), save.clone());
    let label = column.map_or("Typed", Column::label);
    let size = column.map_or_else(|| "your own".into(), |c| format!("{} mm", c.millimetres()));
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .h(move || px(look::control_row()))
        .rounded(px(look::CONTROL_RADIUS))
        // The focus ring when Tab brings the keyboard (Q1001).
        .focus_visible(look::focus_ring)
        .role(AccessibilityRole::Radio)
        .label(label)
        .test_id(match column {
            Some(Column::One) => "plot-width-one",
            Some(Column::OneAndAHalf) => "plot-width-one-and-a-half",
            Some(Column::Two) => "plot-width-two",
            None => "plot-width-typed",
        })
        .on_press(move || save.update(&wb, |o| o.pick_column(column, room.get_untracked()), true))
        .child(dynamic(move || {
            // The one radio (Juanjose, 2026-12-18, Q1494 A).
            look::controls::radio(options.with(|o| o.column == column), look::icon_small)
        }))
        .child(note(label, p.text).flex_1().min_w(px(0.0)))
        .child(note(size, p.muted).flex_shrink(0.0))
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
        .rounded(px(look::CONTROL_RADIUS))
        // The focus ring when Tab brings the keyboard (Q1001).
        .focus_visible(look::focus_ring)
        .on_press(toggle)
        .label(label)
        // The one checkbox in place of the characters ☑ and ☐ (Juanjose,
        // 2026-12-18, Q1494 A).
        .child(dynamic(move || look::controls::check_box(Some(value()))))
        .child(note(label, p.text))
}
