//! The image tab's body (`v-tab`, `v-slice`, `v-flagged`, `v-files`): the
//! picture on black, the row under it (the pointer's place and each
//! channel's raw value there, then the field's facts), the right side
//! (Channels, Z, This field) and, in an analysis, the strip of its fields.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use nsh_core::element::{ImageSrc, svg};
use nsh_core::prelude::*;
use sandhill_proto::{Call, ImageChannelUse, ImageLayer, ImageRange};

use super::geometry;
use super::mix;
use super::paint::{self, black, data_colour};
use super::tiles::{Priority, TileKey};
use super::{Doc, Opened, State, words};
use crate::look::{self, palette};
use crate::workbench::Workbench;

/// The right side's width (`ivSide`).
pub const SIDE_W: f32 = 260.0;
/// Room inside the right side's sections.
const SIDE_PAD: f32 = 10.0;
/// The histogram's height.
const HIST_H: f32 = 30.0;
/// How long the pointer rests before the daemon is asked for its values.
const REST: Duration = Duration::from_millis(300);

/// Where the picture is: its zoom, its top left corner and size, and the
/// canvas's size, all in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geo {
    pub zoom: f64,
    pub left: f64,
    pub top: f64,
    pub pw: f64,
    pub ph: f64,
    pub cw: f64,
    pub ch: f64,
}

/// The picture's place for the document (tracked).
pub fn geo(doc: &Doc) -> Option<Geo> {
    let opened = doc.opened.get()?;
    let (cw, ch) = doc.canvas.get();
    if cw < 2.0 || ch < 2.0 {
        return None;
    }
    let f = &opened.field;
    let zoom = doc
        .zoom
        .get()
        .unwrap_or_else(|| geometry::fit_zoom(f.width, f.height, (cw, ch)));
    let (left, top, pw, ph) = geometry::plane(f.width, f.height, zoom, (cw, ch), doc.centre.get());
    Some(Geo {
        zoom,
        left,
        top,
        pw,
        ph,
        cw,
        ch,
    })
}

/// The zoom shown (for the bar's percentage), untracked.
pub fn zoom_now(doc: &Doc) -> Option<f64> {
    untracked(|| geo(doc)).map(|g| g.zoom)
}

/// The tiles the open picture wants: the whole field at its coarsest
/// level (every channel, for the histograms), then the part on screen at
/// the zoom's level for the channels switched on (`on`).
pub fn wanted(opened: &Opened, layer: ImageLayer, g: &Geo, on: &[bool]) -> Vec<TileKey> {
    let f = &opened.field;
    let coarse = opened.coarse();
    let level = geometry::level_for(g.zoom, coarse);
    let n = f.channels.len() as u32;
    let mut keys = Vec::new();
    for at in geometry::all_tiles(f.width, f.height, opened.tile, coarse) {
        for c in 0..n {
            keys.push(TileKey::new(opened, layer, c, at));
        }
    }
    if level < coarse {
        let shown = geometry::visible((g.left, g.top, g.pw, g.ph), g.zoom, (g.cw, g.ch));
        for at in geometry::tiles_in(f.width, f.height, opened.tile, level, shown) {
            for c in (0..n).filter(|c| on.get(*c as usize).copied().unwrap_or(true)) {
                keys.push(TileKey::new(opened, layer, c, at));
            }
        }
    }
    keys
}

/// The image tab's body, for the shown document.
pub fn image_view(wb: &Workbench) -> AnyElement {
    let images = wb.images.clone();
    let wb = wb.clone();
    dynamic(move || {
        let Some(doc) = images.doc.get() else {
            return view().into_element();
        };
        body(&wb, &doc).into_element()
    })
    .into_element()
}

/// What the body shows.
#[derive(Clone, Debug, PartialEq)]
enum Screen {
    Opening,
    Picture,
    Message(State),
    Review,
}

fn body(wb: &Workbench, doc: &Doc) -> View {
    let p = palette();
    let screen_doc = doc.clone();
    let screen = computed(move || {
        let has = screen_doc.opened.with(Option::is_some);
        match screen_doc.state.get() {
            State::Opening if has => Screen::Picture,
            State::Opening => Screen::Opening,
            State::Ready => Screen::Picture,
            State::Review => Screen::Review,
            other => Screen::Message(other),
        }
    });
    // ← → a field, ↑ ↓ a sample, while the tab shows: the window's keys
    // (macOS gives a plain view its keys through the keymap), never while
    // a text box, an editor or the terminal has them. A click on the
    // picture takes the keyboard from them.
    for (key, across, down) in [
        ("left", -1, 0),
        ("right", 1, 0),
        ("up", 0, -1),
        ("down", 0, 1),
    ] {
        let (wb, doc) = (wb.clone(), doc.clone());
        on_key_with(
            key,
            KeyOptions {
                when: nsh_core::keymap::When::NotEditing,
                ..Default::default()
            },
            move |_| super::step(&wb, &doc, across, down),
        );
    }
    for (grade, key) in ["0", "1", "2", "3"].into_iter().enumerate() {
        let (wb, doc) = (wb.clone(), doc.clone());
        on_key_with(
            key,
            KeyOptions {
                when: nsh_core::keymap::When::NotEditing,
                ..Default::default()
            },
            move |_| {
                if !untracked(|| super::cells::known(&wb, &doc)).is_some_and(|k| k.pixels) {
                    return;
                }
                super::cells::select_grade(&doc, grade as u8);
            },
        );
    }
    let (wb2, doc2) = (wb.clone(), doc.clone());
    view()
        .flex_1()
        .min_h(px(0.0))
        .element_ref(&doc.root)
        .focusable(true)
        .test_id("image-view")
        .child(dynamic(move || match screen.get() {
            Screen::Opening => view()
                .flex_1()
                .items_center()
                .justify_center()
                .child(
                    text("Opening…")
                        .text_size(move || px(look::small()))
                        .text_color(p.muted),
                )
                .into_element(),
            Screen::Picture => picture(&wb2, &doc2).into_element(),
            Screen::Message(state) => super::files::message(&wb2, &doc2, &state).into_element(),
            Screen::Review => super::files::review(&wb2, &doc2).into_element(),
        }))
}

