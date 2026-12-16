//! The blot view, and Lanes and Bands around it (drawn in
//! `docs/design/ui/western-qpcr/` as `lanes` and `bands`): the picture as
//! the device wrote it for looking (dark bands on light, or as saved),
//! the lanes' edges leaning as the measurer has them, the bands' boxes
//! with their numbers in thousands, and a table under it whose columns
//! sit under the lanes. Every coordinate is in the picture's own pixels;
//! the view only scales them (`super::scale_for`).

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use nsh_core::geometry::Axis;
use nsh_core::prelude::*;
use sandhill_proto::{
    BLOT_LADDERS, BLOT_WELL_COUNTS, BlotBackground, BlotBand, BlotLaneHolds, BlotMembrane,
    BlotPicture, BlotRole, GuidedOutcome,
};

use super::pages::{
    Page, button, check_lines, file_name, measured, notes_head, shows, warning_line, warnings,
};
use super::{Asking, Drag, edge_at, in_thousands, lane_at, live, pitch, scale_for, sizes_words};
use crate::look;
use crate::quick::guided::copying::{copies, typed};
use crate::quick::guided::images::view::{Act, Do, Mark, bar, card, dropdown, muted, split};
use crate::quick::guided::reads::view::title;
use crate::quick::guided::view::{bold, column, look_at_note, prose, row, t};
use crate::quick::view::{field, gp, line, pill};
use crate::welcome::widgets::Kind;

/// The column on the left: "Lane", the kDa scale, the table's row names.
const AXIS: f32 = 96.0;
const HEAD: f32 = 22.0;
/// The lanes' edges: a data colour, never the accent.
const EDGE: (u32, u32) = (0x3B78D8, 0x6EA2F2);

fn edge_colour() -> AdaptiveColor {
    look::both(EDGE.0, EDGE.1)
}

/// What is drawn on the picture takes its colour from the picture's own
/// ground, never the theme: dark on a light picture (dark bands on
/// light), light on a dark one (bright bands as saved).
fn on_picture(dark_ground: bool, strong: f32) -> AdaptiveColor {
    let (c, a) = if dark_ground {
        (0xFFFFFF, strong)
    } else {
        (0x1D1D1F, strong)
    };
    look::both_a(c, a, c, a)
}

fn dark_ground(page: &Page, p: &BlotPicture) -> bool {
    page.g.as_saved && !p.dark_bands
}

fn colour_now(colour: AdaptiveColor) -> Hsla {
    if nsh_core::element::dark() {
        colour.dark
    } else {
        colour.light
    }
}

/// The membrane shown, and the picture shown on it.
fn shown<'a>(page: &'a Page) -> Option<(&'a BlotMembrane, &'a BlotPicture)> {
    let b = page.blots;
    let m = b
        .membranes
        .iter()
        .find(|m| m.membrane == page.g.membrane)
        .or_else(|| b.membranes.first())?;
    let picture = page
        .g
        .picture
        .as_ref()
        .and_then(|id| {
            b.pictures
                .iter()
                .find(|p| p.id == *id && p.membrane == m.membrane)
        })
        .or_else(|| {
            b.pictures
                .iter()
                .find(|p| p.membrane == m.membrane && measured(b, p))
        })?;
    Some((m, picture))
}

/// The lanes as they are being changed (an edge dragged shows in the
/// drawing alone, `super::live`).
fn drawn_lanes(page: &Page) -> Vec<(f64, f64)> {
    page.g.lanes.iter().map(|l| (l.left, l.right)).collect()
}

/// How large the picture is drawn: points per pixel across and down,
/// width and height.
#[derive(Clone, Copy, Debug)]
struct Shape {
    fx: f32,
    fy: f32,
    w: f32,
    h: f32,
}

fn shape(page: &Page, p: &BlotPicture, lanes: &[(f64, f64)], least: f32) -> Shape {
    let room = (page.g.width - AXIS - 2.0 * look::GAP_8).max(240.0);
    let tallest = if page.g.large { 760.0 } else { 420.0 };
    let (fx, fy) = scale_for(p.width, p.height, room, tallest, pitch(lanes), least);
    Shape {
        fx,
        fy,
        w: p.width as f32 * fx,
        h: p.height as f32 * fy,
    }
}

/// Each lane's column under the picture: as wide as the room to its
/// nearer neighbour, in points.
fn column_widths(lanes: &[(f64, f64)], s: Shape) -> Vec<f32> {
    let middles: Vec<f64> = lanes.iter().map(|(l, r)| (l + r) / 2.0).collect();
    (0..lanes.len())
        .map(|i| {
            let before = i.checked_sub(1).map(|j| middles[i] - middles[j]);
            let after = middles.get(i + 1).map(|m| m - middles[i]);
            let room = match (before, after) {
                (Some(a), Some(b)) => a.min(b),
                (Some(a), None) | (None, Some(a)) => a,
                (None, None) => lanes[i].1 - lanes[i].0,
            };
            (room as f32 * s.fx - 6.0).max(40.0)
        })
        .collect()
}

fn picture_url(page: &Page, p: &BlotPicture) -> Option<String> {
    let file = if page.g.as_saved {
        p.display_saved.as_ref()
    } else {
        p.display.as_ref()
    }?;
    page.g.shown.get(file).cloned().flatten()
}

/// Where the marker's sizes sit down the picture: (row, kDa).
fn marker_marks(m: &BlotMembrane) -> Vec<(f64, f64)> {
    let mut rows = m.marker_rows.clone();
    rows.sort_by(f64::total_cmp);
    rows.into_iter()
        .zip(m.marker_sizes.iter().copied())
        .collect()
}

/// The lanes' edges, the Not used lanes' crosses and, in Bands, the boxes.
fn overlay(
    lanes: &[(f64, f64)],
    holds: &[BlotLaneHolds],
    slant: f64,
    height: f64,
    s: Shape,
    boxes: Vec<(BlotBand, bool)>,
    ground: bool,
) -> View {
    let p = gp();
    let (base, holds) = (lanes.to_vec(), holds.to_vec());
    let (plain, picked_colour) = (on_picture(ground, 0.75), edge_colour());
    let drawn = canvas(move || {
        let lanes = super::dragged(&base, live().get());
        let f = f64::from(s.fx);
        let fy = s.fy;
        let edge = colour_now(edge_colour());
        let cross = colour_now(p.muted);
        let mut paint = Painter::new().line_width(1.0);
        for (i, &(l, r)) in lanes.iter().enumerate() {
            for x in [l, r] {
                paint = paint
                    .stroke_color(edge)
                    .begin_path()
                    .move_to((x * f) as f32, 0.0)
                    .line_to((edge_at(x, slant, height) * f) as f32, s.h)
                    .stroke();
            }
            if holds.get(i) == Some(&BlotLaneHolds::NotUsed) {
                paint = paint
                    .stroke_color(cross)
                    .begin_path()
                    .move_to((l * f) as f32, 0.0)
                    .line_to((edge_at(r, slant, height) * f) as f32, s.h)
                    .move_to((r * f) as f32, 0.0)
                    .line_to((edge_at(l, slant, height) * f) as f32, s.h)
                    .stroke();
            }
        }
        for (band, picked) in &boxes {
            let Some(&(l, r)) = lanes.get(band.lane as usize) else {
                continue;
            };
            let colour = if band.saturated > 0 {
                colour_now(p.warn)
            } else if *picked {
                colour_now(picked_colour)
            } else {
                colour_now(plain)
            };
            let (top, bottom) = (band.top, band.bottom);
            let corner = |x: f64, y: f64| ((edge_at(x, slant, y) * f) as f32, y as f32 * fy);
            let (a, b, c, d) = (
                corner(l, top),
                corner(r, top),
                corner(r, bottom),
                corner(l, bottom),
            );
            paint = paint
                .stroke_color(colour)
                .line_width(if *picked { 2.0 } else { 1.25 })
                .begin_path()
                .move_to(a.0, a.1)
                .line_to(b.0, b.1)
                .line_to(c.0, c.1)
                .line_to(d.0, d.1)
                .close_path()
                .stroke()
                .line_width(1.0);
        }
        paint
    })
    .size_full()
    .pointer_events(PointerEvents::None);
    view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .pointer_events(PointerEvents::None)
        .child(drawn)
}

