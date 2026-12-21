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
//! window's device (U6). Plain, as the buttons beside it.
//!
//! Before it, in projects with a Guide (guided analyses and explored
//! tables), the Guided | Full capsule switches the layout, as the View
//! menu and the ☰ menu do (Juanjose, 2026-12-21, Q1542 A, Q1543,
//! `docs/design/ai-pane-start-plan.md`): the one capsule over the right
//! column, the Console's tab track with its white plate. With less room
//! its words give way to icons, then the usage's reset goes to its
//! tooltip, then the capsule gives way; it stays, before the buttons,
//! while the right column is hidden.

use nsh_core::prelude::*;

use super::allowance::{self, Allowance, Level};
use crate::look::{self, palette};
use crate::welcome;
use crate::workbench::Workbench;

/// The layout capsule and the usage at the start of the title bar's part
/// over the right column, the capsule's left edge (else the usage's ring)
/// in line with the conversation's text under it (`look::AI_PAD_X`),
/// while the right column shows beside the middle (`beside`); while the
/// right column fills the window (`shown`, not `beside`) or is hidden,
/// just before the bar's buttons. `room` is what the part leaves for the
/// two beside the middle, worked out from the column's width, so neither
/// ever pushes the bar over the middle column's part.
pub fn bar(
    wb: &Workbench,
    shown: impl Fn() -> bool + Copy + 'static,
    beside: impl Fn() -> bool + Copy + 'static,
    room: impl Fn() -> f32 + Copy + 'static,
) -> AnyElement {
    let guide = {
        let wb = wb.clone();
        computed(move || wb.quick.with(Option::is_some))
    };
    // What the capsule shows, and the room it leaves the usage.
    let fit = {
        let wb = wb.clone();
        computed(move || {
            let room = room() - (look::AI_PAD_X - 2.0 * look::GAP_6);
            let usage = usage_widths(&wb, crate::workbench::now_ms());
            let form = if !guide.get() {
                None
            } else if !beside() {
                Some(Form::Words)
            } else {
                Form::fitting(room, usage)
            };
            (form, room - form.map_or(0.0, Form::width))
        })
    };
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
        // The usage goes with the right column (U2); the capsule stays in
        // a project with a Guide (Q1543).
        .style_when(move || !shown() && !guide.get(), |s| s.hidden())
        .child({
            // Made only in a project with a Guide, once, so its plate
            // slides when the layout changes.
            let wb = wb.clone();
            dynamic(move || guide.get().then(|| capsule(&wb, move || fit.get().0)))
        })
        .child(dynamic(move || {
            shown().then(|| {
                // Before the buttons it takes its own room, all of it.
                let room = beside().then(|| computed(move || fit.get().1));
                usage(&wb, room)
            })
        }))
        .into_element()
}

/// What the layout capsule shows: its words, or only their icons.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Form {
    Words,
    Icons,
}

impl Form {
    /// Words while they fit beside the whole usage; icons while those
    /// do, the usage's reset going to its tooltip next; else none, and
    /// the menus switch (Q1542 A, the order on its page). `usage` is the
    /// usage's width with and without its reset, 0 while it shows nothing.
    fn fitting(room: f32, usage: (f32, f32)) -> Option<Form> {
        Form::pick(room, (Form::Words.width(), Form::Icons.width()), usage)
    }

    /// [`Form::fitting`] for the capsule's two widths, `(words, icons)`.
    fn pick(room: f32, (words, icons): (f32, f32), (whole, least): (f32, f32)) -> Option<Form> {
        if words + whole <= room + 0.5 {
            Some(Form::Words)
        } else if icons + least <= room + 0.5 {
            Some(Form::Icons)
        } else {
            None
        }
    }

    /// Its width with the room around it: 6 points before it (so its edge
    /// is at the conversation's text) and 4 after.
    fn width(self) -> f32 {
        let track = 2.0 * CAPSULE_PAD
            + 1.0
            + match self {
                Form::Words => {
                    let font = format!("{}px {}", look::label(), look::UI_FONT);
                    let text = |words: &str| nsh_core::element::measure_text(&font, words).0.ceil();
                    4.0 * look::TAB_PAD + text(GUIDED) + text(FULL)
                }
                Form::Icons => 2.0 * (2.0 * look::GAP_6 + look::icon_small()),
            };
        look::GAP_6 + track + look::GAP_4
    }
}

const GUIDED: &str = "Guided";
const FULL: &str = "Full";
/// The track's own room at its ends (`look::capsule`).
const CAPSULE_PAD: f32 = 2.0;