/// The picture, the row under it, the right side, and the strip.
fn picture(wb: &Workbench, doc: &Doc) -> View {
    let (strip_doc, shown_doc) = (doc.clone(), doc.clone());
    let strip_wb = wb.clone();
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(canvas(wb, doc))
                        .child(read_row(wb, doc)),
                )
                .child(side(wb, doc)),
        )
        .child(when(
            move || shown_doc.strip.with(Option::is_some),
            move || super::thumbs::strip_view(&strip_wb, &strip_doc),
        ))
}

/// The picture on black: the tiles, the scale bar, the pointer, zooming
/// and moving.
fn canvas(wb: &Workbench, doc: &Doc) -> View {
    let images = wb.images.clone();
    // The tiles wanted while it shows.
    let (want_doc, want_wb, tiles) = (doc.clone(), wb.clone(), wb.images.tiles.clone());
    effect(move || {
        let Some(opened) = want_doc.opened.get() else {
            return;
        };
        let Some(g) = geo(&want_doc) else {
            return;
        };
        let keys = wanted(&opened, want_doc.layer(), &g, &want_doc.on.get());
        let handle = tiles.want(&want_wb, Priority::Main, keys);
        cleanup(move || drop(handle));
    });
    follow_pointer(wb, doc);
    let draw_doc = doc.clone();
    let drawn = dynamic(move || {
        let opened = draw_doc.opened.get()?;
        let g = geo(&draw_doc)?;
        let layer = draw_doc.layer();
        let on = draw_doc.on.get();
        let ranges = draw_doc.ranges.get();
        let level = geometry::level_for(g.zoom, opened.coarse());
        Some(paint::tiles_view(
            &images,
            &opened,
            layer,
            &on,
            &ranges,
            (g.left, g.top, g.zoom),
            (g.cw, g.ch),
            level,
            false,
            None,
        ))
    });
    let bar_doc = doc.clone();
    let scale = dynamic(move || {
        let opened = bar_doc.opened.get()?;
        let g = geo(&bar_doc)?;
        paint::scale_bar(
            opened.field.pixel_x_um,
            (g.left, g.top, g.pw, g.ph),
            g.zoom,
            (g.cw, g.ch),
            16.0,
            true,
        )
    });
    let failed_doc = doc.clone();
    let failed_tiles = wb.images.tiles.clone();
    let failure = dynamic(move || {
        let opened = failed_doc.opened.get()?;
        let layer = failed_doc.layer();
        let at = *geometry::all_tiles(
            opened.field.width,
            opened.field.height,
            opened.tile,
            opened.coarse(),
        )
        .first()?;
        let err = (0..opened.field.channels.len() as u32)
            .find_map(|c| failed_tiles.failure(&TileKey::new(&opened, layer, c, at)))?;
        Some(
            view()
                .absolute()
                .top(px(look::GAP_12))
                .left(px(look::GAP_12))
                .right(px(look::GAP_12))
                .child(
                    text(format!("The picture couldn’t be read: {err}"))
                        .text_size(move || px(look::small()))
                        .text_color(palette().err)
                        .select_text(),
                ),
        )
    });
    // Cells: the outlines, Split's line or Draw's points, and what the
    // tool is doing; dropped as another field shows.
    let (lines_wb, lines_doc, marks_doc) = (wb.clone(), doc.clone(), doc.clone());
    let lines = dynamic(move || super::cells::overlay(&lines_wb, &lines_doc));
    let marks = dynamic(move || super::cells::marks(&marks_doc));
    let (pending_wb, pending_doc) = (wb.clone(), doc.clone());
    let pending = dynamic(move || super::cells::pending(&pending_wb, &pending_doc));
    let (regions_wb, regions_doc) = (wb.clone(), doc.clone());
    let regions = dynamic(move || super::regions::overlay(&regions_wb, &regions_doc));
    let (pyr_wb, pyr_doc) = (wb.clone(), doc.clone());
    effect(move || {
        let _ = pyr_doc.opened.get();
        let _ = pyr_doc.on.get();
        untracked(|| super::pyramid::check(&pyr_wb, &pyr_doc));
    });
    let (card_wb, card_doc, map_wb, map_doc) = (wb.clone(), doc.clone(), wb.clone(), doc.clone());
    let pyramid_card = dynamic(move || super::pyramid::card(&card_wb, &card_doc));
    let overview = dynamic(move || super::pyramid::map(&map_wb, &map_doc));
    let (areas_wb, areas_doc) = (wb.clone(), doc.clone());
    let area_layers = dynamic(move || super::area_view::overlay(&areas_wb, &areas_doc));
    let (rpending_wb, rpending_doc) = (wb.clone(), doc.clone());
    let region_pending = dynamic(move || super::regions::pending(&rpending_wb, &rpending_doc));
    let (reset_wb, reset_doc) = (wb.clone(), doc.clone());
    effect(move || {
        let _ = reset_doc.source.get();
        untracked(|| {
            reset_doc.cells.reset();
            reset_doc.regions.reset();
            reset_doc.areas.picked.set(None);
            // Name a Region… in Image quality opened this field.
            if reset_wb.images.region_next.replace(false) {
                batch(|| {
                    reset_doc.regions.tool.set(super::regions::Tool::Name);
                    reset_doc.regions.on.set(true);
                    reset_doc.hand.set(false);
                });
            }
            // Place Squares… in Positive areas opened this field.
            if let Some(channel) = reset_wb.images.squares_next.take() {
                super::regions::place_squares(&reset_doc, channel);
            }
        });
    });
    // A row of Positive areas' squares table: the square, once its field
    // is open (after the reset above).
    let (square_wb, square_doc) = (wb.clone(), doc.clone());
    effect(move || {
        let ask = square_wb.images.square_next.get();
        let opened = square_doc.opened.get();
        let canvas = square_doc.canvas.get();
        untracked(|| show_square(&square_wb, &square_doc, ask, opened, canvas));
    });
    for key in ["enter", "escape"] {
        let (wb, doc) = (wb.clone(), doc.clone());
        on_key_with(
            key,
            KeyOptions {
                when: nsh_core::keymap::When::NotEditing,
                ..Default::default()
            },
            move |_| match key {
                "enter" => {
                    if !super::regions::finish(&wb, &doc) {
                        super::cells::finish(&wb, &doc)
                    }
                }
                _ => {
                    doc.cells.reset();
                    doc.regions.reset();
                }
            },
        );
    }
    // ⌘Z: Undo the Last Fix (Q522), while the picture has the keyboard.
    let (undo_wb, undo_doc) = (wb.clone(), doc.clone());
    on_key_with(
        "mod+z",
        KeyOptions {
            when: nsh_core::keymap::When::NotEditing,
            ..Default::default()
        },
        move |_| {
            super::cells::undo(&undo_wb, &undo_doc);
        },
    );
    let press_wb = wb.clone();
    let (layout_doc, move_doc, wheel_doc, pinch_doc) =
        (doc.clone(), doc.clone(), doc.clone(), doc.clone());
    let (grant_doc, drag_doc, press_doc, hand_doc) =
        (doc.clone(), doc.clone(), doc.clone(), doc.clone());
    let (grant_wb, drag_wb, end_wb, end_doc) = (wb.clone(), wb.clone(), wb.clone(), doc.clone());
    let start = Rc::new(Cell::new((0.0_f64, 0.0_f64, 1.0_f64)));
    let start2 = start.clone();
    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .overflow_hidden()
        .bg(black())
        .test_id("image-canvas")
        .cursor(Cursor::Crosshair)
        .style_when(move || hand_doc.hand.get(), |s| s.cursor(Cursor::Grab))
        .on_layout(move |bounds: &Bounds<Points>| {
            let size = (
                f64::from(bounds.size.width.0),
                f64::from(bounds.size.height.0),
            );
            let now = layout_doc.canvas.get_untracked();
            if (now.0 - size.0).abs() > 0.5 || (now.1 - size.1).abs() > 0.5 {
                layout_doc.canvas.set(size);
            }
        })
        // A click gives the view the keyboard (the arrow keys); a drag
        // with the hand moves the picture, claimed once the pointer moves.
        .on_press(move || {
            press_doc.root.focus();
            if !super::regions::press(&press_wb, &press_doc) {
                if press_doc.cells.tool.get_untracked() == super::cells::Tool::Look {
                    super::area_view::press(&press_wb, &press_doc);
                }
                super::cells::press(&press_wb, &press_doc);
            }
        })
        .on_mouse_move(move |e: &MouseEvent| {
            let Some(opened) = move_doc.opened.get_untracked() else {
                return;
            };
            let Some(g) = untracked(|| geo(&move_doc)) else {
                return;
            };
            let at = geometry::pixel_at(
                opened.field.width,
                opened.field.height,
                (g.left, g.top),
                g.zoom,
                (f64::from(e.position.x.0), f64::from(e.position.y.0)),
            );
            move_doc.cells.over.set(at.is_some());
            if at.is_some() && move_doc.pointer.get_untracked() != at {
                move_doc.pointer.set(at);
            }
        })
        .on_wheel(move |e: &WheelEvent| {
            let Some(g) = untracked(|| geo(&wheel_doc)) else {
                return;
            };
            let (dx, dy) = match e.delta {
                WheelDelta::Points(p) => (f64::from(p.x.0), f64::from(p.y.0)),
                WheelDelta::Lines(l) => (f64::from(l.x) * 16.0, f64::from(l.y) * 16.0),
            };
            if e.modifiers.ctrl || e.modifiers.cmd {
                let factor = (1.0 - dy / 200.0).clamp(0.5, 2.0);
                zoom_about(
                    &wheel_doc,
                    &g,
                    g.zoom * factor,
                    (f64::from(e.position.x.0), f64::from(e.position.y.0)),
                );
                return;
            }
            let (cx, cy) = centre_of(&g);
            wheel_doc
                .centre
                .set(Some((cx - dx / g.zoom, cy - dy / g.zoom)));
        })
        .on_pinch(move |e: &PinchEvent| {
            let Some(g) = untracked(|| geo(&pinch_doc)) else {
                return;
            };
            zoom_about(
                &pinch_doc,
                &g,
                g.zoom * (1.0 + f64::from(e.delta.0)),
                (f64::from(e.position.x.0), f64::from(e.position.y.0)),
            );
        })
        .claim_touches(TouchClaim::on_move())
        .keep_touches(true)
        .on_responder_grant(move |e: &ResponderEvent| {
            let at = (f64::from(e.location.x.0), f64::from(e.location.y.0));
            if super::regions::drag_start(&grant_wb, &grant_doc, at) {
                return;
            }
            if let Some(g) = untracked(|| geo(&grant_doc)) {
                let (cx, cy) = centre_of(&g);
                start.set((cx, cy, g.zoom));
            }
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let at = (f64::from(e.location.x.0), f64::from(e.location.y.0));
            if super::regions::drag_move(&drag_wb, &drag_doc, at) {
                return;
            }
            if !drag_doc.hand.get_untracked() {
                return;
            }
            let (cx, cy, zoom) = start2.get();
            drag_doc.centre.set(Some((
                cx - f64::from(e.gesture.delta.x.0) / zoom,
                cy - f64::from(e.gesture.delta.y.0) / zoom,
            )));
        })
        .on_responder_release(move |_: &ResponderEvent| {
            super::regions::drag_end(&end_wb, &end_doc);
        })
        .child(drawn)
        .child(area_layers)
        .child(lines)
        .child(regions)
        .child(marks)
        .child(scale)
        .child(failure)
        .child(pending)
        .child(region_pending)
        .child(overview)
        .child(pyramid_card)
}