/// A handle on a lane's edge, dragged across.
fn edge_handle(d: &Do, lane: usize, right: bool, x: f32, s: Shape) -> View {
    let (moving, done) = (
        d.with(move |wb, by: f64| wb.blots_drag(lane, right, by, false)),
        d.with(move |wb, by: f64| wb.blots_drag(lane, right, by, true)),
    );
    let f = f64::from(s.fx);
    let handle = nsh_base::resize_handle()
        .axis(Axis::Horizontal)
        .accessibility_label(format!(
            "Lane {}'s {} edge",
            lane + 1,
            if right { "right" } else { "left" }
        ))
        .test_id(&format!(
            "blots-edge-{}-{}",
            lane + 1,
            if right { "right" } else { "left" }
        ))
        .on_drag_move(move |by: &Points| moving(f64::from(by.0) / f))
        .on_drag_end(move |by: &Points| done(f64::from(by.0) / f));
    view()
        .absolute()
        .top(px(0.0))
        .h(px(s.h))
        .left(px(x))
        .w(px(0.0))
        .child(handle)
}

/// Lane numbers over the picture, the kDa scale beside it.
fn frame_head(lanes: &[(f64, f64)], s: Shape) -> View {
    let p = gp();
    let mut head = view().relative().h(px(HEAD)).w(px(AXIS + s.w)).child(
        line("Lane", p.muted)
            .absolute()
            .left(px(0.0))
            .top(px(2.0))
            .w(px(AXIS - look::GAP_8))
            .text_right(),
    );
    for (i, &(l, r)) in lanes.iter().enumerate() {
        let x = AXIS + ((l + r) / 2.0) as f32 * s.fx;
        head = head.child(
            line(format!("{}", i + 1), p.muted)
                .absolute()
                .left(px(x - 16.0))
                .w(px(32.0))
                .top(px(2.0))
                .text_center(),
        );
    }
    head
}

fn kda_axis(m: &BlotMembrane, s: Shape) -> View {
    let p = gp();
    let mut axis = view()
        .absolute()
        .left(px(0.0))
        .top(px(0.0))
        .w(px(AXIS))
        .h(px(s.h));
    let marks = marker_marks(m);
    if marks.is_empty() {
        return axis;
    }
    axis = axis.child(
        line("kDa", p.muted)
            .absolute()
            .top(px(-2.0))
            .right(px(look::GAP_8 + 10.0)),
    );
    for (row, size) in marks {
        let y = row as f32 * s.fy;
        axis = axis.child(
            line(format!("{} -", sizes_words(&[size])), p.muted)
                .absolute()
                .top(px(y - 7.0))
                .right(px(look::GAP_4))
                .text_right(),
        );
    }
    axis
}

/// The picture with its lanes (and in Bands its boxes): dragged edges in
/// Lanes, clicks in Bands.
fn picture_view(
    page: &Page,
    d: &Do,
    m: &BlotMembrane,
    p: &BlotPicture,
    s: Shape,
    lanes: &[(f64, f64)],
    bands: bool,
) -> View {
    let pal = gp();
    let holds: Vec<BlotLaneHolds> = page.g.lanes.iter().map(|l| l.holds).collect();
    let height = f64::from(p.height);
    let mut boxes = Vec::new();
    if bands {
        for b in page.blots.bands.iter().filter(|b| b.picture == p.id) {
            boxes.push((b.clone(), page.g.lane == Some(b.lane)));
        }
    }
    let mut holder = view()
        .absolute()
        .left(px(AXIS))
        .top(px(0.0))
        .w(px(s.w))
        .h(px(s.h))
        .overflow_hidden()
        .bg(pal.panel)
        .test_id("blots-picture");
    holder = match picture_url(page, p) {
        Some(url) => holder.child(
            image(url)
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .w(px(s.w))
                .h(px(s.h))
                .object_fit(ResizeMode::Stretch),
        ),
        None => holder
            .items_center()
            .justify_center()
            .child(line("Loading…", pal.muted)),
    };
    // The lane picked in Bands, shaded down its length.
    if bands
        && let Some(lane) = page.g.lane
        && let Some(&(l, r)) = lanes.get(lane as usize)
    {
        let slant = m.slant;
        let f = f64::from(s.fx);
        let shade = on_picture(dark_ground(page, p), 0.08);
        holder = holder.child(
            canvas(move || {
                let fill = colour_now(shade);
                Painter::new()
                    .fill_color(fill)
                    .begin_path()
                    .move_to((l * f) as f32, 0.0)
                    .line_to((r * f) as f32, 0.0)
                    .line_to((edge_at(r, slant, height) * f) as f32, s.h)
                    .line_to((edge_at(l, slant, height) * f) as f32, s.h)
                    .close_path()
                    .fill()
            })
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .pointer_events(PointerEvents::None),
        );
    }
    let ground = dark_ground(page, p);
    holder = holder.child(overlay(lanes, &holds, m.slant, height, s, boxes, ground));
    if bands {
        for b in page.blots.bands.iter().filter(|b| b.picture == p.id) {
            let Some(&(l, r)) = lanes.get(b.lane as usize) else {
                continue;
            };
            let x = ((edge_at(l, m.slant, b.bottom) + edge_at(r, m.slant, b.bottom)) / 2.0) as f32
                * s.fx;
            let colour = if b.saturated > 0 {
                pal.warn
            } else if b.faint {
                on_picture(ground, 0.45)
            } else {
                on_picture(ground, 0.9)
            };
            holder = holder.child(
                line(in_thousands(b.volume), colour)
                    .absolute()
                    .left(px(x - 30.0))
                    .w(px(60.0))
                    .top(px(b.bottom as f32 * s.fy + 2.0))
                    .text_center()
                    .pointer_events(PointerEvents::None),
            );
        }
        // A click: the lane under it and the row, in the picture's pixels.
        let at = Rc::new(Cell::new((0.0_f64, 0.0_f64)));
        let at2 = at.clone();
        let total = p.role == BlotRole::LoadingTotal;
        let (fx, fy, slant) = (f64::from(s.fx), f64::from(s.fy), m.slant);
        let lanes_now = lanes.to_vec();
        let click = d.with(move |wb, (lane, row): (u32, f64)| {
            if total {
                wb.blots_select_lane(lane);
            } else {
                wb.blots_click(lane, row);
            }
        });
        holder = holder
            .cursor(Cursor::Crosshair)
            .on_mouse_move(move |e: &MouseEvent| {
                at2.set((f64::from(e.position.x.0), f64::from(e.position.y.0)));
            })
            .on_press(move || {
                let (x, y) = at.get();
                let (x, y) = (x / fx, y / fy);
                if let Some(lane) = lane_at(&lanes_now, slant, x, y) {
                    click((lane as u32, y));
                }
            });
    } else {
        let height_mid = height / 2.0;
        for (i, &(l, r)) in lanes.iter().enumerate() {
            for (right, edge) in [(false, l), (true, r)] {
                let x = edge_at(edge, m.slant, height_mid) as f32 * s.fx;
                holder = holder.child(edge_handle(d, i, right, x, s));
            }
        }
    }
    view()
        .relative()
        .w(px(AXIS + s.w))
        .h(px(s.h))
        .flex_none()
        .child(kda_axis(m, s))
        .child(holder)
}

