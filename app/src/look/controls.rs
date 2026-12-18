//! The app's one checkbox, one radio and the picked option card, after
//! KokonutUI's (Juanjose, 2026-12-18, Q1494 A; `docs/design/kokonut-app-wide-plan.md`):
//! the text's size, so they grow with General's text size, in the ink, with
//! today's edge strength (the text at 40%) so an empty box or ring shows.
//! What changes moves on KokonutUI's timing ([`super::motion::Eases`]):
//! a box fills in 0.15 s and its tick is uncovered left to right in 0.2 s
//! (0.1 s as it goes), a radio's dot grows in 0.2 s; with Reduce Motion or
//! the check aid's still mode they land at once. A parent that builds them
//! again with the new state keeps their views (nsh reuses a rebuilt
//! region's nodes), so the change still moves.

use nsh_core::ClipInset;
use nsh_core::prelude::*;

use super::motion::{CONTROL_MS, Eases, PRESS_MS, UNTICK_MS};
use super::{clear, icon, icon_tick, palette, primary_text};

/// An empty box's or ring's edge: the text at 40% (2.7:1, today's
/// strength, Q1494 A).
pub const OFF_EDGE: f32 = 40.0;

/// A picked option card's tint: the text at this percent under its ink
/// edge (KokonutUI's picked card, drawn under Q1490).
pub const PICKED_TINT: f32 = 4.0;

/// One checkbox's box: `Some(true)` ticked, `Some(false)` empty, `None`
/// partly (a dash, when only some of a list are ticked). The text's size,
/// corners a third of it; filled with the ink when ticked or partly, the
/// tick in white (ink in Dark). Callers name it, ring it (`focus_visible`
/// or the row's `group_focus_visible_named`) and press it.
pub fn check_box(state: Option<bool>) -> View {
    let p = palette();
    let filled = state != Some(false);
    let bx = view()
        .size(move || px(icon()))
        .flex_none()
        .rounded(move || px(icon() / 3.0))
        .border_1()
        .border_color(if filled { p.accent } else { p.ink(OFF_EDGE) })
        .bg(if filled { p.accent } else { clear() })
        .items_center()
        .justify_center()
        .eases_colors(PRESS_MS);
    match state {
        // A dash, half the box wide.
        None => bx.child(
            view()
                .w(move || px(icon() / 2.0))
                .h(px(2.0))
                .rounded_full()
                .bg(primary_text()),
        ),
        // The tick is always there, uncovered from the left as it ticks,
        // so its view stays and the uncovering can move.
        Some(on) => bx.child(
            view()
                .clip_path(if on {
                    ClipInset::new()
                } else {
                    ClipInset::new().right(relative(1.0))
                })
                .eases_clip(if on { CONTROL_MS } else { UNTICK_MS })
                .child(crate::icons::icon("check", icon_tick, primary_text())),
        ),
    }
}

/// One radio's ring, `size` across (the text's size, `look::icon`, or
/// `look::icon_small` beside small words): its edge the text at 40%, the
/// ink when picked, with an ink dot half as wide that grows from nothing.
/// Callers name it and press it.
pub fn radio(on: bool, size: impl Fn() -> f32 + Copy + 'static) -> View {
    let p = palette();
    view()
        .size(move || px(size()))
        .flex_none()
        .rounded_full()
        .border_1()
        .border_color(if on { p.accent } else { p.ink(OFF_EDGE) })
        .items_center()
        .justify_center()
        .eases_colors(PRESS_MS)
        .child(
            view()
                .size(move || px((size() / 2.0).round()))
                .rounded_full()
                .bg(p.accent)
                .scale(if on { 1.0 } else { 0.0 })
                .eases(CONTROL_MS),
        )
}

/// A choice drawn as a card (import's options, the measure layouts, New
/// Table's layouts, the project icons): picked, a point of ink for its edge
/// and a faint tint; otherwise the line at a hairline. The change of
/// colour takes 0.15 s.
pub fn option_card(card: View, picked: bool) -> View {
    let p = palette();
    card.border(px(if picked { 1.0 } else { super::HAIRLINE }))
        .border_color(if picked { p.accent } else { p.line })
        .bg(if picked { p.ink(PICKED_TINT) } else { clear() })
        .eases_colors(PRESS_MS)
}