/// The source point at the canvas's middle.
fn centre_of(g: &Geo) -> (f64, f64) {
    (
        (g.cw / 2.0 - g.left) / g.zoom,
        (g.ch / 2.0 - g.top) / g.zoom,
    )
}

/// Zooms to `zoom`, the source point under canvas point `at` staying put.
fn zoom_about(doc: &Doc, g: &Geo, zoom: f64, at: (f64, f64)) {
    let zoom = zoom.clamp(geometry::ZOOM_MIN, geometry::ZOOM_MAX);
    let sx = (at.0 - g.left) / g.zoom;
    let sy = (at.1 - g.top) / g.zoom;
    let cx = sx - (at.0 - g.cw / 2.0) / zoom;
    let cy = sy - (at.1 - g.ch / 2.0) / zoom;
    batch(|| {
        doc.zoom.set(Some(zoom));
        doc.centre.set(Some((cx, cy)));
    });
}

/// The bar's − and +: a step about the canvas's middle.
pub fn zoom_step(doc: &Doc, factor: f64) {
    let Some(g) = untracked(|| geo(doc)) else {
        return;
    };
    zoom_about(doc, &g, g.zoom * factor, (g.cw / 2.0, g.ch / 2.0));
}

/// Fit: the whole field, centred.
/// The whole field: it also leaves a square zoomed to, so the square goes
/// back to white and the panel lists every square here again.
pub fn fit(doc: &Doc) {
    batch(|| {
        doc.zoom.set(None);
        doc.centre.set(None);
        if doc.regions.square_shown.with_untracked(Option::is_some) {
            doc.regions.square_shown.set(None);
        }
    });
}