/// A row of the table under the picture: its name, then one cell under
/// each lane.
fn lane_row(
    name: &str,
    lanes: &[(f64, f64)],
    slant: f64,
    height: f64,
    s: Shape,
    cells: Vec<View>,
) -> View {
    let p = gp();
    let mut r = view()
        .relative()
        .h(move || px(look::row()))
        .w(px(AXIS + s.w))
        .border_b(px(look::HAIRLINE))
        .border_b_color(p.line)
        .child(
            line(name.to_string(), p.muted)
                .absolute()
                .left(px(look::GAP_8))
                .top(px(look::GAP_6))
                .w(px(AXIS - look::GAP_12))
                .number_of_lines(1),
        );
    let widths = column_widths(lanes, s);
    for (i, cell) in cells.into_iter().enumerate() {
        let Some(&(l, rr)) = lanes.get(i) else {
            continue;
        };
        let (a, b) = (edge_at(l, slant, height), edge_at(rr, slant, height));
        let width = widths[i] + 4.0;
        let x = AXIS + ((a + b) / 2.0) as f32 * s.fx - width / 2.0;
        r = r.child(
            view()
                .absolute()
                .left(px(x))
                .w(px(width))
                .top(px(0.0))
                .h_full()
                .items_center()
                .justify_center()
                .child(cell),
        );
    }
    r
}

fn centred(s: impl Into<String>) -> View {
    view().child(t(s.into()).number_of_lines(1).text_center())
}

thread_local! {
    /// Where the blot view is scrolled across, with the key of the picture
    /// and scale it was scrolled on: the page is built again after each
    /// change, and the new view goes back there, not to the left edge.
    static ACROSS: RefCell<Option<(String, f32)>> = const { RefCell::new(None) };
}

/// Where the blot view starts, in points across, when the picture is
/// drawn wider than the `room` it has (None when it fits): a little
/// before the first lane, so a scan whose lanes sit in its middle
/// (Starost's ChemiDoc blot in phase 5's real run) doesn't open on its
/// empty left edge.
pub(super) fn start_at(
    lanes: &[(f64, f64)],
    slant: f64,
    height: f64,
    fx: f32,
    w: f32,
    room: f32,
) -> Option<f32> {
    if AXIS + w <= room {
        return None;
    }
    let first = lanes
        .iter()
        .map(|&(l, _)| edge_at(l, slant, height / 2.0))
        .fold(f64::INFINITY, f64::min);
    let x = AXIS + first as f32 * fx - 3.0 * look::GAP_8;
    Some(if first.is_finite() && x > AXIS {
        x
    } else {
        0.0
    })
}

/// The box around the blot view: its bar on top, the picture, the table.
/// `start` keys a picture drawn wider than its room, and says where it
/// first opens; after that it opens where it was last scrolled to.
fn frame(bar_row: View, body: View, start: Option<(String, f32)>) -> View {
    let p = gp();
    let scroller = element_ref();
    let to = start.as_ref().map(|(key, x)| {
        ACROSS.with(|a| match &*a.borrow() {
            Some((k, at)) if k == key => *at,
            _ => *x,
        })
    });
    let key = start.map(|(key, _)| key);
    let placed = Rc::new(Cell::new(false));
    view()
        .w_full()
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .overflow_hidden()
        .child(
            bar_row
                .px(px(look::GAP_8))
                .py(px(look::GAP_4))
                .border_b(px(look::HAIRLINE))
                .border_b_color(p.line),
        )
        .child(
            scroll()
                .horizontal()
                .w_full()
                .element_ref(&scroller)
                .on_scroll(move |e: &ScrollEvent| {
                    if let Some(key) = &key {
                        ACROSS.with(|a| *a.borrow_mut() = Some((key.clone(), e.offset.x.0)));
                    }
                })
                .on_layout(move |_: &Bounds<Points>| {
                    if let Some(x) = to.filter(|&x| x > 0.0)
                        && !placed.replace(true)
                    {
                        request_animation_frame(move |_| {
                            scroller.scroll_to(point(px(x), px(0.0)), false);
                        });
                    }
                })
                .child(body.p(px(look::GAP_8))),
        )
}

/// The start for the view of `p`: keyed by the picture, its first lane
/// and its scale, so it moves again only when one of them changes.
fn started(
    page: &Page,
    p: &BlotPicture,
    m: &BlotMembrane,
    lanes: &[(f64, f64)],
    s: Shape,
) -> Option<(String, f32)> {
    let x = start_at(lanes, m.slant, f64::from(p.height), s.fx, s.w, page.g.width)?;
    Some((
        format!("{}:{}:{:.3}:{}", p.id, m.membrane, s.fx, x.round()),
        x,
    ))
}

fn measured_width(d: &Do) -> impl Fn(&Bounds<Points>) + 'static {
    let wb = d.0.clone();
    move |frame: &Bounds<Points>| {
        if let Some(wb) = &wb {
            wb.blots_width(frame.size.width.0);
        }
    }
}

fn larger(page: &Page, d: &Do) -> View {
    let large = page.g.large;
    let act = d.act(|wb| wb.blots_large());
    look::icon_button("pane.maximize", false, move || large)
        .tooltip(look::tip(if large { "Smaller" } else { "Larger" }))
        .label(if large { "Smaller" } else { "Larger" })
        .test_id("blots-larger")
        .on_press(move || act())
}

fn membrane_pills(page: &Page, d: &Do) -> Option<View> {
    let b = page.blots;
    if b.membranes.len() < 2 {
        return None;
    }
    let mut pills = row().gap(px(look::GAP_2));
    for m in &b.membranes {
        let n = m.membrane;
        let act = d.act(move |wb| wb.blots_show_membrane(n));
        pills = pills.child(pill(
            &format!("Membrane {n}"),
            page.g.membrane == n,
            move || act(),
        ));
    }
    Some(pills)
}

fn picture_pills(page: &Page, d: &Do, m: &BlotMembrane, p: &BlotPicture, total_last: bool) -> View {
    let b = page.blots;
    let mut on: Vec<&BlotPicture> = b
        .pictures
        .iter()
        .filter(|q| q.membrane == m.membrane && measured(b, q))
        .collect();
    // Lanes: the total-protein picture first, as it finds them; Bands: last.
    on.sort_by_key(|q| (q.role == BlotRole::LoadingTotal) == total_last);
    let mut pills = row().gap(px(look::GAP_2));
    for q in on {
        let id = q.id.clone();
        let act = d.act(move |wb| wb.blots_show_picture(id.clone()));
        pills = pills.child(pill(&shows(q), q.id == p.id, move || act()));
    }
    pills
}

// ---- Lanes ---------------------------------------------------------------------

fn found_words(page: &Page, m: &BlotMembrane) -> String {
    let n = page.g.lanes.len();
    let on: Vec<String> = m
        .found_on
        .iter()
        .filter_map(|id| page.blots.pictures.iter().find(|p| p.id == *id))
        .map(shows)
        .collect();
    if m.by_hand {
        format!("{n} lanes, placed by hand")
    } else if on.len() == 1 {
        format!("{n} lanes, found on {}", on[0])
    } else {
        format!("{n} lanes, found on the pictures together")
    }
}

fn lanes_explained(page: &Page, m: &BlotMembrane) -> String {
    let total = m.found_on.len() == 1
        && page
            .blots
            .pictures
            .iter()
            .any(|p| p.id == m.found_on[0] && p.role == BlotRole::LoadingTotal);
    format!(
        "Sandhill found the lanes on {}. Drag an edge to move it, and say what each lane holds. The same lanes are used on every picture of this membrane.",
        if total {
            "the total-protein picture"
        } else {
            "the membrane’s pictures added together"
        }
    )
}

