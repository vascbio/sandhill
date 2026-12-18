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
//! it says them. Nothing on it moves or loops.

use nsh_core::prelude::*;
use serde_json::Value;

use super::chat::{Step, WorkPart};
use crate::{
    icons::icon,
    look::{self, palette},
};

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
pub(crate) fn card(items: &[Todo]) -> View {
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
            move || p.accent,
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
        rows = rows.child(row(item));
    }
    super::surfaces::tray()
        .w_full()
        .test_id("agent-todos")
        .child(
            super::surfaces::raised(view(), look::AI_CARD_RADIUS)
                .w_full()
                .overflow_hidden()
                .child(head)
                .child(rule)
                .child(rows),
        )
}

/// One item's row: its mark beside its words.
fn row(item: &Todo) -> View {
    let p = palette();
    let ai = p.ai;
    let (mark, id, colour) = match item.state {
        State::Done => (
            view()
                .size(move || px(look::ai_todo_mark()))
                .rounded_full()
                .items_center()
                .justify_center()
                .bg(ai.ink)
                .child(icon("check", look::icon_tick, ai.on_ink)),
            "agent-todo-done",
            ai.quiet,
        ),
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
    let mut words = text(item.words.clone())
        .text_size(move || px(look::label()))
        .text_color(colour)
        .flex_1()
        .min_w(px(0.0));
    if item.state == State::Done {
        words = words.line_through().text_decoration_color(ai.quiet);
    }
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