/// How much of the canvas's shorter side a square zoomed to fills.
const SQUARE_FILL: f64 = 0.85;

/// The counting square asked for, once its field is open and the canvas
/// has its size: centred, filling most of the canvas, and drawn yellow.
fn show_square(
    wb: &Workbench,
    doc: &Doc,
    ask: Option<super::SquareAsk>,
    opened: Option<Rc<Opened>>,
    (cw, ch): (f64, f64),
) {
    let (Some(ask), Some(opened)) = (ask, opened) else {
        return;
    };
    let here = matches!(
        &opened.source,
        sandhill_proto::ImageSource::Analysis { field, .. } if *field == ask.field
    );
    if !here || cw < 2.0 || ch < 2.0 {
        return;
    }
    let (zoom, centre) = square_zoom(ask.bounds, (cw, ch));
    batch(|| {
        wb.images.square_next.set(None);
        doc.zoom.set(Some(zoom));
        doc.centre.set(Some(centre));
        doc.regions.on.set(true);
        doc.regions.square_shown.set(Some(ask.id));
    });
}

/// The zoom and centre that show a square (`[left, top, right, bottom]`
/// in full-resolution pixels) filling most of a canvas.
pub fn square_zoom([l, t, r, b]: [f64; 4], (cw, ch): (f64, f64)) -> (f64, (f64, f64)) {
    let side = (r - l).max(b - t).max(1.0);
    let zoom = (SQUARE_FILL * cw.min(ch) / side).clamp(geometry::ZOOM_MIN, geometry::ZOOM_MAX);
    (zoom, ((l + r) / 2.0, (t + b) / 2.0))
}

/// Zoom `zoom` (Actual Size is 1), about the canvas's middle.
pub fn zoom_to(doc: &Doc, zoom: f64) {
    match untracked(|| geo(doc)) {
        Some(g) => zoom_about(doc, &g, zoom, (g.cw / 2.0, g.ch / 2.0)),
        None => doc.zoom.set(Some(zoom)),
    }
}

/// The raw values at a pixel: from full-resolution tiles in the app when
/// they are here, else from the daemon once the pointer rests (never on
/// every move).
fn follow_pointer(wb: &Workbench, doc: &Doc) {
    let tiles = wb.images.tiles.clone();
    let (wb2, doc2) = (wb.clone(), doc.clone());
    let rest = Rc::new(Cell::new(0_u64));
    effect(move || {
        let Some(at) = doc2.pointer.get() else {
            return;
        };
        let Some(opened) = doc2.opened.get() else {
            return;
        };
        let layer = doc2.layer();
        let n = rest.get() + 1;
        rest.set(n);
        if let Some(values) = untracked(|| values_here(&tiles, &opened, layer, at)) {
            doc2.values.set(Some((at, values)));
            return;
        }
        let (rest, doc3, wb3) = (rest.clone(), doc2.clone(), wb2.clone());
        wb2.task(async move {
            timer(REST).await;
            if rest.get() != n {
                return;
            }
            let Some(daemon) = wb3.daemon() else {
                return;
            };
            let read = daemon
                .call::<Vec<f64>>(Call::ReadImagePixel {
                    source: opened.source.clone(),
                    layer,
                    x: at.0,
                    y: at.1,
                })
                .await;
            if rest.get() == n
                && let Ok(values) = read
            {
                doc3.values.set(Some((at, values)));
            }
        });
    });
}

/// The values at `at` from full-resolution tiles already here.
pub fn values_here(
    tiles: &super::tiles::Tiles,
    opened: &Opened,
    layer: ImageLayer,
    (x, y): (u32, u32),
) -> Option<Vec<f64>> {
    let f = &opened.field;
    let at = *geometry::tiles_in(
        f.width,
        f.height,
        opened.tile,
        0,
        (
            f64::from(x),
            f64::from(y),
            f64::from(x) + 1.0,
            f64::from(y) + 1.0,
        ),
    )
    .first()?;
    (0..f.channels.len() as u32)
        .map(|c| {
            tiles
                .peek(&TileKey::new(opened, layer, c, at))?
                .at(x - at.x, y - at.y)
                .map(f64::from)
        })
        .collect()
}