/// A lane's Holds menu, `width` wide; its word is chosen for `narrowest`,
/// the row's narrowest column, so the row says it one way throughout.
fn holds_menu(d: &Do, lane: usize, now: BlotLaneHolds, width: f32, narrowest: f32) -> View {
    let mut items: Vec<Option<(String, bool, Act)>> = [
        BlotLaneHolds::Sample,
        BlotLaneHolds::Marker,
        BlotLaneHolds::Series,
        BlotLaneHolds::Empty,
        BlotLaneHolds::NotUsed,
    ]
    .iter()
    .map(|&h| {
        Some((
            h.label().to_string(),
            h == now,
            d.act(move |wb| wb.blots_holds(lane, h)),
        ))
    })
    .collect();
    items.push(None);
    items.push(Some((
        "Remove This Lane…".to_string(),
        false,
        d.act(move |wb| wb.blots_remove_ask(Some(lane))),
    )));
    let id = format!("blots-holds-{}", lane + 1);
    let font = format!("{}px system-ui", look::small());
    let measure = |word: &str| nsh_core::element::measure_text(&font, word).0;
    match holds_word(now, narrowest, look::icon_tick(), measure) {
        (word, false) => crate::quick::guided::images::view::dropdown_with(word, width, &id, items),
        (word, true) => crate::quick::guided::images::view::dropdown_compact(
            word,
            now.label(),
            width,
            &id,
            items,
        ),
    }
}

/// What a lane's Holds menu says in `width` points, its arrow `arrow`
/// points wide and its words `measure`d by the text engine, and whether
/// it is drawn compact (no arrow, less padding): the word with its arrow
/// when it fits, else the word alone, else a short form. Under a
/// low-resolution scan's narrow lanes the menus showed only "…" (phase 5's
/// real run), and a guess at the text's width cut "Empty" short.
pub(super) fn holds_word(
    holds: BlotLaneHolds,
    width: f32,
    arrow: f32,
    measure: impl Fn(&str) -> f32,
) -> (&'static str, bool) {
    // Half a point spare; the border is a hairline either side.
    let fits = |word: &str, room: f32| measure(word) + 0.5 <= room;
    let border = 2.0 * look::HAIRLINE;
    let full = holds.label();
    if fits(
        full,
        width - 2.0 * look::GAP_6 - look::GAP_4 - arrow - border,
    ) {
        return (full, false);
    }
    if fits(full, width - 2.0 * look::GAP_2 - border) {
        return (full, true);
    }
    let short = match holds {
        BlotLaneHolds::Sample => "Samp.",
        BlotLaneHolds::Marker => "Mark.",
        BlotLaneHolds::Series => "Ser.",
        BlotLaneHolds::Empty => "Emp.",
        BlotLaneHolds::NotUsed => "Off",
    };
    (short, true)
}

fn lanes_table(
    page: &Page,
    d: &Do,
    lanes: &[(f64, f64)],
    slant: f64,
    height: f64,
    s: Shape,
) -> View {
    let samples: BTreeMap<String, (String, String)> = page
        .g
        .samples
        .iter()
        .map(|r| {
            (
                r.sample.clone(),
                (r.group.get_untracked(), r.experiment.get_untracked()),
            )
        })
        .collect();
    let widths = column_widths(lanes, s);
    let width = |i: usize| -> f32 { widths.get(i).copied().unwrap_or(60.0) };
    let narrowest = widths.iter().copied().fold(f32::INFINITY, f32::min);
    let mut holds = Vec::new();
    let mut names = Vec::new();
    let mut groups = Vec::new();
    let mut experiments = Vec::new();
    for (i, l) in page.g.lanes.iter().enumerate() {
        holds.push(holds_menu(d, i, l.holds, width(i), narrowest));
        if l.holds == BlotLaneHolds::Sample {
            names.push(
                view()
                    .child(
                        field(l.sample, "Name")
                            .w(px(width(i)))
                            .test_id(&format!("blots-sample-{}", i + 1)),
                    )
                    .child(typed(l.sample)),
            );
            let typed = l.sample.get_untracked();
            let (g, e) = samples
                .get(typed.trim())
                .cloned()
                .unwrap_or_else(|| ("–".into(), "–".into()));
            groups.push(centred(if g.is_empty() { "–".into() } else { g }));
            experiments.push(centred(if e.is_empty() { "–".into() } else { e }));
        } else {
            names.push(centred("–"));
            groups.push(centred("–"));
            experiments.push(centred("–"));
        }
    }
    // Phase 5: each lane's load, from the loading order.
    let loads: Option<Vec<View>> = page.g.lanes.iter().any(|l| l.load_ug.is_some()).then(|| {
        page.g
            .lanes
            .iter()
            .map(|l| {
                centred(
                    l.load_ug
                        .map_or_else(|| "–".to_string(), |u| format!("{u}")),
                )
            })
            .collect()
    });
    copies(column())
        .gap(px(0.0))
        .child(lane_row("Holds", lanes, slant, height, s, holds))
        .child(lane_row("Sample", lanes, slant, height, s, names))
        .child(lane_row("Group", lanes, slant, height, s, groups))
        .child(lane_row("Experiment", lanes, slant, height, s, experiments))
        .children(loads.map(|loads| lane_row("Load, µg", lanes, slant, height, s, loads)))
}

fn removing_row(page: &Page, d: &Do) -> Option<View> {
    let lane = page.g.removing?;
    let p = gp();
    let cancel = d.act(|wb| wb.blots_remove_ask(None));
    let escape = cancel.clone();
    look::on_escape(move || escape());
    Some(
        row()
            .gap(px(look::GAP_8))
            .items_center()
            .min_h(move || px(look::row()))
            .test_id("blots-remove-ask")
            .child(t(format!("Remove lane {}?", lane + 1)).font_weight(FontWeight::SEMIBOLD))
            .child(line(
                "Its edges and sample name go; the pictures stay as they are.",
                p.muted,
            ))
            .child(button(
                "Cancel",
                Kind::Plain,
                true,
                "blots-remove-cancel",
                cancel,
            ))
            .child(button(
                "Remove",
                Kind::Danger,
                !page.g.sending,
                "blots-remove",
                d.act(move |wb| wb.blots_remove_lane(lane)),
            )),
    )
}

