//! The agent's to-do list as a card at the top of a turn's work (Juanjose,
//! 2026-12-18, Q1475, after KokonutUI's To-dos;
//! `docs/design/ai-pane-kokonut-plan.md`): Claude Code's TodoWrite and
//! Codex's plan both reach Sandhill as a TodoWrite step whose `todos` hold
//! each item's `content` and `status`. The card shows the latest list, a
//! ring and "1 of 4" over the items in the agent's order, each with its
//! mark (Q1472): an ink disc with a check for a done one, struck through;
//! the running mark on the running green's wash for the one in hand; a
//! solid grey ring for one not started (Q1482). It changes in place as
//! the agent updates it, and the "Updated the to-do list" lines go, since
//! it says them. An item ticked off while one looks ticks off as
//! KokonutUI's does (Juanjose, 2026-12-18, Q1504 A): its disc grows in, its
//! check is uncovered, one ring bursts out and a line is drawn through its
//! words, then it stands as any done item. Only while the agent works: one
//! already done when the card is first made, or when an ended turn is
//! opened again, stands still, and nothing loops.

use std::cell::RefCell;
use std::collections::HashMap;

use nsh_core::ClipInset;
use nsh_core::animation::{KeyframeTiming, MotionChannel, MotionSpec};
use nsh_core::element::motion;

use nsh_core::prelude::*;
use serde_json::Value;

use super::chat::{Step, WorkPart};
use crate::look::{self, palette};

/// Where an item stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    NotStarted,
    InHand,
    Done,
}

/// One item: its words and where it stands.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Todo {
    pub words: String,
    pub state: State,
}

/// A step that writes the to-do list.
pub(crate) fn is_list(step: &Step) -> bool {
    step.tool == "TodoWrite"
}

/// The list one TodoWrite step wrote: each item's words (Claude Code's
/// "-ing" words for the one in hand, as KokonutUI and Claude Code show it)
/// and where it stands. An item with no words is left out.
pub(crate) fn list(input: &Value) -> Vec<Todo> {
    input["todos"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let state = match item["status"].as_str() {
                Some("completed") => State::Done,
                Some("in_progress") => State::InHand,
                _ => State::NotStarted,
            };
            let doing = item["activeForm"]
                .as_str()
                .filter(|words| state == State::InHand && !words.trim().is_empty());
            let words = doing.or_else(|| item["content"].as_str())?.trim();
            (!words.is_empty()).then(|| Todo {
                words: words.to_owned(),
                state,
            })
        })
        .collect()
}

/// The latest list among a turn's steps, if it has any items.
pub(crate) fn latest(parts: &[WorkPart]) -> Option<Vec<Todo>> {
    let step = parts.iter().rev().find_map(|part| match part {
        WorkPart::Step { step, .. } if is_list(step) => Some(step),
        _ => None,
    })?;
    Some(list(&step.input)).filter(|items| !items.is_empty())
}

