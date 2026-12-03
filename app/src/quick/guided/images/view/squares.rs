//! Count by Hand for vessels on Positive areas' saved page (drawn as
//! `l-squares`): each vessel marker's five 0.5 mm squares, placed in the
//! image view; counted by hand with Sandhill's vessels hidden (phase 2's
//! clicking screen, with vessels in place of nuclei); then Sandhill's
//! count beside the hand count in each square.

use std::cell::Cell;
use std::rc::Rc;

use nsh_core::prelude::*;

use super::super::area_facts::{self, AreaFacts, HandCounts, SQUARES, SavedSquare};
use super::super::words;
use super::{Actions, Mark, Page, WIDE, cell, cell_text, mark_line, muted, plain_bar};
use crate::look;
use crate::quick::guided::count;
use crate::quick::guided::reads::view::{ok_line, scrolling_table, table_box, table_row, top};
use crate::quick::guided::view::{column, row, t};
use crate::quick::view::{gp, line, small_button};
use crate::welcome::widgets::Kind;

const ABOUT: &str = "Count by Hand hides Sandhill’s vessels while you click each one in a square, then shows both. The differences go into the report.";

/// The vessel markers measured, with names.
fn vessel_markers(page: &Page) -> Vec<(u32, String)> {
    area_facts::measured_vessels(page.analysis)
}

/// A square's region, as the table names it.
fn region_name(page: &Page, s: &SavedSquare) -> String {
    s.region
        .as_ref()
        .and_then(|id| {
            area_facts::regions(page.analysis)
                .into_iter()
                .find(|r| &r.id == id)
        })
        .map_or_else(|| "Whole tissue".into(), |r| r.name)
}

fn field_name(page: &Page, field: &str) -> String {
    page.imaging
        .fields
        .iter()
        .find(|f| f.id == field)
        .map_or_else(|| field.to_string(), |f| f.name.clone())
}

/// "+8%", "−4%"; with nothing counted by hand, the count's difference.
fn difference(r: &area_facts::HandRow) -> String {
    match r.difference_fraction {
        Some(f) => {
            let v = (f * 100.0).round();
            if v > 0.0 {
                format!("+{v:.0}%")
            } else if v < 0.0 {
                format!("−{:.0}%", -v)
            } else {
                "0%".into()
            }
        }
        None if r.sandhill == 0 => "none either way".into(),
        None => format!("+{}, none by hand", r.sandhill),
    }
}

/// Each vessel marker's squares, below the results (once measured).
pub fn squares_section(page: &Page, a: &Actions, saved: &AreaFacts) -> Option<View> {
    let markers = vessel_markers(page);
    if markers.is_empty() {
        return None;
    }
    let mut v = column().gap(px(look::GAP_6)).test_id("areas-squares");
    let several = markers.len() > 1;
    for (channel, name) in &markers {
        v = v.child(marker_squares(page, a, saved, *channel, name, several));
    }
    Some(v.child(muted(ABOUT)))
}

fn marker_squares(
    page: &Page,
    a: &Actions,
    saved: &AreaFacts,
    channel: u32,
    name: &str,
    several: bool,
) -> View {
    let p = gp();
    let busy = page.sending() || page.g.running.is_some();
    let squares = saved.squares(channel);
    let counted = saved.hand_counts(channel);
    let fits = !super::super::squares_run::square_fields(page.analysis).is_empty();
    let place = a.cells.act(move |wb| wb.images_place_squares(channel));
    let count = a.cells.act(move |wb| wb.images_vessel_hand(Some(channel)));
    let heading = if several {
        format!("{name} squares, 0.5 × 0.5 mm")
    } else {
        "Squares, 0.5 × 0.5 mm".to_string()
    };
    let mut buttons = row().child(
        small_button(
            if squares.is_empty() {
                "Place Squares…"
            } else {
                "Move Squares…"
            },
            Kind::Plain,
            fits && !busy,
            move || place(),
        )
        .test_id("areas-place-squares"),
    );
    if squares.len() == SQUARES {
        buttons = buttons.child(
            small_button(
                if counted.is_some() {
                    "Count Again…"
                } else {
                    "Count by Hand…"
                },
                Kind::Plain,
                !busy,
                move || count(),
            )
            .test_id("areas-count-vessels"),
        );
    }
    let mut v = column().gap(px(look::GAP_6)).child(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .max_w(px(WIDE))
            .child(t(heading).font_weight(FontWeight::MEDIUM).flex_1())
            .child(buttons),
    );
    if !fits {
        return v.child(line(
            "Every field is under 0.5 mm across, so a square doesn’t fit.",
            p.muted,
        ));
    }
    if squares.len() < SQUARES {
        return v.child(line(
            format!(
                "{} of {SQUARES} placed. Place Squares… opens the image view with Square picked: a click places one, in a sample field.",
                squares.len()
            ),
            p.muted,
        ));
    }
    match counted {
        Some(h) => {
            v = v.child(counted_table(page, a, squares, h));
            v.children(counted_notes(h))
        }
        None => v.child(placed_table(page, a, squares)),
    }
}