fn asking_box(page: &Page, d: &Do) -> Option<View> {
    let (asking, value) = page.g.asking?;
    let p = gp();
    let cancel = button(
        "Cancel",
        Kind::Plain,
        true,
        "blots-ask-cancel",
        d.act(|wb| wb.blots_ask(None)),
    );
    let mut b = column().gap(px(look::GAP_6)).test_id("blots-ask");
    match asking {
        Asking::HowMany => {
            let mut counts = row().gap(px(look::GAP_2));
            for n in BLOT_WELL_COUNTS {
                counts = counts.child(pill(
                    &n.to_string(),
                    value.get() == n.to_string(),
                    move || value.set(n.to_string()),
                ));
            }
            b = b
                .child(muted("How many lanes? Sandhill places that many even lanes between the first lane’s left edge and the last one’s right edge; drag each edge after."))
                .child(
                    row()
                        .gap(px(look::GAP_8))
                        .items_center()
                        .child(counts)
                        .child(field(value, "Lanes").w(px(64.0)).test_id("blots-how-many"))
                        .child(cancel)
                        .child(button(
                            "Place the Lanes",
                            Kind::Plain,
                            !page.g.sending,
                            "blots-how-many-apply",
                            d.act(|wb| wb.blots_answer()),
                        )),
                );
        }
        Asking::Straighten => {
            b = b
                .child(muted("Turn the pictures by a few degrees when the gel ran at a slant: plus turns them clockwise. The lanes are found again on the turned pictures, and the methods say by how much."))
                .child(
                    row()
                        .gap(px(look::GAP_8))
                        .items_center()
                        .child(field(value, "Degrees").w(px(80.0)).test_id("blots-turn"))
                        .child(t("degrees"))
                        .child(cancel)
                        .child(button(
                            "Turn and Find the Lanes",
                            Kind::Plain,
                            !page.g.sending,
                            "blots-turn-apply",
                            d.act(|wb| wb.blots_answer()),
                        )),
                );
        }
        Asking::Paste => {
            let n = super::loading_order(&value.get()).len();
            b = b
                .child(muted("Paste one name for each lane that holds a sample, from left to right: a row or a column of a spreadsheet, or a list."))
                .child(
                    nsh_core::element::input()
                        .multiline(true)
                        .value(move || value.get())
                        .on_change(move |text: &str| value.set(text.to_string()))
                        .h(px(96.0))
                        .w_full()
                        .max_w(px(760.0))
                        .px(px(look::GAP_8))
                        .py(px(look::GAP_4))
                        .rounded(px(look::CONTROL_RADIUS))
                        .border(px(look::HAIRLINE))
                        .border_color(p.control_edge)
                        .text_size(move || px(look::small()))
                        .test_id("blots-paste-field"),
                )
                .child(
                    row()
                        .gap(px(look::GAP_8))
                        .items_center()
                        .child(muted(format!(
                            "{n} {}.",
                            if n == 1 { "name" } else { "names" }
                        )))
                        .child(cancel)
                        .child(button(
                            "Use These Names",
                            Kind::Plain,
                            n > 0 && !page.g.sending,
                            "blots-paste-apply",
                            d.act(|wb| wb.blots_answer()),
                        )),
                );
        }
        Asking::Sizes => {
            let mut ladders = row().gap(px(look::GAP_2));
            for (name, sizes) in BLOT_LADDERS {
                let act = d.act(move |wb| wb.blots_ladder(sizes));
                ladders = ladders.child(pill(name, false, move || act()));
            }
            b = b
                .child(muted("The marker’s sizes in kDa, from the top of the gel, or one of the common ladders."))
                .child(ladders)
                .child(
                    row()
                        .gap(px(look::GAP_8))
                        .items_center()
                        .child(field(value, "250, 150, 100, 75, 50").w(px(360.0)).test_id("blots-sizes"))
                        .child(cancel)
                        .child(button(
                            "Use These Sizes",
                            Kind::Plain,
                            !page.g.sending,
                            "blots-sizes-apply",
                            d.act(|wb| wb.blots_answer()),
                        )),
                );
        }
    }
    Some(b)
}

fn tool_row(label: &str, id: &str, about: &str, on: bool, act: Act) -> View {
    row()
        .gap(px(look::GAP_8))
        .items_center()
        .child(button(label, Kind::Plain, on, id, act))
        .child(muted(about.to_string()))
}

fn samples_words(page: &Page) -> String {
    let mut order: Vec<String> = Vec::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut experiments = std::collections::BTreeSet::new();
    let names: BTreeMap<&str, (String, String)> = page
        .g
        .samples
        .iter()
        .map(|r| {
            (
                r.sample.as_str(),
                (r.group.get_untracked(), r.experiment.get_untracked()),
            )
        })
        .collect();
    for l in page
        .g
        .lanes
        .iter()
        .filter(|l| l.holds == BlotLaneHolds::Sample)
    {
        let typed = l.sample.get_untracked();
        let Some((group, experiment)) = names.get(typed.trim()) else {
            continue;
        };
        if !order.contains(group) {
            order.push(group.clone());
        }
        *counts.entry(group.clone()).or_default() += 1;
        if !experiment.is_empty() {
            experiments.insert(experiment.clone());
        }
    }
    if order.is_empty() {
        return "Name the sample in each lane: the group and experiment are guessed from the names (Veh_1 is group Veh, experiment 1).".into();
    }
    let groups = match order.as_slice() {
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        [] => String::new(),
    };
    let same = counts.values().all(|&n| Some(&n) == counts.values().next());
    let n = counts.values().next().copied().unwrap_or(0);
    let e = experiments.len();
    let lanes = if same {
        format!(
            "{groups}: {n} {} each",
            if n == 1 { "lane" } else { "lanes" }
        )
    } else {
        let parts: Vec<String> = order.iter().map(|g| format!("{g} {}", counts[g])).collect();
        format!("{}: lanes", parts.join(", "))
    };
    if e > 0 && same && e == n {
        format!("{lanes}, one from each of {e} experiments.")
    } else if e > 0 {
        format!(
            "{lanes}, from {e} {}.",
            if e == 1 { "experiment" } else { "experiments" }
        )
    } else {
        format!("{lanes}.")
    }
}

pub fn lanes_body(page: &Page, d: &Do) -> View {
    let Some((m, p)) = shown(page) else {
        return column()
            .gap(px(look::GAP_8))
            .child(title("Lanes"))
            .child(prose(
                "Continue Your blots first: the lanes are found on each membrane’s pictures.",
            ));
    };
    let head = column()
        .gap(px(look::GAP_8))
        .child(title("Lanes"))
        .child(prose(lanes_explained(page, m)));
    let lanes = drawn_lanes(page);
    let s = shape(page, p, &lanes, 76.0);
    let height = f64::from(p.height);
    let busy = page.g.sending;
    let bar_row = row()
        .gap(px(look::GAP_8))
        .items_center()
        .child(picture_pills(page, d, m, p, false))
        .child(muted(found_words(page, m)))
        .child(view().flex_1())
        .child(button(
            "Add a Lane",
            Kind::Plain,
            !busy,
            "blots-add-lane",
            d.act(|wb| wb.blots_add_lane()),
        ))
        .child(button(
            "Find the Lanes Again",
            Kind::Plain,
            !busy,
            "blots-find-lanes",
            d.act(|wb| wb.blots_find_lanes(None, None)),
        ))
        .child(larger(page, d));
    let body = column()
        .gap(px(0.0))
        .child(frame_head(&lanes, s))
        .child(picture_view(page, d, m, p, s, &lanes, false))
        .child(lanes_table(page, d, &lanes, m.slant, height, s));
    let mut results = column()
        .gap(px(look::GAP_8))
        .w_full()
        .on_layout(measured_width(d));
    if let Some(error) = &page.g.error {
        results = results.child(line(error.clone(), gp().err).max_w(px(760.0)));
    }
    results = results
        .children(membrane_pills(page, d))
        .child(frame(bar_row, body, started(page, p, m, &lanes, s)).test_id("blots-lanes"))
        .children(removing_row(page, d))
        .children(asking_box(page, d))
        .children(
            (!crate::quick::guided::blots::plan_lanes(page.blots, m.membrane).is_empty()).then(|| {
                tool_row(
                    "Use the Loading Order Again",
                    "blots-plan-again",
                    &format!(
                        "From Experiment design, gel {}: puts back any name changed here.",
                        m.membrane
                    ),
                    !busy,
                    d.act(|wb| wb.blots_plan_again()),
                )
            }),
        )
        .child(tool_row(
            "Paste the Loading Order…",
            "blots-paste",
            "One name for each lane, from a spreadsheet or your notebook: Sandhill fills in the row.",
            !busy,
            d.act(|wb| wb.blots_ask(Some(Asking::Paste))),
        ))
        .child(tool_row(
            "Straighten…",
            "blots-straighten",
            "Turns the picture when the gel ran at a slant, before the lanes are found.",
            !busy,
            d.act(|wb| wb.blots_ask(Some(Asking::Straighten))),
        ))
        .child(tool_row(
            "How Many Lanes?…",
            "blots-how-many-open",
            "Places that many even lanes between two ends, for when the lanes found aren’t right.",
            !busy,
            d.act(|wb| wb.blots_ask(Some(Asking::HowMany))),
        ));
    let checks = &page.blots.lane_checks;
    let mut notes = column().gap(px(look::GAP_6)).child(notes_head(checks));
    notes = check_lines(notes, checks);
    let marker = page
        .g
        .lanes
        .iter()
        .position(|l| l.holds == BlotLaneHolds::Marker);
    let sizes_card = card("Marker sizes", 300.0)
        .child(muted(match (marker, m.marker_sizes.is_empty()) {
            (Some(i), false) => format!(
                "Lane {}, from the top: {} kDa. They give every band its size, here and on the figure.",
                i + 1,
                sizes_words(&m.marker_sizes)
            ),
            (Some(i), true) => format!(
                "Lane {} holds the marker. Type its sizes, or pick its ladder, to give every band its size in kDa.",
                i + 1
            ),
            (None, _) => "No lane holds a marker: the bands have no size in kDa. Say which lane holds it to give them one.".to_string(),
        }))
        .child(button(
            if m.marker_sizes.is_empty() {
                "Type the Sizes…"
            } else {
                "Change the Sizes…"
            },
            Kind::Plain,
            marker.is_some() && !busy,
            "blots-sizes-open",
            d.act(|wb| wb.blots_ask(Some(Asking::Sizes))),
        ));
    let confirmed = m.confirmed;
    let samples_card = card("Samples", 300.0)
        .child(muted(samples_words(page)))
        .child(muted(
            "An experiment is cells grown and treated on another day. It is what counts as one replicate.",
        ))
        .child(button(
            if confirmed {
                "Confirmed"
            } else {
                "Confirm the Lanes and Samples"
            },
            Kind::Primary,
            !confirmed && !busy,
            "blots-confirm-lanes",
            d.act(|wb| wb.blots_confirm_lanes()),
        ));
    notes = notes
        .child(sizes_card)
        .child(samples_card)
        .child(look_at_note("every blue line should run between two lanes, not through one. A lane that bends or runs into its neighbour gives its neighbour some of its signal."));
    split(page.wide, head, results, notes)
}