/// The card: KokonutUI's tray around its raised card, the head with the
/// ring and the count, a line fading at both ends, then the items.
pub(crate) fn card(turn: &str, items: &[Todo], working: bool) -> View {
    let p = palette();
    let ai = p.ai;
    let total = items.len();
    let done = items.iter().filter(|t| t.state == State::Done).count();
    let share = if total == 0 {
        0.0
    } else {
        done as f64 * 100.0 / total as f64
    };
    let head = view()
        .flex_row()
        .items_center()
        .h(move || px(look::ai_todo_head()))
        .px(px(look::AI_CARD_PAD))
        .gap(px(look::AI_TODO_HEAD_GAP))
        .child(super::context_panel::ring(
            look::ai_todo_mark(),
            move || share,
            crate::look::accent_mark,
        ))
        .child(
            text("To-dos")
                .text_size(move || px(look::body()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ai.strong),
        )
        .child(view().flex_1())
        .child(
            text(done.to_string())
                .child(text(format!(" of {total}")).text_color(ai.quiet))
                .tabular_nums()
                .text_size(move || px(look::small()))
                .text_color(ai.strong)
                .test_id("agent-todos-count"),
        );
    let rule = view()
        .mx(px(look::AI_CARD_PAD))
        .mb(px(look::AI_TODO_ROWS_PAD))
        .h(px(look::AI_TODO_RULE))
        .bg_linear_to_r()
        .gradient_from(ai.todo_rule.opacity(0.0))
        .gradient_via(ai.todo_rule)
        .gradient_to(ai.todo_rule.opacity(0.0));
    let mut rows = view()
        .px(px(look::AI_TODO_ROWS_PAD))
        .pb(px(look::AI_TODO_ROWS_PAD))
        .gap(px(look::AI_TODO_ROWS_GAP));
    for item in items {
        rows = rows.child(row(turn, item, working));
    }
    super::surfaces::tray()
        .w_full()
        .test_id("agent-todos")
        .child(
            super::surfaces::raised(view(), look::AI_CARD_RADIUS)
                .style_with(look::liquid::on_glass)
                .w_full()
                .overflow_hidden()
                .child(head)
                .child(rule)
                .child(rows),
        )
}

thread_local! {
    /// Where each turn's items stood when its card was last made, so the
    /// one ticked off since ticks off before one's eyes.
    static SEEN: RefCell<HashMap<String, State>> = RefCell::default();
}

/// Where `item` of `turn` stood before, when it was ticked off since the
/// card was last made while the agent works (`working`) and things move:
/// it ticks off live. The first card of a turn, made as a conversation
/// opens, ticks nothing.
fn ticked_since(turn: &str, item: &Todo, working: bool) -> Option<State> {
    let key = format!("{turn}\u{1f}{}", item.words);
    let was = SEEN.with(|seen| seen.borrow_mut().insert(key, item.state));
    was.filter(|was| {
        working && *was != State::Done && item.state == State::Done && look::motion::moves()
    })
}

/// A clip that hides all of a view (`from_left`: from its left edge, so
/// what shows goes from the right), or none of it.
fn wipe(hidden: bool, from_left: bool) -> ClipInset {
    match (hidden, from_left) {
        (false, _) => ClipInset::new(),
        (true, true) => ClipInset::new().left(relative(1.0)),
        (true, false) => ClipInset::new().right(relative(1.0)),
    }
}

/// A done item's disc: the ink with its check. Ticking off (`live`, true
/// once the row is in the window), it grows from 90% as it fades in, its
/// check is uncovered from the left, and one ring bursts out behind it.
fn done_disc(ticking: Option<Signal<bool>>) -> View {
    let (x1, y1, x2, y2) = look::motion::HOUSE;
    let size = move || px(look::ai_todo_mark());
    let Some(live) = ticking else {
        return view()
            .size(size)
            .rounded_full()
            .items_center()
            .justify_center()
            .bg(look::accent)
            .child(crate::icons::glyph("check", look::icon_tick).text_color(look::on_accent));
    };
    let timing = |ms: f32| KeyframeTiming::new(ms).easing(look::motion::house());
    let grows = motion();
    drop(
        grows.play(
            MotionSpec::new(timing(look::motion::CONTROL_MS))
                .values(MotionChannel::Scale, [look::motion::DISC_FROM, 1.0])
                .values(MotionChannel::Opacity, [0.0, 1.0]),
        ),
    );
    let bursts = motion();
    drop(
        bursts.play(
            MotionSpec::new(timing(look::motion::BURST_MS))
                .values(MotionChannel::Scale, [1.0, look::motion::BURST_TO])
                .values(
                    MotionChannel::Opacity,
                    [look::motion::BURST_FROM_OPACITY, 0.0],
                ),
        ),
    );
    view()
        .size(size)
        .relative()
        .child(
            view()
                .absolute()
                .inset_0()
                .rounded_full()
                .border(px(look::AI_TODO_BURST))
                .border_color(look::accent)
                .pointer_events(nsh_core::PointerEvents::None)
                .bind_motion(&bursts),
        )
        .child(
            view()
                .absolute()
                .inset_0()
                .rounded_full()
                .items_center()
                .justify_center()
                .bg(look::accent)
                .bind_motion(&grows)
                .child(
                    view()
                        .clip_path(move || wipe(!live.get(), false))
                        .transition_clip_path()
                        .duration(look::motion::CHECK_MS)
                        .delay(look::motion::CHECK_DELAY_MS)
                        .ease_bezier(x1, y1, x2, y2)
                        .child(
                            crate::icons::glyph("check", look::icon_tick)
                                .text_color(look::on_accent),
                        ),
                ),
        )
}

/// One item's row: its mark beside its words.
fn row(turn: &str, item: &Todo, working: bool) -> View {
    let p = palette();
    let ai = p.ai;
    let was = ticked_since(turn, item, working);
    // Ticking off: false until the row is in the window, then true, which
    // uncovers the check and draws the line.
    let live = was.map(|_| look::motion::after_first_draw());
    let (mark, id, colour) = match item.state {
        State::Done => (done_disc(live), "agent-todo-done", ai.quiet),
        // The running mark, still: the green dashed hollow circle
        // (`docs/design/static-running-mark-plan.md`).
        State::InHand => (
            look::motion::spinner(look::ai_todo_mark),
            "agent-todo-now",
            ai.strong,
        ),
        // An empty grey ring inside the mark's square, solid: the running
        // mark is dashed, and the two stay apart by shape (Juanjose,
        // 2026-12-18, Q1482; Q1293).
        State::NotStarted => (
            view()
                .size(move || px(look::ai_todo_mark() - 2.0 * look::AI_TODO_RING))
                .m(px(look::AI_TODO_RING))
                .rounded_full()
                .border(px(look::AI_TODO_RING))
                .border_color(ai.todo_ring),
            "agent-todo-later",
            ai.mid,
        ),
    };
    let words_in = |colour: AdaptiveColor| {
        text(item.words.clone())
            .text_size(move || px(look::label()))
            .text_color(colour)
    };
    let words = match (item.state, live) {
        // Ticked off live: the struck words in the quiet grey are uncovered
        // from the left over the words as they were, which go as they are
        // covered, so the line is drawn through them in 0.3 s; then the
        // struck words alone, as any done item's.
        (State::Done, Some(live)) => {
            let before = if was == Some(State::InHand) {
                ai.strong
            } else {
                ai.mid
            };
            let settled = signal(false);
            drop(nsh_core::element::set_timeout(
                std::time::Duration::from_millis((look::motion::STRIKE_MS + 150.0) as u64),
                move || settled.set(true),
            ));
            let words = item.words.clone();
            view().flex_1().min_w(px(0.0)).child(dynamic(move || {
                let words_in = |colour: AdaptiveColor| {
                    text(words.clone())
                        .text_size(move || px(look::label()))
                        .text_color(colour)
                };
                if settled.get() {
                    return words_in(ai.quiet)
                        .line_through()
                        .text_decoration_color(ai.quiet)
                        .into_element();
                }
                view()
                    .relative()
                    .child(
                        words_in(before)
                            .clip_path(move || wipe(live.get(), true))
                            .transition_clip_path()
                            .duration(look::motion::STRIKE_MS)
                            .ease_out(),
                    )
                    .child(
                        words_in(ai.quiet)
                            .line_through()
                            .text_decoration_color(ai.quiet)
                            .absolute()
                            .inset_0()
                            .accessibility_elements_hidden(true)
                            .clip_path(move || wipe(!live.get(), false))
                            .transition_clip_path()
                            .duration(look::motion::STRIKE_MS)
                            .ease_out(),
                    )
                    .into_element()
            }))
        }
        (State::Done, None) => view().flex_1().min_w(px(0.0)).child(
            words_in(colour)
                .line_through()
                .text_decoration_color(ai.quiet),
        ),
        _ => view().flex_1().min_w(px(0.0)).child(words_in(colour)),
    };
    let row = view()
        .flex_row()
        .items_start()
        .gap(px(look::AI_TODO_MARK_GAP))
        .min_h(move || px(look::ai_todo_row()))
        .px(px(look::AI_TODO_ROW_PAD_X))
        .py(px(look::AI_TODO_ROW_PAD_Y))
        .rounded(px(look::AI_TODO_RADIUS))
        .test_id(id)
        .child(
            view()
                .flex_none()
                .mt(move || px(look::ai_todo_mark_top()))
                .child(mark),
        )
        .child(words);
    if item.state != State::InHand {
        return row;
    }
    // The one in hand: the running green washing out to the right, and a
    // faint ring of it (KokonutUI's, in Sandhill's running colour).
    let (from, via) = look::AI_TODO_WASH;
    row.bg_linear_to_r()
        .gradient_from(p.running.opacity(from))
        .gradient_via(p.running.opacity(via))
        .gradient_to(p.running.opacity(0.0))
        .border(px(look::AI_RING))
        .border_color(p.running.opacity(look::AI_TODO_WASH_RING))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_list_reads_each_items_words_and_state() {
        let input = json!({"todos": [
            {"content": "Check the sample sheet", "status": "completed"},
            {"content": "Fit DESeq2", "status": "in_progress", "activeForm": "Fitting DESeq2"},
            {"content": "Shrink the fold changes", "status": "pending"},
            {"content": "  ", "status": "pending"},
            {"content": "Write the report"},
        ]});
        assert_eq!(
            list(&input),
            vec![
                Todo {
                    words: "Check the sample sheet".into(),
                    state: State::Done
                },
                Todo {
                    words: "Fitting DESeq2".into(),
                    state: State::InHand
                },
                Todo {
                    words: "Shrink the fold changes".into(),
                    state: State::NotStarted
                },
                Todo {
                    words: "Write the report".into(),
                    state: State::NotStarted
                },
            ]
        );
        // Codex's plan has no "-ing" words: the item's own.
        let codex = json!({"todos": [{"content": "Fit the model", "status": "in_progress"}]});
        assert_eq!(list(&codex)[0].words, "Fit the model");
        assert!(list(&json!({})).is_empty());
    }
}
