//! The AI usage in the title bar over the right column (Juanjose,
//! 2026-12-16: "将AI面板里输入框下面的AI使用额度美化之后放到右边栏上面的标题
//! 工具栏里"; his answers U1–U8 on `docs/design/ui/title-quota/title-bar.html`,
//! `docs/design/title-bar-usage-plan.md`). It took the place of the line
//! under the AI pane's message box.
//!
//! What is left of the limit closest to running out of the account the
//! project in front's conversation uses (U7): a ring of what is left,
//! green from 30% left, amber under 30% and red under 10% (U8), the share
//! in the text colour (amber or red when low), and when it resets, in
//! grey (U1 A). With little room only the ring and the share show, the
//! reset in the tooltip (U5). The tooltip names every limit, with its
//! reset and, for a saved check, its age. It reads what the agent reported
//! by itself while it ran, else the last check saved on the device, and
//! asks nothing; with nothing known it shows nothing (U3). It goes with
//! the right column (U2). A press opens Settings → Agents → Usage on the
//! window's device (U6). Plain, as the buttons beside it, no capsule
//! (window.md: "Do not use the capsule style for the buttons above the
//! right column").

use nsh_core::geometry::Points;
use nsh_core::prelude::*;

use super::allowance::{self, Allowance, Level};
use crate::look::{self, palette};
use crate::welcome;
use crate::workbench::Workbench;

/// The usage at the start of the title bar's part over the right column,
/// its ring in line with the conversation's text under it
/// (`look::AI_PAD_X`), while the right column shows beside the middle
/// (`beside`); while the right column fills the window (`shown`, not
/// `beside`), just before the bar's buttons.
pub fn bar(
    wb: &Workbench,
    shown: impl Fn() -> bool + Copy + 'static,
    beside: impl Fn() -> bool + Copy + 'static,
) -> AnyElement {
    let room = signal(0.0_f32);
    let wb = wb.clone();
    view()
        .flex_row()
        .items_center()
        .flex_none()
        // Beside the middle it takes the room up to the buttons, and the
        // bar's own 6 points and the usage's padding bring its ring to
        // the conversation's text.
        .style_when(beside, |s| {
            s.flex_1()
                .min_w(px(0.0))
                .pl(px(look::AI_PAD_X - 2.0 * look::GAP_6))
        })
        .style_when(move || !shown(), |s| s.hidden())
        // The room for the usage: the part's width less that padding.
        .on_layout(move |b: &Bounds<Points>| {
            let free = b.size.width.0 - (look::AI_PAD_X - 2.0 * look::GAP_6);
            if room.get_untracked() != free {
                room.set(free);
            }
        })
        .child(dynamic(move || {
            shown().then(|| {
                // Before the buttons it takes its own room, all of it.
                let room = if beside() { Some(room) } else { None };
                usage(&wb, room)
            })
        }))
        .into_element()
}