pub fn lanes_footer(page: &Page, d: &Do) -> View {
    let all = !page.blots.membranes.is_empty() && page.blots.membranes.iter().all(|m| m.confirmed);
    let (mark, message) = if all {
        (
            Mark::Ok,
            "The lanes and samples are confirmed. Continue to Your samples.".to_string(),
        )
    } else {
        (
            Mark::Warn,
            "Confirm the lanes and samples to continue.".to_string(),
        )
    };
    bar(
        mark,
        message,
        vec![button(
            "Continue",
            Kind::Primary,
            all && !page.g.sending,
            "guided-continue",
            d.act(|wb| {
                wb.update_quick(|q| q.step_open = Some(sandhill_proto::GuidedStepId::Samples))
            }),
        )],
    )
}

// ---- Bands ----------------------------------------------------------------------

/// The pictures with bands on the membrane, in the table's order: the
/// proteins asked for, then total protein.
fn table_rows<'a>(page: &'a Page, m: &BlotMembrane) -> Vec<(String, &'a BlotPicture, Option<u32>)> {
    let b = page.blots;
    let mut rows = Vec::new();
    for p in b
        .pictures
        .iter()
        .filter(|p| p.membrane == m.membrane && measured(b, p) && p.role != BlotRole::LoadingTotal)
    {
        // Each band by its own name: "HSP90, PTEN" names a picture's
        // bands from the top.
        for (band, name) in sandhill_proto::blot_band_names(b, &p.id) {
            if b.bands.iter().any(|x| x.picture == p.id && x.band == band) {
                rows.push((name, p, Some(band)));
            }
        }
    }
    for p in b
        .pictures
        .iter()
        .filter(|p| p.membrane == m.membrane && measured(b, p) && p.role == BlotRole::LoadingTotal)
    {
        if b.totals.iter().any(|t| t.picture == p.id) {
            rows.push(("Total".to_string(), p, None));
        }
    }
    rows
}

fn bands_table(
    page: &Page,
    d: &Do,
    m: &BlotMembrane,
    lanes: &[(f64, f64)],
    height: f64,
    s: Shape,
) -> View {
    let pal = gp();
    let b = page.blots;
    let pick = |i: usize| -> Act { d.act(move |wb| wb.blots_select_lane(i as u32)) };
    let picked = page.g.lane;
    let shade = |i: usize, v: View| -> View {
        let act = pick(i);
        let v = v
            .w_full()
            .h_full()
            .items_center()
            .justify_center()
            .on_press(move || act());
        if picked == Some(i as u32) {
            v.bg(pal.ink(8.0))
        } else {
            v
        }
    };
    let names: Vec<View> = page
        .g
        .lanes
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let said = match l.holds {
                BlotLaneHolds::Sample => l.sample.get_untracked(),
                BlotLaneHolds::Marker => "M".into(),
                _ => "–".into(),
            };
            shade(i, view().child(t(said).number_of_lines(1)))
        })
        .collect();
    let mut table = copies(column())
        .gap(px(0.0))
        .child(lane_row("Sample", lanes, m.slant, height, s, names));
    for (name, p, band) in table_rows(page, m) {
        let cells: Vec<View> = (0..lanes.len())
            .map(|i| {
                let lane = i as u32;
                let (said, colour) = match band {
                    Some(band) => b
                        .bands
                        .iter()
                        .find(|x| x.picture == p.id && x.band == band && x.lane == lane)
                        .map_or(("–".to_string(), pal.muted), |x| {
                            (
                                in_thousands(x.volume),
                                if x.saturated > 0 {
                                    pal.warn
                                } else if x.faint {
                                    pal.muted
                                } else {
                                    pal.text
                                },
                            )
                        }),
                    None => b
                        .totals
                        .iter()
                        .find(|x| x.picture == p.id && x.lane == lane)
                        .map_or(("–".to_string(), pal.muted), |x| {
                            (in_thousands(x.volume), pal.text)
                        }),
                };
                shade(i, view().child(line(said, colour).number_of_lines(1)))
            })
            .collect();
        table = table.child(lane_row(&name, lanes, m.slant, height, s, cells));
    }
    table
}

fn background_words(b: BlotBackground) -> &'static str {
    match b {
        BlotBackground::UnderProfile => {
            "Its box runs from the dip above the band to the dip below it on the lane’s profile, or, with The whole band, out to where the band falls back to its background, so a band with two peaks is measured whole. The background is the line a ball would roll along under the profile; the band is what stands above that line."
        }
        BlotBackground::AroundBox => {
            "Its box runs from the dip above the band to the dip below it on the lane’s profile, or, with The whole band, out to where the band falls back to its background, so a band with two peaks is measured whole. The background is the median of a thin border above and below the box, as LI-COR’s and Image Lab’s local background take it."
        }
    }
}

fn fixed_card(page: &Page, d: &Do) -> View {
    let mut c = card("Fixed by hand", 300.0);
    let wholes: Vec<(String, u32)> = page
        .g
        .asks
        .iter()
        .filter(|a| a.whole)
        .map(|a| (a.picture.clone(), a.band))
        .collect();
    if page.g.fixes.is_empty() && wholes.is_empty() {
        return c.child(muted("Nothing yet. Drag a box’s edges on the profile; every fix is kept and listed in the report."));
    }
    for (picture, band) in wholes {
        let name = band_name(page, &picture, band);
        c = c.child(
            row()
                .gap(px(look::GAP_6))
                .items_center()
                .child(muted(format!("{name}: the whole band, in every lane.")))
                .child(button(
                    "Undo",
                    Kind::Plain,
                    !page.g.sending,
                    &format!("blots-undo-whole-{}", band + 1),
                    d.act(move |wb| wb.blots_whole(&picture, band, false)),
                )),
        );
    }
    for (i, f) in page.g.fixes.iter().enumerate() {
        let name = page
            .blots
            .pictures
            .iter()
            .find(|p| p.id == f.picture)
            .map(shows)
            .unwrap_or_else(|| file_name(&f.picture).to_string());
        c = c.child(
            row()
                .gap(px(look::GAP_6))
                .items_center()
                .child(muted(format!(
                    "{name}, lane {}: rows {} to {}.",
                    f.lane + 1,
                    f.top.round(),
                    f.bottom.round()
                )))
                .child(button(
                    "Undo",
                    Kind::Plain,
                    !page.g.sending,
                    &format!("blots-undo-fix-{i}"),
                    d.act(move |wb| wb.blots_undo_fix(i)),
                )),
        );
    }
    c
}

