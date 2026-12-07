use nsh_core::{
    element::desktop::{MenuItem, popup_menu, popup_menu_at},
    prelude::*,
};

use super::{Item, fit::Sizing};
use crate::look::Off as _;
use crate::{
    look, notebook,
    panes::side::{action, field, icon_action, note, tool_row},
    plot_window::{copy, image_of},
    workbench::Workbench,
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
    let (zoom, copy_wb, export, double) = (wb.clone(), wb.clone(), wb.clone(), wb.clone());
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
                        .on_press(move || zoom.plot_window.open(&zoom, &zoom_item)),
                )
                .child(
                    icon_action("edit.copy", "Copy plot")
                        .test_id("plot-copy")
                        .on_press(move || copy(&copy_wb, copy_item.clone())),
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
                        double.plot_window.open(&double, &double_item);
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
                        .on_press(move || export.plot_window.open(&export, &export_item)),
                ),
        )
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
