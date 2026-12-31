//! The AI pane's surfaces, after KokonutUI's free AI parts (MIT,
//! kokonut-labs/kokonutui `0a991d4f`, `notices/kokonutui-MIT.txt`; nothing
//! of its paid Pro set): their look read from its sources and drawn again
//! with nsh, none of its code (Juanjose, 2026-12-18, Q1466–Q1479, A to
//! every one; `docs/design/ai-pane-kokonut-plan.md`). The values are named
//! in `look.rs` (its AI pane section and `AiColours`); this module puts
//! them together: the tray and its raised card, the popup, the white
//! pills, the bubble, the ink and ghost buttons, and the step marks with
//! their thread. They lie on the right column's own background, Finder's
//! sidebar as the left column's (Juanjose, 2026-12-19, withdrawing
//! Q1467's plain page).

use nsh_core::canvas::Composite;
use nsh_core::prelude::*;

use super::chat::story::Kind;
use crate::{
    icons::icon,
    look::{
        self,
        liquid::{self, Part},
        palette,
    },
    welcome::widgets::{self, Kind as ButtonKind, Size},
};

/// A tray: what lies under it darkened 3.5%, 22-point corners, its faint
/// ring outside its edge, holding a raised card ([`card`]) 4 points in
/// (Q1468, Q1470).
pub(crate) fn tray() -> View {
    tray_as(Part::AiCard)
}

/// [`tray`], on Liquid Glass as `part`: there the tray is the glass and the
/// card in it lies clear on it, one layer and never two.
pub(crate) fn tray_as(part: Part) -> View {
    view()
        .bg(palette().ai.tray)
        .rounded(px(look::AI_TRAY_RADIUS))
        .p(px(look::AI_TRAY_PAD))
        .shadow(look::ai_tray_shadows(false))
        .dark(|s| s.shadow(look::ai_tray_shadows(true)))
        .style_with(liquid::skin(part))
}

/// Gives `v` a raised card's look: white (#171717 in Dark), its ring as
/// its edge, the long soft shadow, `corner` corners.
pub(crate) fn raised(v: View, corner: f32) -> View {
    let ai = palette().ai;
    v.bg(ai.card)
        .border(px(look::AI_RING))
        .border_color(ai.card_ring)
        .rounded(px(corner))
        .shadow(look::ai_card_shadows(false))
        .dark(|s| s.shadow(look::ai_card_shadows(true)))
}

/// A raised card, 18-point corners, its room inside.
pub(crate) fn card() -> View {
    raised(view(), look::AI_CARD_RADIUS)
        .p(px(look::AI_CARD_PAD))
        .gap(px(look::GAP_8))
        .style_with(liquid::on_glass)
}

/// A card in the conversation (an approval, a question, the notes card,
/// the Run card…): a tray around a raised card holding `inner`, the tray
/// as wide as the conversation. The test id goes on the tray.
pub(crate) fn tray_card(inner: View) -> View {
    tray().w_full().child(card().w_full().child(inner))
}

/// What lies under a step's line (its details): the raised card alone,
/// 12-point corners, closer in (Q1470).
pub(crate) fn inner_card() -> View {
    raised(view(), look::AI_INNER_RADIUS)
        .p(px(look::GAP_8))
        .gap(px(look::GAP_6))
        .style_with(liquid::skin(Part::AiCard))
}

/// A popup in the AI pane (the model popup, the context panel, the mode
/// menu, the @, # and / lists): 16-point corners, its edge at 10%, a soft
/// shadow (Q1470, Q1474).
pub(crate) fn popup() -> View {
    let ai = palette().ai;
    view()
        .bg(ai.card)
        .border(px(look::AI_RING))
        .border_color(ai.popup_edge)
        .rounded(px(look::AI_POPUP_RADIUS))
        .shadow(look::ai_popup_shadows(false))
        .dark(|s| s.shadow(look::ai_popup_shadows(true)))
        .style_with(liquid::skin(Part::Menu))
}