/// The row under the picture: the pointer's place, each channel's raw
/// value there (a channel switched off faint; a value on the top step in
/// the warning colour), then the field's facts.
fn read_row(wb: &Workbench, doc: &Doc) -> View {
    let p = palette();
    let doc = doc.clone();
    let wb = wb.clone();
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .h(move || px(look::row()))
        .px(px(SIDE_PAD))
        .gap(px(look::GAP_12))
        .bg(look::liquid::content)
        .border_t(px(look::HAIRLINE))
        .border_color(p.line)
        .overflow_hidden()
        .test_id("image-readings")
        .child(dynamic(move || {
            let opened = doc.opened.get()?;
            let values = doc.values.get();
            let on = doc.on.get();
            let analysis = doc.in_analysis();
            let mut row = view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(look::GAP_12));
            if let Some(((x, y), _)) = &values {
                row = row.child(
                    text(words::xy(*x, *y))
                        .text_size(move || px(look::small()))
                        .text_color(p.muted)
                        .flex_none(),
                );
            }
            for (i, ch) in opened.field.channels.iter().enumerate() {
                let name = channel_name(ch, i);
                let value = values.as_ref().and_then(|(_, v)| v.get(i).copied());
                let top = mix::top_step(ch);
                let saturated = matches!((value, top), (Some(v), Some(t)) if v >= t);
                let mut item = view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_4))
                    .flex_none()
                    .child(swatch(opened.colours[i]))
                    .child(
                        text(name)
                            .text_size(move || px(look::small()))
                            .text_color(p.text),
                    );
                if let Some(v) = value {
                    item = item.child(
                        text(mix::raw(v))
                            .text_size(move || px(look::small()))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if saturated { p.warn } else { p.text }),
                    );
                }
                if !on.get(i).copied().unwrap_or(true) {
                    item = item.opacity(0.45);
                }
                row = row.child(item);
            }
            // The cell under the pointer, once cells were found.
            if let Some(words) = super::cells::pointer_line(&wb, &doc) {
                row = row.child(
                    text(words)
                        .text_size(move || px(look::small()))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .flex_none()
                        .test_id("image-cell-under"),
                );
            }
            // The sample's stand-in name and no group while a positive
            // line is set with the group names hidden.
            let facts = match doc.project.get().and_then(|p| wb.images_hidden_names(&p)) {
                Some(names) => {
                    let mut field = opened.field.clone();
                    field.sample = super::hidden_name(&names, &field.sample);
                    words::facts(&field, None, analysis)
                }
                None => words::facts(&opened.field, opened.group.as_deref(), analysis),
            };
            row = row.child(view().flex_1()).child(
                text(facts)
                    .text_size(move || px(look::small()))
                    .text_color(p.muted)
                    .number_of_lines(1)
                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                    .flex_shrink(1.0)
                    .min_w(px(0.0)),
            );
            Some(row)
        }))
}

/// A channel's name: its marker's in an analysis, else the file's.
fn channel_name(channel: &sandhill_proto::ImageChannel, i: usize) -> String {
    channel
        .name
        .clone()
        .filter(|n| !n.is_empty())
        .or_else(|| channel.dye.clone())
        .unwrap_or_else(|| format!("Channel {}", i + 1))
}

/// A channel's colour square.
fn swatch(rgb: [f32; 3]) -> View {
    view()
        .size(px(10.0))
        .flex_none()
        .rounded(px(2.0))
        .bg(data_colour(rgb))
}

/// A tick box, as Kit's (Welcome's look, in the main window).
pub(crate) fn tick_box(on: bool) -> View {
    // The one checkbox (Juanjose, 2026-12-18, Q1494 A), the focus ring on
    // the box when Tab brings its row (Q1001).
    look::controls::check_box(Some(on))
        .group_focus_visible_named(look::CHECKBOX_GROUP, look::focus_ring)
}

/// A section of the right side, a line under it.
pub(super) fn section() -> View {
    view()
        .px(px(SIDE_PAD))
        .py(px(SIDE_PAD))
        .gap(px(look::GAP_6))
        .border_b(px(look::HAIRLINE))
        .border_color(palette().line)
}

/// A section's heading.
pub(super) fn heading(label: &str) -> Text {
    text(label.to_string())
        .text_size(move || px(look::label()))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette().text)
}

/// Small muted words.
pub(super) fn note(words: String) -> Text {
    text(words)
        .text_size(move || px(look::small()))
        .text_color(palette().muted)
}

/// The right side: Channels, Cells once found, Z for a stack, This field
/// from Files.
fn side(wb: &Workbench, doc: &Doc) -> View {
    let p = palette();
    let (z_doc, field_doc, cells_doc) = (doc.clone(), doc.clone(), doc.clone());
    let cells_wb = wb.clone();
    let (regions_wb, regions_doc) = (wb.clone(), doc.clone());
    let (areas_wb, areas_doc) = (wb.clone(), doc.clone());
    view()
        .w(px(SIDE_W))
        .flex_none()
        .bg(look::liquid::washed(p.chrome))
        .test_id("image-side")
        .child(
            scroll().flex_1().element_ref(&doc.side).child(
                view()
                    .child(channels(wb, doc))
                    .child(dynamic(move || {
                        super::cells::section(&cells_wb, &cells_doc)
                    }))
                    .child(dynamic(move || {
                        super::area_view::section(&areas_wb, &areas_doc)
                    }))
                    .child(dynamic(move || {
                        super::regions::section(&regions_wb, &regions_doc)
                    }))
                    .child(dynamic(move || z_section(&z_doc)))
                    .child(dynamic(move || this_field(&field_doc))),
            ),
        )
}