/// What the conversation's account has left, as a press that opens Usage.
fn usage(wb: &Workbench, room: Option<Signal<f32>>) -> AnyElement {
    let wb = wb.clone();
    // It counts down, and goes once its window resets: it is made again
    // every 30 seconds.
    let now = signal(crate::workbench::now_ms());
    set_interval(std::time::Duration::from_secs(30), move || {
        now.set(crate::workbench::now_ms())
    });
    dynamic(move || {
        let at = now.get();
        let all = limits(&wb, at);
        let closest = all.first()?.clone();
        let reset = closest
            .reset_ms
            .map(|reset| allowance::countdown((reset - at) / 1000));
        let share = format!("{:.0}%", closest.left);
        let whole = reset
            .as_deref()
            .is_some_and(|reset| room.is_none_or(|room| fits(room.get(), &share, reset)));
        let tip = all
            .iter()
            .map(|window| window.words(at))
            .collect::<Vec<_>>()
            .join("\n");
        let host = wb.host.clone();
        let p = palette();
        Some(
            view()
                .flex_row()
                .items_center()
                .flex_none()
                .h(move || px(look::control_card()))
                .px(px(look::GAP_6))
                .gap(px(look::GAP_6))
                .rounded_full()
                .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
                .active(move |s| s.bg(p.ink(look::PRESSED_TINT)))
                .focus_visible(look::focus_ring)
                .test_id("title-usage")
                .role(AccessibilityRole::Button)
                .label("Plan limits on Settings → Agents → Usage")
                .tooltip(look::tip(&tip))
                .on_press(move || welcome::show_page_on(welcome::Page::Usage, &host))
                .child(crate::device_menu::ring(
                    Some(closest.left / 100.0),
                    {
                        let color = ring_color(&closest);
                        move || color
                    },
                    p.ink(look::BAR_TRACK),
                    look::icon(),
                ))
                .child(
                    words(share)
                        .text_color(share_color(&closest))
                        .test_id("title-usage-share"),
                )
                .child(whole.then_some(reset).flatten().map(|reset| {
                    words(reset)
                        .text_color(p.muted)
                        .test_id("title-usage-reset")
                })),
        )
    })
    .into_element()
}

/// Every limit of the account the project in front's conversation uses,
/// the closest to running out first (as the line under the box read them).
fn limits(wb: &Workbench, now_ms: i64) -> Vec<Allowance> {
    let a = &wb.agents;
    let c = a.current();
    let kind = a.provider();
    let options = a.options(c.as_ref());
    let account = options
        .account
        .clone()
        .or_else(|| crate::settings::agent_account(&wb.host, &kind))
        .unwrap_or_else(|| kind.clone());
    let status = c
        .as_ref()
        .and_then(|c| c.info.agent.as_ref())
        .map(|agent| agent["status"].clone());
    let saved = a.accounts.with(|all| {
        all.iter()
            .find(|known| known.id == account)
            .and_then(|known| known.usage.clone())
    });
    let running = c.as_ref().is_some_and(|c| c.info.running);
    allowance::windows(status.as_ref(), running, saved.as_ref(), now_ms)
}

/// The ring's colour: as Usage's rings, green from 30% left (U8).
fn ring_color(window: &Allowance) -> AdaptiveColor {
    let p = palette();
    match window.level() {
        Level::Quiet => p.ok,
        Level::Low => p.warn,
        Level::Critical => p.err,
    }
}

/// The share's colour: the text colour, amber or red when low.
fn share_color(window: &Allowance) -> AdaptiveColor {
    let p = palette();
    match window.level() {
        Level::Quiet => p.text,
        Level::Low => p.warn,
        Level::Critical => p.err,
    }
}

fn words(said: String) -> Text {
    text(said)
        .tabular_nums()
        .number_of_lines(1)
        .flex_none()
        .text_size(move || px(look::small()))
}

/// Whether the ring, `share` and `reset` fit in `room` points.
fn fits(room: f32, share: &str, reset: &str) -> bool {
    let font = format!("tabular-nums {}px {}", look::small(), look::UI_FONT);
    let text = |words: &str| nsh_core::element::measure_text(&font, words).0.ceil();
    whole_width(text(share), text(reset)) <= room + 0.5
}

/// The usage's width with its reset: its padding, the ring, the share and
/// the reset, 6 points apart.
fn whole_width(share: f32, reset: f32) -> f32 {
    2.0 * look::GAP_6 + look::icon() + look::GAP_6 + share + look::GAP_6 + reset
}

#[cfg(test)]
mod tests {
    use super::whole_width;
    use crate::look;

    /// With its reset the usage needs its padding, the ring and both
    /// words, 6 points apart; with less room the reset goes to the
    /// tooltip (U5).
    #[test]
    fn the_reset_shows_only_with_room_for_it() {
        let width = whole_width(30.0, 44.0);
        assert_eq!(width, 4.0 * look::GAP_6 + look::icon() + 74.0);
    }
}