/// Placed, not counted: where each square is.
fn placed_table(page: &Page, a: &Actions, squares: &[SavedSquare]) -> View {
    let mut table = table_box().test_id("areas-squares-table").child(
        table_row(true, false)
            .child(cell(Some(60.0), t("Square")))
            .child(cell(Some(180.0), t("Field")))
            .child(cell(Some(140.0), t("Region"))),
    );
    for (i, s) in squares.iter().enumerate() {
        let open = a.cells.open_square(s);
        table = table.child(
            table_row(false, i % 2 == 1)
                .cursor(Cursor::Pointer)
                .on_press(move || open())
                .child(cell(Some(60.0), cell_text(format!("{}", i + 1))))
                .child(cell(Some(180.0), cell_text(field_name(page, &s.field))))
                .child(cell(Some(140.0), cell_text(region_name(page, s)))),
        );
    }
    scrolling_table(table, 380.0)
}

/// Counted: Sandhill's count beside the hand count in each square.
fn counted_table(page: &Page, a: &Actions, squares: &[SavedSquare], h: &HandCounts) -> View {
    let fields = squares
        .iter()
        .map(|s| &s.field)
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let several = fields > 1;
    let mut head = table_row(true, false).child(cell(Some(60.0), t("Square")));
    if several {
        head = head.child(cell(Some(160.0), t("Field")));
    }
    head = head
        .child(cell(Some(120.0), t("Region")))
        .child(cell(Some(80.0), t("Sandhill")))
        .child(cell(Some(80.0), t("By hand")))
        .child(cell(Some(130.0), t("Difference")));
    let mut table = table_box().test_id("areas-squares-table").child(head);
    for (i, r) in h.squares.iter().enumerate() {
        let square = squares.iter().find(|s| s.id == r.square);
        let field = square.map(|s| s.field.clone()).unwrap_or_default();
        let open = match square {
            Some(s) => a.cells.open_square(s),
            None => a.cells.open_field(field.clone()),
        };
        let region = r
            .region_name
            .clone()
            .or_else(|| square.map(|s| region_name(page, s)))
            .unwrap_or_else(|| "Whole tissue".into());
        let mut tr = table_row(false, i % 2 == 1)
            .cursor(Cursor::Pointer)
            .on_press(move || open())
            .child(cell(Some(60.0), cell_text(format!("{}", i + 1))));
        if several {
            tr = tr.child(cell(
                Some(160.0),
                cell_text(
                    r.field_name
                        .clone()
                        .unwrap_or_else(|| field_name(page, &field)),
                ),
            ));
        }
        let diff = cell_text(difference(r));
        tr = tr
            .child(cell(Some(120.0), cell_text(region)))
            .child(cell(Some(80.0), cell_text(count(r.sandhill))))
            .child(cell(Some(80.0), cell_text(count(r.by_hand))))
            .child(cell(
                Some(130.0),
                if r.within_15_percent {
                    diff
                } else {
                    diff.text_color(gp().warn)
                },
            ));
        table = table.child(tr);
    }
    scrolling_table(table, if several { 630.0 } else { 470.0 })
}

/// Whether Sandhill is within 15% of the hand count in every square, and
/// the vessels left out at the squares' counting edges.
fn counted_notes(h: &HandCounts) -> Vec<View> {
    let off: Vec<String> = h
        .squares
        .iter()
        .enumerate()
        .filter(|(_, r)| !r.within_15_percent)
        .map(|(i, _)| format!("{}", i + 1))
        .collect();
    let mut v = vec![if off.is_empty() {
        ok_line(format!(
            "Within 15% of your count in all {} squares.",
            h.squares.len()
        ))
    } else {
        mark_line(
            Mark::Warn,
            format!(
                "{} more than 15% from your count: look at {} in the image view.",
                if off.len() == 1 {
                    format!("Square {} is", off[0])
                } else {
                    format!(
                        "Squares {} are",
                        words::and_list(&off.iter().map(String::as_str).collect::<Vec<_>>())
                    )
                },
                if off.len() == 1 { "it" } else { "them" }
            ),
            true,
        )
    }];
    let left: u64 = h.squares.iter().map(|r| r.edge_excluded).sum();
    if left > 0 {
        v.push(view().child(muted(format!(
            "{} touching a square’s bottom or right edge left out of Sandhill’s count, as in yours.",
            words::n(left as usize, "vessel", "vessels")
        ))));
    }
    v
}