/// What a channel is for in the analysis (its marker's use).
fn uses(doc: &Doc, opened: &Opened) -> Vec<Option<ImageChannelUse>> {
    doc.record.with(|r| opened.uses(r.as_deref()))
}

/// The file's own channel names (muted after the marker's), where they
/// differ.
fn file_names(doc: &Doc, opened: &Opened) -> Vec<Option<String>> {
    doc.record.with(|r| {
        let record = r
            .as_ref()
            .and_then(|r| r.fields.iter().find(|f| f.id == opened.field.id));
        opened
            .field
            .planes
            .iter()
            .zip(&opened.field.channels)
            .map(|(plane, ch)| {
                let record = record?;
                let c = record.planes.iter().position(|q| {
                    q.file == plane.file && q.series == plane.series && q.channel == plane.channel
                })?;
                let own = record.channels.get(c)?.name.clone()?;
                (ch.name.as_deref() != Some(own.as_str())).then_some(own)
            })
            .collect()
    })
}

/// Channels: each channel's tick, colour, name and use, its histogram with
/// the shown range (draggable), and the range in numbers; Auto; and the
/// line on what the range is (question 489).
fn channels(wb: &Workbench, doc: &Doc) -> View {
    let auto_doc = doc.clone();
    let rows_doc = doc.clone();
    let tiles = wb.images.tiles.clone();
    let line_doc = doc.clone();
    let same_doc = doc.clone();
    section()
        .test_id("image-channels")
        .child(
            view()
                .flex_row()
                .items_center()
                .child(heading("Channels"))
                .child(view().flex_1())
                .child(
                    crate::window::button("Auto", false)
                        .test_id("image-auto")
                        .tooltip(look::tip(
                            "Fit each channel to this field's darkest and brightest 0.1%",
                        ))
                        .on_press(move || super::auto(&auto_doc)),
                ),
        )
        .child(dynamic(move || {
            let opened = rows_doc.opened.get()?;
            let uses = uses(&rows_doc, &opened);
            let names = file_names(&rows_doc, &opened);
            let analysis = rows_doc.in_analysis();
            let mut list = view().gap(px(look::GAP_8));
            let n = opened.field.channels.len();
            let unused =
                |i: usize| uses.get(i).copied().flatten() == Some(ImageChannelUse::NotUsed);
            let used = (0..n).filter(|i| !unused(*i)).count();
            // Many channels (`thy-view`): only those used, and any turned
            // on, until Show Other Channels….
            let fold = analysis && n > 12 && used < n && !rows_doc.others.get();
            let on = rows_doc.on.get();
            for i in 0..n {
                if fold && unused(i) && !on.get(i).copied().unwrap_or(false) {
                    continue;
                }
                list = list.child(channel_row(
                    &rows_doc,
                    &tiles,
                    &opened,
                    i,
                    uses.get(i).copied().flatten(),
                    names.get(i).cloned().flatten().filter(|_| analysis),
                ));
            }
            if analysis && n > 12 && used < n {
                let others = rows_doc.others.get();
                let doc = rows_doc.clone();
                list = list.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(look::GAP_6))
                        .child(note(format!("{used} used of {n}.")))
                        .child(
                            crate::window::button(
                                if others {
                                    "Hide Other Channels"
                                } else {
                                    "Show Other Channels…"
                                },
                                false,
                            )
                            .test_id("image-other-channels")
                            .on_press(move || doc.others.set(!others)),
                        ),
                );
            }
            Some(list)
        }))
        .child(dynamic(move || {
            Some(note(words::ranges_line(
                line_doc.in_analysis(),
                line_doc.same.get(),
            )))
        }))
        .child(dynamic(move || {
            if !same_doc.in_analysis() {
                return None;
            }
            let on = same_doc.same.get();
            let doc = same_doc.clone();
            Some(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_6))
                    .test_id("image-same")
                    .group_named(look::CHECKBOX_GROUP)
                    .role(AccessibilityRole::Checkbox)
                    .label("Same for every field".to_string())
                    .on_press(move || super::set_same(&doc, !on))
                    .child(tick_box(on))
                    .child(
                        text("Same for every field")
                            .text_size(move || px(look::small()))
                            .text_color(palette().text),
                    ),
            )
        }))
}