/// A band's name: from the picture's "shows", top to bottom, else the
/// picture's own.
fn band_name(page: &Page, picture: &str, band: u32) -> String {
    sandhill_proto::blot_band_names(page.blots, picture)
        .into_iter()
        .find(|(b, _)| *b == band)
        .map(|(_, n)| n)
        .or_else(|| {
            page.blots
                .pictures
                .iter()
                .find(|p| p.id == picture)
                .map(shows)
        })
        .unwrap_or_else(|| file_name(picture).to_string())
}

/// Each band's box, in every lane (Q1141): from dip to dip, or the whole
/// band.
fn box_choice(d: &Do, picture: &str, band: u32, whole: bool) -> View {
    let items: Vec<(String, bool, Act)> = [(false, "From dip to dip"), (true, "The whole band")]
        .into_iter()
        .map(|(to, label)| {
            let picture = picture.to_string();
            (
                label.to_string(),
                whole == to,
                d.act(move |wb| wb.blots_whole(&picture, band, to)),
            )
        })
        .collect();
    dropdown(
        if whole {
            "The whole band"
        } else {
            "From dip to dip"
        },
        150.0,
        &format!("blots-box-choice-{}", band + 1),
        items,
    )
}

/// The picked lane's profile, from the top of the picture to the bottom,
/// the background under it, and each band's box with edges to drag.
fn profile_view(page: &Page, d: &Do, m: &BlotMembrane, p: &BlotPicture) -> Option<View> {
    let (picture, lane, profile) = page.g.profile.as_ref()?;
    if *picture != p.id || Some(*lane) != page.g.lane || profile.profile.is_empty() {
        return None;
    }
    let pal = gp();
    let lane = *lane;
    let bands: Vec<BlotBand> = page
        .blots
        .bands
        .iter()
        .filter(|b| b.picture == p.id && b.lane == lane)
        .cloned()
        .collect();
    let sample = page
        .g
        .lanes
        .get(lane as usize)
        .map(|l| l.sample.get_untracked())
        .unwrap_or_default();
    let chart_w = (page.g.width - 2.0 * look::GAP_12).clamp(320.0, 1100.0);
    let chart_h = 150.0_f32;
    let pad = 12.0_f32;
    let height = f64::from(p.height);
    let step = f64::from(profile.step.max(1));
    let x_of = move |row: f64| pad + (row / height) as f32 * (chart_w - 2.0 * pad);
    let px_per_row = f64::from(chart_w - 2.0 * pad) / height;
    let top = profile
        .profile
        .iter()
        .copied()
        .fold(f64::MIN, f64::max)
        .max(1e-9);
    let bottom = profile
        .background
        .iter()
        .copied()
        .chain(profile.profile.iter().copied())
        .fold(f64::MAX, f64::min);
    let span = (top - bottom).max(1e-9);
    let y_of = move |v: f64| chart_h - 8.0 - ((v - bottom) / span) as f32 * (chart_h - 24.0);
    let (values, base) = (profile.profile.clone(), profile.background.clone());
    let boxes: Vec<(u32, f64, f64)> = bands.iter().map(|b| (b.band, b.top, b.bottom)).collect();
    let base_boxes = boxes.clone();
    let (ink, muted_c, accent) = (pal.ink(80.0), pal.muted, pal.accent);
    let chart = canvas(move || {
        let drag = live().get();
        let drawn_boxes: Vec<(u32, f64, f64)> = base_boxes
            .iter()
            .map(|&(band, mut t0, mut b0)| {
                if let Some(Drag::Box {
                    band: moving,
                    bottom,
                    by,
                }) = drag
                    && moving == band
                {
                    if bottom {
                        b0 = (b0 + by).max(t0 + 1.0);
                    } else {
                        t0 = (t0 + by).min(b0 - 1.0);
                    }
                }
                (band, t0, b0)
            })
            .collect();
        let mut paint = Painter::new();
        // The band above the background, filled.
        for &(_, t0, b0) in &drawn_boxes {
            let (a, z) = (
                (t0 / step) as usize,
                ((b0 / step) as usize).min(values.len() - 1),
            );
            if a >= z {
                continue;
            }
            paint = paint
                .fill_color(colour_now(accent).alpha(0.25))
                .begin_path()
                .move_to(x_of(a as f64 * step), y_of(base[a]));
            for (i, v) in values.iter().enumerate().take(z + 1).skip(a) {
                paint = paint.line_to(x_of(i as f64 * step), y_of(*v));
            }
            for i in (a..=z).rev() {
                paint = paint.line_to(x_of(i as f64 * step), y_of(base[i]));
            }
            paint = paint.close_path().fill();
        }
        let line_of = |paint: Painter, series: &[f64], colour: Hsla, width: f32| {
            let mut paint = paint.stroke_color(colour).line_width(width).begin_path();
            for (i, v) in series.iter().enumerate() {
                let (x, y) = (x_of(i as f64 * step), y_of(*v));
                paint = if i == 0 {
                    paint.move_to(x, y)
                } else {
                    paint.line_to(x, y)
                };
            }
            paint.stroke()
        };
        paint = line_of(paint, &base, colour_now(muted_c), 1.0);
        paint = line_of(paint, &values, colour_now(ink), 1.5);
        for &(_, t0, b0) in &drawn_boxes {
            for r in [t0, b0] {
                paint = paint
                    .stroke_color(colour_now(accent))
                    .line_width(1.0)
                    .begin_path()
                    .move_to(x_of(r), 4.0)
                    .line_to(x_of(r), chart_h - 8.0)
                    .stroke();
            }
        }
        paint
    })
    .absolute()
    .top(px(0.0))
    .left(px(0.0))
    .size_full()
    .pointer_events(PointerEvents::None);
    let mut area = view()
        .relative()
        .w(px(chart_w))
        .h(px(chart_h))
        .flex_none()
        .test_id("blots-profile")
        .child(chart);
    let names = sandhill_proto::blot_band_names(page.blots, &p.id);
    for &(band, t0, b0) in &boxes {
        if let Some(b) = bands.iter().find(|b| b.band == band) {
            let label = names
                .iter()
                .find(|(x, _)| *x == band)
                .map_or_else(|| shows(p), |(_, n)| n.clone());
            area = area.child(
                line(label, pal.muted)
                    .absolute()
                    .left(px(x_of(b.peak) - 40.0))
                    .w(px(80.0))
                    .top(px(-2.0))
                    .text_center(),
            );
        }
        for (bottom, r) in [(false, t0), (true, b0)] {
            let (moving, done) = (
                d.with(move |wb, by: f64| wb.blots_drag_box(band, bottom, by)),
                d.with(move |wb, by: f64| {
                    let (t1, b1) = if bottom { (t0, b0 + by) } else { (t0 + by, b0) };
                    wb.blots_fix(band, lane, t1, b1);
                }),
            );
            let handle = nsh_base::resize_handle()
                .axis(Axis::Horizontal)
                .accessibility_label(format!(
                    "The box's {} edge",
                    if bottom { "lower" } else { "upper" }
                ))
                .test_id(&format!(
                    "blots-box-{}-{}",
                    band + 1,
                    if bottom { "bottom" } else { "top" }
                ))
                .on_drag_move(move |by: &Points| moving(f64::from(by.0) / px_per_row))
                .on_drag_end(move |by: &Points| {
                    if by.0.abs() > 0.5 {
                        done(f64::from(by.0) / px_per_row)
                    }
                });
            area = area.child(
                view()
                    .absolute()
                    .top(px(0.0))
                    .h(px(chart_h))
                    .left(px(x_of(r)))
                    .w(px(0.0))
                    .child(handle),
            );
        }
    }
    // The marker's sizes along the bottom, when there is one.
    let mut scale = view().relative().w(px(chart_w)).h(px(18.0)).flex_none();
    for (row, size) in marker_marks(m) {
        scale = scale.child(
            line(sizes_words(&[size]), pal.muted)
                .absolute()
                .left(px(x_of(row) - 20.0))
                .w(px(40.0))
                .text_center(),
        );
    }
    let said = bands.first().map(|b| {
        let name = names
            .iter()
            .find(|(x, _)| *x == b.band)
            .map_or_else(|| shows(p), |(_, n)| n.clone());
        let share = if b.raw.abs() > 0.0 {
            (100.0 * b.background / b.raw).round()
        } else {
            0.0
        };
        format!(
            "{name} {} · background {share}% of the band · {}",
            in_thousands(b.volume),
            if b.saturated == 0 {
                "no pixel at the top value".to_string()
            } else {
                format!(
                    "{} {} at the top value",
                    b.saturated,
                    if b.saturated == 1 { "pixel" } else { "pixels" }
                )
            }
        )
    });
    // The box's choice for each band asked for on this picture: beside
    // the profile's title for one band, on a row of its own for several.
    let mut asked: Vec<(u32, bool)> = page
        .g
        .asks
        .iter()
        .filter(|a| a.picture == p.id)
        .map(|a| (a.band, a.whole))
        .collect();
    asked.sort_unstable_by_key(|a| a.0);
    // It wraps, the choice kept with its words, when the step is narrow.
    let mut head = row()
        .flex_wrap()
        .gap(px(look::GAP_8))
        .items_center()
        .child(bold(format!("Lane {} · {sample}", lane + 1)))
        .child(muted("from the top of the picture to the bottom"))
        .child(view().flex_1())
        .children(said.map(muted));
    let mut choices = None;
    if let [(band, whole)] = asked[..] {
        head = head.child(
            row()
                .gap(px(look::GAP_8))
                .items_center()
                .child(muted(format!(
                    "{}’s box, in every lane",
                    band_name(page, &p.id, band)
                )))
                .child(box_choice(d, &p.id, band, whole)),
        );
    } else if asked.len() > 1 {
        let mut r = row()
            .flex_wrap()
            .gap(px(look::GAP_8))
            .items_center()
            .child(muted("Each band’s box, in every lane:"));
        for &(band, whole) in &asked {
            r = r
                .child(muted(format!("{}:", band_name(page, &p.id, band))))
                .child(box_choice(d, &p.id, band, whole));
        }
        choices = Some(r);
    }
    Some(
        view()
            .w_full()
            .rounded(px(look::CONTROL_RADIUS))
            .border(px(look::HAIRLINE))
            .border_color(pal.line)
            .p(px(look::GAP_8))
            .gap(px(look::GAP_6))
            .child(head)
            .children(choices)
            .child(area)
            .child(scale),
    )
}