/// A command on a card (what an approval would run): a field, 8-point
/// corners, its faint ring.
pub(crate) fn field() -> View {
    let ai = palette().ai;
    view()
        .bg(ai.field)
        .border(px(look::AI_RING))
        .border_color(ai.field_ring)
        .rounded(px(look::AI_FIELD_RADIUS))
}

/// Gives `v` a white pill's look, KokonutUI's: white (#171717 in Dark),
/// round, its ring, and a hair of shadow, or a soft drop when `lifted`
/// over the conversation (Latest).
pub(crate) fn white_pill(v: View, lifted: bool) -> View {
    let ai = palette().ai;
    let shadows = move |dark| {
        if lifted {
            look::ai_lifted_shadows(dark)
        } else {
            look::ai_chip_shadows(dark)
        }
    };
    v.bg(ai.card)
        .border(px(look::AI_RING))
        .border_color(ai.card_ring)
        .rounded_full()
        .shadow(shadows(false))
        .dark(|s| s.shadow(shadows(true)))
        .style_with(liquid::skin(Part::Raised))
}

/// Your message's bubble: grey, 18-point corners but the one at the
/// pane's edge, reaching 85% across (KokonutUI's chat).
pub(crate) fn bubble() -> View {
    view()
        .max_w(relative(look::AI_BUBBLE_MOST))
        .px(px(look::AI_BUBBLE_PAD_X))
        .py(px(look::AI_BUBBLE_PAD_Y))
        .rounded(px(look::AI_BUBBLE_RADIUS))
        .rounded_br(px(look::AI_BUBBLE_TAIL))
        .bg(palette().ai.bubble)
        .style_with(liquid::skin(Part::Bubble))
}

/// A message box pill (the mode, Code File, the model): KokonutUI's ghost
/// pill, its words with no wash until pointed at (Q1468).
pub(crate) fn ghost_pill() -> View {
    let ai = palette().ai;
    view()
        .flex_row()
        .items_center()
        .h(move || px(look::ai_pill()))
        .px(px(look::AI_PILL_PAD))
        .rounded_full()
        .hover(move |s| s.bg(ai.ghost_hover))
        .active(move |s| s.bg(ai.ghost_pressed))
}

/// The AI pane's one main button, in ink (Q1469).
pub(crate) fn ink_button(label: &str) -> View {
    widgets::button(label, None, ButtonKind::Ink, Size::Pill)
}

/// One of a card's other choices, as words (Q1471).
pub(crate) fn ghost_button(label: &str) -> View {
    widgets::button(label, None, ButtonKind::Ghost, Size::Pill)
}

/// A kind of work's mark (Q1472): a document for a read, a terminal for a
/// run, a globe for the web, a pencil for an edit. A thought has a dot
/// ([`thought_dot`]) and the rest the done tick.
pub(crate) fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Read => "doc.log",
        Kind::Run => "terminal",
        Kind::Web => "globe",
        Kind::Edit => "edit.compose",
        Kind::Thought | Kind::Other => "step.done",
    }
}

/// A finished step's mark: its kind's, grey (Q1472).
pub(crate) fn done_mark(kind: Kind) -> AnyElement {
    match kind {
        Kind::Thought => thought_dot().into_element(),
        kind => icon(kind_icon(kind), look::icon_small, palette().ai.quiet).into_element(),
    }
}

/// A finished thought's mark: a small grey dot.
fn thought_dot() -> View {
    view()
        .size(px(look::AI_THOUGHT_DOT))
        .rounded_full()
        .bg(palette().ai.thread)
}

/// A kind's tint (Q1478); none for a thought or the rest.
pub(crate) fn tint(kind: Kind) -> Option<look::Tint> {
    let ai = palette().ai;
    match kind {
        Kind::Read => Some(ai.read),
        Kind::Run => Some(ai.run),
        Kind::Web => Some(ai.web),
        Kind::Edit => Some(ai.edit),
        Kind::Thought | Kind::Other => None,
    }
}