/// One channel's rows.
fn channel_row(
    doc: &Doc,
    tiles: &super::tiles::Tiles,
    opened: &Rc<Opened>,
    i: usize,
    use_as: Option<ImageChannelUse>,
    file_name: Option<String>,
) -> View {
    let p = palette();
    let ch = &opened.field.channels[i];
    let name = channel_name(ch, i);
    let max = opened.tops[i];
    let (tick_doc, words_doc, hist_doc) = (doc.clone(), doc.clone(), doc.clone());
    let on = computed({
        let doc = doc.clone();
        move || doc.on.with(|o| o.get(i).copied().unwrap_or(true))
    });
    let top = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .child(
            view()
                .test_id(&format!("image-channel-{}", i + 1))
                .group_named(look::CHECKBOX_GROUP)
                .role(AccessibilityRole::Checkbox)
                .label(name.clone())
                .on_press(move || super::set_on(&tick_doc, i, !on.get_untracked()))
                .child(dynamic(move || tick_box(on.get()))),
        )
        .child(swatch(opened.colours[i]))
        .child(
            text(name)
                .text_size(move || px(look::label()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .number_of_lines(1),
        )
        .child(file_name.map(|n| {
            text(n)
                .text_size(move || px(look::small()))
                .text_color(p.muted)
                .number_of_lines(1)
        }))
        .child(view().flex_1())
        .child(
            text(words::channel_use(use_as).to_string())
                .text_size(move || px(look::small()))
                .text_color(p.muted),
        );
    let range = computed({
        let doc = doc.clone();
        move || doc.ranges.with(|r| r.get(i).copied().unwrap_or_default())
    });
    let numbers = dynamic(move || {
        let _ = &words_doc;
        let (low, of, high) = words::range_words(range.get(), max);
        view()
            .flex_row()
            .items_center()
            .child(note(low).flex_1())
            .child(note(of))
            .child(note(high).flex_1().text_right())
    });
    view()
        .gap(px(look::GAP_4))
        .style_when(move || !on.get(), |s| s.opacity(0.55))
        .child(top)
        .child(histogram(&hist_doc, tiles, opened, i, range))
        .child(numbers)
}

/// The values a channel's histogram counts: the whole field at its
/// coarsest level, once all of it has arrived (tracked).
fn histogram_values(
    tiles: &super::tiles::Tiles,
    opened: &Opened,
    layer: ImageLayer,
    channel: usize,
) -> Option<Vec<f32>> {
    let f = &opened.field;
    let mut values = Vec::new();
    for at in geometry::all_tiles(f.width, f.height, opened.tile, opened.coarse()) {
        let tile = tiles.get(&TileKey::new(opened, layer, channel as u32, at))?;
        values.extend_from_slice(&tile.values);
    }
    Some(values)
}

/// `c` as `#rrggbb` in the current appearance.
fn css(c: AdaptiveColor) -> String {
    let c = if nsh_core::element::dark() {
        c.dark
    } else {
        c.light
    };
    let rgb = c.to_rgb();
    format!(
        "#{:02x}{:02x}{:02x}",
        (rgb.r * 255.0).round() as u8,
        (rgb.g * 255.0).round() as u8,
        (rgb.b * 255.0).round() as u8
    )
}

/// A channel's histogram of raw values with the shown range marked; a
/// press or drag moves the nearer end.
fn histogram(
    doc: &Doc,
    tiles: &super::tiles::Tiles,
    opened: &Rc<Opened>,
    i: usize,
    range: Memo<ImageRange>,
) -> View {
    let width = signal(SIDE_W - 2.0 * SIDE_PAD);
    let (counts_doc, counts_tiles, counts_opened) = (doc.clone(), tiles.clone(), opened.clone());
    let max = opened.tops[i];
    let heights = computed(move || {
        let layer = counts_doc.layer();
        let values = histogram_values(&counts_tiles, &counts_opened, layer, i)?;
        Some(mix::histogram_heights(&mix::histogram(
            &values,
            max,
            mix::HISTOGRAM_BINS,
        )))
    });
    let markup = move || {
        let p = palette();
        let w = width.get();
        let h = heights
            .get()
            .unwrap_or_else(|| vec![0.0; mix::HISTOGRAM_BINS]);
        ImageSrc::svg_markup(&mix::histogram_svg(
            &h,
            range.get(),
            max,
            (w, HIST_H),
            (&css(p.muted), &css(p.chrome), &css(p.text)),
        ))
    };
    // Which end a press took.
    let end = Rc::new(Cell::new(0_u8));
    let (grant_end, move_end) = (end.clone(), end);
    let (grant_doc, move_doc) = (doc.clone(), doc.clone());
    let value_at = move |x: f32| -> f64 {
        let w = width.get_untracked().max(1.0);
        (f64::from((x / w).clamp(0.0, 1.0)) * max).round()
    };
    let set_end = move |doc: &Doc, which: u8, v: f64| {
        let r = range.get_untracked();
        let next = if which == 0 {
            ImageRange {
                low: v.min(r.high),
                high: r.high,
            }
        } else {
            ImageRange {
                low: r.low,
                high: v.max(r.low),
            }
        };
        super::set_range(doc, i, next);
    };
    view()
        .h(px(HIST_H))
        .w_full()
        .rounded(px(2.0))
        .overflow_hidden()
        .test_id(&format!("image-histogram-{}", i + 1))
        .on_layout(move |b: &Bounds<Points>| {
            if (width.get_untracked() - b.size.width.0).abs() > 0.5 {
                width.set(b.size.width.0);
            }
        })
        .claim_touches(TouchClaim::on_start())
        .keep_touches(true)
        .on_responder_grant(move |e: &ResponderEvent| {
            let v = value_at(e.location.x.0);
            let r = range.get_untracked();
            let which = u8::from((v - r.high).abs() < (v - r.low).abs());
            grant_end.set(which);
            set_end(&grant_doc, which, v);
        })
        .on_responder_move(move |e: &ResponderEvent| {
            set_end(&move_doc, move_end.get(), value_at(e.location.x.0));
        })
        .child(svg(markup).w_full().h(px(HIST_H)))
}

/// Z, for a stack: Projection or Slice, a slider through the slices, what
/// is shown, the slices summed for brightness, and the thickness warning.
fn z_section(doc: &Doc) -> Option<View> {
    let opened = doc.opened.get()?;
    let f = &opened.field;
    if f.slices <= 1 {
        return None;
    }
    let p = palette();
    let analysis = doc.in_analysis();
    let slices = f.slices;
    let sharpest = f.sharpest.min(slices - 1);
    // The slider's place while dragged; the slice's tiles are asked for
    // when it is let go.
    let shown = doc.slice.get_untracked();
    let held = signal(shown.unwrap_or(sharpest));
    let (pick_doc, proj_doc, end_doc, words_doc) =
        (doc.clone(), doc.clone(), doc.clone(), doc.clone());
    let pills = {
        let slice_on = computed({
            let doc = doc.clone();
            move || doc.slice.get().is_some()
        });
        look::capsule(look::tab_track())
            .gap(px(1.0))
            .child(dynamic(move || {
                look::tab("Projection", !slice_on.get())
                    .test_id("image-projection")
                    .on_press({
                        let doc = proj_doc.clone();
                        move || doc.slice.set(None)
                    })
            }))
            .child(dynamic(move || {
                look::tab("Slice", slice_on.get())
                    .test_id("image-slice")
                    .on_press({
                        let doc = pick_doc.clone();
                        move || doc.slice.set(Some(held.get_untracked()))
                    })
            }))
    };
    let slider_doc = doc.clone();
    let slider = dynamic(move || {
        slider_doc.slice.get()?;
        let end_doc = end_doc.clone();
        Some(
            nsh_base::slider()
                .min(0.0)
                .max(f64::from(slices - 1))
                .step(1.0)
                .default_value(nsh_base::SliderValue::Single(f64::from(
                    held.get_untracked(),
                )))
                .accessibility_label("Slice".to_string())
                .track_style(|s| s.w_full().h(px(22.0)).px(px(8.0)).justify_center())
                .indicator_style(move |s| s.h(px(4.0)).rounded_full().bg(p.ink(18.0)))
                .range_style(move |s| s.rounded_full().bg(look::accent_mark))
                .thumb_style(move |s| {
                    look::raise(s.size(px(16.0)).rounded_full().bg(AdaptiveColor::new(
                        rgb(0xFFFFFF).to_hsla(),
                        rgb(0xFAFAFA).to_hsla(),
                    )))
                })
                .on_change(move |v: &nsh_base::SliderValue| held.set(v.start().round() as u32))
                .on_change_end(move |v: &nsh_base::SliderValue| {
                    let z = v.start().round() as u32;
                    held.set(z);
                    end_doc.slice.set(Some(z));
                }),
        )
    });
    let opened2 = opened.clone();
    let words = dynamic(move || {
        let slice = words_doc.slice.get().map(|_| held.get());
        let z = words::z_words(&opened2.field, slice, opened2.projection, analysis)?;
        Some(
            view()
                .gap(px(look::GAP_6))
                .child(
                    text(z.line)
                        .text_size(move || px(look::small()))
                        .text_color(p.text),
                )
                .child(note(z.detail))
                .child(z.warning.map(|w| {
                    text(w)
                        .text_size(move || px(look::small()))
                        .text_color(p.warn)
                })),
        )
    });
    Some(
        section()
            .test_id("image-z")
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .child(heading("Z"))
                    .child(view().flex_1())
                    .child(pills),
            )
            .child(slider)
            .child(words),
    )
}

/// This field (from Files): the format, series, size, pixel size, bit
/// depth, z-stack, objective and microscope, and that it is only read.
fn this_field(doc: &Doc) -> Option<View> {
    if doc.in_analysis() {
        return None;
    }
    let opened = doc.opened.get()?;
    let rel = doc.rel.get();
    let series = opened.field.planes.first().map_or(0, |p| p.series);
    let index = opened
        .series
        .iter()
        .position(|f| f.planes.first().is_some_and(|p| p.series == series))
        .unwrap_or(0);
    let count = opened.series.len().max(1);
    let lines = words::this_field(&opened.field, &rel, index, count);
    let p = palette();
    let mut s = section()
        .test_id("image-this-field")
        .child(heading("This field"));
    for (i, line) in lines.into_iter().enumerate() {
        s = s.child(
            text(line)
                .text_size(move || px(look::small()))
                .text_color(if i == 0 { p.text } else { p.muted }),
        );
    }
    Some(s)
}

/// The state the check aid logs.
pub fn describe(wb: &Workbench, doc: &Doc) -> String {
    let mut out = vec![format!("tab {}", doc.rel.get_untracked())];
    out.push(format!("state {:?}", doc.state.get_untracked()));
    if let Some(source) = doc.source.get_untracked() {
        out.push(format!("source {}", super::tiles::source_key(&source)));
    }
    if let Some(opened) = doc.opened.get_untracked() {
        let f = &opened.field;
        out.push(format!(
            "field {} {}x{} slices {} channels {}",
            f.id,
            f.width,
            f.height,
            f.slices,
            f.channels.len()
        ));
        let ranges = doc.ranges.get_untracked();
        let on = doc.on.get_untracked();
        for (i, ch) in f.channels.iter().enumerate() {
            let r = ranges.get(i).copied().unwrap_or_default();
            out.push(format!(
                "channel {} {} {} {}..{} of {}",
                i + 1,
                channel_name(ch, i),
                if on.get(i).copied().unwrap_or(true) {
                    "on"
                } else {
                    "off"
                },
                mix::raw(r.low),
                mix::raw(r.high),
                mix::raw(opened.tops[i]),
            ));
        }
        out.push(format!(
            "same {} slice {:?} zoom {}",
            doc.same.get_untracked(),
            doc.slice.get_untracked(),
            zoom_now(doc).map_or("–".into(), |z| format!("{:.0}%", z * 100.0)),
        ));
        if let Some(g) = untracked(|| geo(doc)) {
            let level = geometry::level_for(g.zoom, opened.coarse());
            out.push(format!(
                "level {level} of {} · tiles fetched {} · in flight {}",
                opened.coarse(),
                wb.images.tiles.fetched(),
                wb.images.tiles.in_flight()
            ));
        }
        if let Some(((x, y), values)) = doc.values.get_untracked() {
            out.push(format!(
                "{} values {}",
                words::xy(x, y),
                values
                    .iter()
                    .map(|v| mix::raw(*v))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    if let Some(strip) = doc.strip.get_untracked() {
        out.push(format!(
            "strip {} fields · filter {}",
            strip.fields.len(),
            doc.filter.get_untracked().label()
        ));
    }
    out.join("; ")
}

#[cfg(test)]
mod tests {
    use super::square_zoom;

    #[test]
    fn a_square_fills_most_of_the_canvas_around_its_middle() {
        // A 1,000-pixel square in an 850 × 600 canvas: 85% of 600 points.
        let (zoom, centre) = square_zoom([2000.0, 500.0, 3000.0, 1500.0], (850.0, 600.0));
        assert!((zoom - 0.51).abs() < 1e-9);
        assert_eq!(centre, (2500.0, 1000.0));
        // A tiny square stops at the closest zoom.
        let (zoom, _) = square_zoom([0.0, 0.0, 1.0, 1.0], (850.0, 600.0));
        assert_eq!(zoom, super::geometry::ZOOM_MAX);
    }
}