pub fn bands_body(page: &Page, d: &Do) -> View {
    let Some((m, p)) = shown(page) else {
        return column()
            .gap(px(look::GAP_8))
            .child(title("Bands"))
            .child(prose("Confirm the lanes first."));
    };
    let head = column()
        .gap(px(look::GAP_8))
        .child(title("Bands"))
        .child(prose("Click the band to measure in one lane; Sandhill finds it in the others. A band’s number is its light added up, after taking away the background under it. The numbers under the picture are in thousands."));
    let lanes = drawn_lanes(page);
    let s = shape(page, p, &lanes, 56.0);
    let height = f64::from(p.height);
    let busy = page.g.sending;
    let backgrounds: Vec<(String, bool, Act)> =
        [BlotBackground::UnderProfile, BlotBackground::AroundBox]
            .iter()
            .map(|&b| {
                (
                    b.label().to_string(),
                    page.g.background == b,
                    d.act(move |wb| wb.blots_background(b)),
                )
            })
            .collect();
    let bar_row = row()
        .gap(px(look::GAP_8))
        .items_center()
        .child(picture_pills(page, d, m, p, true))
        .child(muted("Background"))
        .child(dropdown(
            page.g.background.label(),
            200.0,
            "blots-background",
            backgrounds,
        ))
        .child(view().flex_1())
        .child(button(
            if page.g.adding {
                "Click the Band…"
            } else {
                "Add a Band"
            },
            Kind::Plain,
            !busy && p.role != BlotRole::LoadingTotal,
            "blots-add-band",
            d.act(|wb| wb.blots_add_band()),
        ))
        .child(button(
            "Find the Bands Again",
            Kind::Plain,
            !busy && !page.g.asks.is_empty(),
            "blots-find-bands",
            d.act(|wb| wb.blots_find_bands()),
        ))
        .child(larger(page, d));
    let body = column()
        .gap(px(0.0))
        .child(frame_head(&lanes, s))
        .child(picture_view(page, d, m, p, s, &lanes, true))
        .child(view().h(px(18.0)))
        .child(bands_table(page, d, m, &lanes, height, s));
    let mut results = column()
        .gap(px(look::GAP_8))
        .w_full()
        .on_layout(measured_width(d));
    if let Some(error) = &page.g.error {
        results = results.child(line(error.clone(), gp().err).max_w(px(760.0)));
    }
    if page.g.adding {
        results = results.child(muted(
            "Click the new band in any lane: Sandhill finds it in the others.",
        ));
    } else if !page.g.asks.iter().any(|a| a.picture == p.id) && p.role != BlotRole::LoadingTotal {
        results = results.child(muted(format!("Click the {} band in one lane.", shows(p))));
    }
    results = results
        .children(membrane_pills(page, d))
        .child(frame(bar_row, body, started(page, p, m, &lanes, s)).test_id("blots-bands"))
        .children(profile_view(page, d, m, p));
    let checks = &page.blots.band_checks;
    let mut notes = column().gap(px(look::GAP_6)).child(notes_head(checks));
    notes = check_lines(notes, checks)
        .child(card("How a band is measured", 300.0).child(muted(background_words(page.g.background))))
        .child(fixed_card(page, d))
        .child(look_at_note("each box should hold the whole band and nothing else. A band wider than its lane, or one with a flat top on the profile, was too strong for the camera or the gel."));
    split(page.wide, head, results, notes)
}

pub fn bands_footer(page: &Page, d: &Do) -> View {
    let b = page.blots;
    if b.bands.is_empty() {
        return crate::quick::guided::images::view::plain_bar(
            if page.g.asks.is_empty() {
                "Click a band to measure it.".into()
            } else {
                "The lanes changed: Find the Bands Again to measure them on the new lanes.".into()
            },
            vec![button(
                "Continue",
                Kind::Primary,
                false,
                "guided-continue",
                d.act(|_| {}),
            )],
        );
    }
    let (mark, message) = warning_line(
        warnings(&b.band_checks),
        "The bands are measured. Continue to keep them.",
    );
    let done = b
        .band_checks
        .iter()
        .all(|c| c.outcome != GuidedOutcome::Fail);
    bar(
        mark,
        message,
        vec![button(
            "Continue",
            Kind::Primary,
            done && !page.g.sending,
            "guided-continue",
            d.act(|wb| wb.blots_continue_bands()),
        )],
    )
}