/// Guided | Full: the Console's tab track, the white plate sliding to the
/// layout in use, a press doing what View → Guided Layout and Full Layout
/// do. `form` hides it, or shows it in words or icons.
fn capsule(wb: &Workbench, form: impl Fn() -> Option<Form> + Copy + 'static) -> View {
    let guided = wb.guide.guided;
    let refs = [element_ref(), element_ref()];
    let mut track = look::capsule(look::tab_track())
        .relative()
        .gap(px(1.0))
        .flex_none()
        .test_id("layout-capsule")
        .child(look::tab_pill(
            move || Some(refs[if guided.get() { 0 } else { 1 }]),
            || (look::tab_track() - look::tab_h()) / 2.0,
        ));
    for (i, (label, mark, tip, id, on)) in [
        (
            GUIDED,
            "skill",
            "Guided layout: the Guide, the AI and the Console folded",
            "layout-guided",
            true,
        ),
        (
            FULL,
            "pane.left",
            "Full layout: every pane open",
            "layout-full",
            false,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let wb = wb.clone();
        track = track.child(
            view()
                .element_ref(&refs[i])
                .test_id(id)
                .role(AccessibilityRole::Button)
                .label(tip)
                .tooltip(look::tip(tip))
                .on_press(move || wb.use_guided_layout(on))
                .child(dynamic(move || {
                    let picked = guided.get() == on;
                    match form() {
                        Some(Form::Icons) => {
                            let p = palette();
                            view()
                                .flex_row()
                                .items_center()
                                .justify_center()
                                .h(px(look::tab_h()))
                                .px(px(look::GAP_6))
                                .rounded_full()
                                .child(crate::icons::icon(
                                    mark,
                                    look::icon_small,
                                    if picked { p.text } else { p.muted },
                                ))
                        }
                        _ => look::pill_tab(label, picked),
                    }
                })),
        );
    }
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .pl(px(look::GAP_6))
        .pr(px(look::GAP_4))
        .style_when(move || form().is_none(), |s| s.hidden())
        .child(track)
}

/// The usage's width with its reset and without it, as drawn now; 0 and
/// 0 while it shows nothing (U3).
fn usage_widths(wb: &Workbench, now_ms: i64) -> (f32, f32) {
    let Some(closest) = limits(wb, now_ms).first().cloned() else {
        return (0.0, 0.0);
    };
    let font = format!("tabular-nums {}px {}", look::small(), look::UI_FONT);
    let text = |words: &str| nsh_core::element::measure_text(&font, words).0.ceil();
    let share = text(&format!("{:.0}%", closest.left));
    let least = 2.0 * look::GAP_6 + look::icon() + look::GAP_6 + share;
    let whole = closest
        .reset_ms
        .map(|reset| allowance::countdown((reset - now_ms) / 1000))
        .map_or(least, |reset| whole_width(share, text(&reset)));
    (whole, least)
}

/// What the conversation's account has left, as a press that opens Usage.
fn usage(wb: &Workbench, room: Option<Memo<f32>>) -> AnyElement {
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
    use super::{Form, whole_width};
    use crate::look;

    /// The capsule gives way in one order (Q1542 A): its words while they
    /// fit beside the whole usage, then its icons (the usage's reset
    /// going to the tooltip once even those leave no room for it), then
    /// nothing; with no usage known it has all the room.
    #[test]
    fn the_capsule_gives_way_words_icons_then_none() {
        let capsule = (120.0, 60.0);
        let usage = (110.0, 50.0);
        assert_eq!(Form::pick(300.0, capsule, usage), Some(Form::Words));
        assert_eq!(Form::pick(230.0, capsule, usage), Some(Form::Words));
        assert_eq!(Form::pick(229.0, capsule, usage), Some(Form::Icons));
        assert_eq!(Form::pick(110.0, capsule, usage), Some(Form::Icons));
        assert_eq!(Form::pick(109.0, capsule, usage), None);
        assert_eq!(Form::pick(120.0, capsule, (0.0, 0.0)), Some(Form::Words));
        assert_eq!(Form::pick(60.0, capsule, (0.0, 0.0)), Some(Form::Icons));
    }

    /// With its reset the usage needs its padding, the ring and both
    /// words, 6 points apart; with less room the reset goes to the
    /// tooltip (U5).
    #[test]
    fn the_reset_shows_only_with_room_for_it() {
        let width = whole_width(30.0, 44.0);
        assert_eq!(width, 4.0 * look::GAP_6 + look::icon() + 74.0);
    }
}