/// Count by Hand for vessels: a square, every vessel clicked in the
/// marker's channel alone, Sandhill's vessels hidden until the end.
pub fn counting(page: &Page, a: &Actions, saved: &AreaFacts) -> Option<View> {
    let hand = page.g.areas.vessel_hand.as_ref()?;
    let square = saved.squares(hand.channel).get(hand.square)?.clone();
    let p = gp();
    const W: f32 = 420.0;
    let [x0, y0, w, _] = square.crop();
    let scale = f64::from(W) / f64::from(w.max(1));
    let marks = hand.marks.get(hand.square).cloned().unwrap_or_default();
    let mut dots = view().absolute().top(px(0.0)).left(px(0.0)).size_full();
    for m in &marks {
        let x = (m[0] - f64::from(x0)) * scale;
        let y = (m[1] - f64::from(y0)) * scale;
        dots = dots.child(
            view()
                .absolute()
                .left(px(x as f32 - 4.5))
                .top(px(y as f32 - 4.5))
                .size(px(9.0))
                .rounded_full()
                .bg(look::both(0xff3b30, 0xff3b30))
                .border_1()
                .border_color(look::both(0xffffff, 0xffffff)),
        );
    }
    // The pointer's place, read when the click lands.
    let at = Rc::new(Cell::new((0.0_f64, 0.0_f64)));
    let at2 = at.clone();
    let mark_at = a
        .cells
        .with(move |wb, (x, y): (f64, f64)| wb.images_vessel_mark(x, y, 8.0 / scale));
    let (px0, py0) = (f64::from(x0), f64::from(y0));
    let picture = view()
        .relative()
        .w(px(W))
        .h(px(W))
        .flex_none()
        .cursor(Cursor::Crosshair)
        .test_id("areas-hand-square")
        .on_mouse_move(move |e: &MouseEvent| {
            at2.set((f64::from(e.position.x.0), f64::from(e.position.y.0)));
        })
        .on_press(move || {
            let (x, y) = at.get();
            mark_at((px0 + x / scale, py0 + y / scale));
        })
        .child(
            a.cells
                .channel_crop(square.field.clone(), W, square.crop(), hand.channel),
        )
        .child(dots);
    let marker = vessel_markers(page)
        .into_iter()
        .find(|m| m.0 == hand.channel)
        .map(|m| m.1)
        .unwrap_or_default();
    let earlier: Vec<String> = hand
        .marks
        .iter()
        .enumerate()
        .take(hand.square)
        .map(|(i, m)| format!("Square {}: {} marked.", i + 1, m.len()))
        .collect();
    let last = hand.square + 1 >= hand.marks.len();
    let busy = page.sending();
    let (undo, next, stop) = (
        a.cells.act(|wb| wb.images_vessel_undo()),
        a.cells.act(|wb| wb.images_vessel_next()),
        a.cells.act(|wb| wb.images_vessel_hand(None)),
    );
    let mut side = column()
        .gap(px(look::GAP_4))
        .max_w(px(320.0))
        .child(t(format!(
            "{} marked in this square",
            words::n(marks.len(), "vessel", "vessels")
        )))
        .children((!earlier.is_empty()).then(|| line(earlier.join(" "), p.muted)))
        .child(line(
            format!("{marker}’s channel alone, 0.5 mm across. A vessel touching the square’s top or left edge counts; one touching its bottom or right edge doesn’t."),
            p.muted,
        ));
    if let Some(error) = &page.g.error {
        side = side.child(line(error.clone(), p.err));
    }
    side = side.child(
        row()
            .child(
                small_button("Undo", Kind::Plain, !marks.is_empty(), move || undo())
                    .test_id("areas-hand-undo"),
            )
            .child(
                small_button(
                    if last { "Finish" } else { "Next Square" },
                    Kind::Primary,
                    !busy,
                    move || next(),
                )
                .test_id("areas-hand-next"),
            )
            .child(
                small_button("Stop Counting", Kind::Plain, true, move || stop())
                    .test_id("areas-hand-stop"),
            ),
    );
    Some(
        column()
            .gap(px(look::GAP_8))
            .test_id("areas-hand")
            .child(top(
                format!(
                    "Count by Hand · square {} of {}",
                    hand.square + 1,
                    hand.marks.len()
                ),
                Some("Click every vessel you see; click one again to take it back. Sandhill’s vessels are hidden until you finish, so they can’t lead your eye.".into()),
            ))
            .child(
                view()
                    .flex_row()
                    .items_start()
                    .gap(px(look::GAP_12))
                    .child(picture)
                    .child(side),
            ),
    )
}

/// The footer while counting.
pub fn counting_footer(page: &Page) -> Option<View> {
    let hand = page.g.areas.vessel_hand.as_ref()?;
    Some(plain_bar(
        if page.sending() {
            "Scoring the five squares…".to_string()
        } else {
            format!(
                "Counting vessels by hand: square {} of {}",
                hand.square + 1,
                hand.marks.len()
            )
        },
        vec![small_button("Continue", Kind::Primary, false, || {}).test_id("guided-continue")],
    ))
}