/// The kinds of work a turn did, before its "Worked for …" (Q1478): small
/// circles, each over the last, each its kind's mark on its pale wash, in
/// the order the turn first did them, three at most. None when it did
/// none of them. The washes are drawn under the marks ([`cut_circles`]).
pub(crate) fn kind_circles(kinds: &[Kind]) -> Option<View> {
    let shown: Vec<(Kind, look::Tint)> = kinds
        .iter()
        .filter_map(|&kind| tint(kind).map(|tint| (kind, tint)))
        .take(look::AI_KINDS_SHOWN)
        .collect();
    if shown.is_empty() {
        return None;
    }
    let washes: Vec<AdaptiveColor> = shown.iter().map(|(_, tint)| tint.wash).collect();
    let mut circles = view()
        .relative()
        .flex_row()
        .items_center()
        .flex_none()
        .test_id("agent-work-kinds")
        .child(
            canvas(move || cut_circles(&washes))
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .pointer_events(PointerEvents::None)
                .test_id("agent-work-kind-washes"),
        );
    for (at, (kind, tint)) in shown.into_iter().enumerate() {
        circles = circles.child(
            view()
                .size(move || px(look::ai_kind_circle()))
                .items_center()
                .justify_center()
                .flex_none()
                .ml(px(if at == 0 { 0.0 } else { -look::AI_KIND_OVERLAP }))
                .test_id("agent-work-kind")
                .child(icon(kind_icon(kind), look::icon_small, tint.mark)),
        );
    }
    Some(circles)
}

/// The circles' washes, left to right, each [`look::AI_KIND_EDGE`] inside
/// its circle, and each circle cut out of the washes before it: where one
/// lies over the last, the gap shows what is under them, the column's
/// glass or its opaque sidebar, as KokonutUI's ring of its page's own
/// colour does on its page (Juanjose, 2026-12-19, the pane back on the
/// column; until then a ring of the page's white or #0A0A0A).
fn cut_circles(washes: &[AdaptiveColor]) -> Painter {
    let across = look::ai_kind_circle();
    let r = across / 2.0;
    let mut paint = Painter::new();
    for (at, &wash) in washes.iter().enumerate() {
        let x = r + at as f32 * (across - look::AI_KIND_OVERLAP);
        if at > 0 {
            paint = paint
                .composite(Composite::DestinationOut)
                .begin_path()
                .arc(x, r, r, 0.0, std::f32::consts::TAU)
                .fill_color(look::hex(0x000000))
                .fill()
                .composite(Composite::SourceOver);
        }
        paint = paint
            .begin_path()
            .arc(x, r, r - look::AI_KIND_EDGE, 0.0, std::f32::consts::TAU)
            .fill_color(super::versions::view::now(wash))
            .fill();
    }
    paint
}

/// The thread from under a step's mark down to the next step's (Q1473):
/// one point, fading downward, in the middle of the marks' column. Laid
/// over its step's view, which is `relative`, it runs past the view's foot
/// to just above the next mark: the steps' gap and the room over a mark.
pub(crate) fn thread() -> View {
    let ai = palette().ai;
    // Over and under a grey mark in its row.
    let room = || (look::ai_step_row() - look::icon_small()) / 2.0;
    view()
        .absolute()
        .left(move || px((look::ai_mark_column() - look::AI_THREAD) / 2.0))
        .top(move || px(look::ai_step_row() - room() + look::AI_THREAD_GAP))
        .bottom(move || px(-(look::AI_STEPS_GAP + room() - look::AI_THREAD_GAP)))
        .w(px(look::AI_THREAD))
        .bg_linear_to_b()
        .gradient_from(ai.thread)
        .gradient_to(ai.thread.opacity(look::AI_THREAD_FADE))
        .test_id("agent-step-thread")
}

/// A step's words, its verb darker than the rest (Q1473); the words are
/// the step's own, only their colours split.
pub(crate) fn step_words(words: &str, verb: AdaptiveColor, rest: AdaptiveColor) -> Text {
    let (head, tail) = super::chat::story::verb_and_rest(words);
    let line = text(head.to_owned()).text_color(verb);
    if tail.is_empty() {
        line
    } else {
        line.child(text(tail.to_owned()).text_color(rest))
    }
}
