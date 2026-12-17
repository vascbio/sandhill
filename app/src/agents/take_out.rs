//! Taking a turn back out after Stop, and editing an earlier message
//! (Juanjose, 2026-12-16, E1 B, E2 A, E3 A, E4 A;
//! `docs/design/agent-stop-edit-plan.md`).
//!
//! Under a stopped turn, Edit and Resend and Remove; under each of the
//! user's messages, Edit while the pointer is over it. Each asks once in
//! place, naming the files the turns taken out changed (ticked: they are
//! put back), and saying that code run in the R or Python session stays.
//! Then the agent takes the turns out of its conversation (Codex:
//! `thread/revert` before the turn), Sandhill puts the files back from the
//! changes it recorded for the turns' file cards, only where a file is
//! still as the turns left it, and the message goes back in the box with
//! its chips (not after Remove). Claude Code's part waits for its trial:
//! its conversations show these controls greyed, with why.

use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{Call, Deleted, FileText, FileWritten};
use serde_json::{Value, json};

use super::chat::{self, story::Change, story::MadeFile};
use super::{Conversation, GuideChip};
use crate::{
    look::{self, palette},
    welcome::widgets::{self, Kind, Size},
    workbench::Workbench,
};

/// Why Claude Code's conversations show these controls greyed: its rewind
/// menu, driven by keys, waits for a trial with a real Claude Code
/// (Juanjose, 2026-12-16).
pub(crate) const NOT_YET: &str = "Not available for Claude Code yet.";

/// Which press asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum What {
    /// Edit and Resend, under the stopped turn: the message goes back in
    /// the box.
    Resend,
    /// Remove, under the stopped turn: nothing goes in the box.
    Remove,
    /// Edit, under one of the user's messages: it and the turns after it
    /// go, and it goes back in the box.
    Edit,
}

/// A take-out being asked about, or under way once `op` is set.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TakeOut {
    pub conversation: String,
    /// The first turn taken out.
    pub turn: String,
    /// It and the turns after it.
    pub turns: Vec<String>,
    pub what: What,
    /// The message and its chips, for the box.
    pub text: String,
    pub chips: Vec<Value>,
    /// What the turns changed, each file once, in the order they changed it.
    pub files: Vec<MadeFile>,
    /// The tick: put the files back.
    pub put_back: bool,
    /// Set once confirmed: the agent's `revert` or `error` entry names it.
    pub op: Option<String>,
}

/// Whether this agent can take turns out yet.
pub(crate) fn available(kind: &str) -> bool {
    kind == "codex"
}

/// The question, for `turn` of `c` and the turns after it.
pub(crate) fn ask(a: &super::Agents, c: &Conversation, turn: &str, what: What) {
    if !available(&c.info.kind) || c.going() {
        return;
    }
    let chart = c.chart();
    let Some(at) = chart.turns.iter().position(|t| t.id == turn) else {
        return;
    };
    let taken = &chart.turns[at..];
    let mut files: Vec<MadeFile> = Vec::new();
    for t in taken {
        for file in &t.files {
            match files.iter_mut().find(|f| f.path == file.path) {
                Some(kept) => kept.changes.extend(file.changes.iter().cloned()),
                None => files.push(file.clone()),
            }
        }
    }
    a.take_out.set(Some(TakeOut {
        conversation: c.info.id.clone(),
        turn: turn.to_string(),
        turns: taken.iter().map(|t| t.id.clone()).collect(),
        what,
        text: taken[0].text.clone(),
        chips: taken[0].chips.clone(),
        put_back: !files.is_empty(),
        files,
        op: None,
    }));
}

/// The question's verb: the agent takes the turns out, then Sandhill puts
/// the files back and the message in the box.
pub(crate) fn confirm(wb: &Workbench) {
    let a = wb.agents.clone();
    let Some(mut asked) = a.take_out.get_untracked().filter(|t| t.op.is_none()) else {
        return;
    };
    let Some(daemon) = wb.daemon() else { return };
    let op = format!("take-out-{}", crate::workbench::now_ms());
    asked.op = Some(op.clone());
    a.take_out.set(Some(asked.clone()));
    let what = if asked.what == What::Edit {
        "edit"
    } else {
        "stopped"
    };
    let sent = daemon.call_in_order::<Value>(Call::TellTerminal {
        terminal: asked.conversation.clone(),
        command: json!({"kind": "undo", "turn": asked.turn, "op": op, "what": what}),
    });
    let workbench = wb.clone();
    wb.task(async move {
        let a = &workbench.agents;
        if let Err(err) = sent.await {
            a.take_out.set(None);
            a.problem.set(Some(format!("{err:#}")));
            return;
        }
        // The agent answers with a `revert` entry, or an `error` entry that
        // the conversation shows, each naming `op`.
        let mut answer = None;
        for _ in 0..1200 {
            answer = a.conversations.with_untracked(|all| {
                all.iter()
                    .find(|c| c.info.id == asked.conversation)
                    .and_then(|c| {
                        c.entries
                            .values()
                            .find(|e| e.event["op"] == op.as_str())
                            .map(|e| e.event["kind"] == "revert")
                    })
            });
            if answer.is_some() {
                break;
            }
            timer(Duration::from_millis(100)).await;
        }
        match answer {
            Some(true) => finish(&workbench, &asked, &op).await,
            Some(false) => a.take_out.set(None),
            None => {
                a.take_out.set(None);
                a.problem.set(Some(
                    "The agent didn't answer, so nothing was taken out.".into(),
                ));
            }
        }
    });
}

/// After the agent took the turns out: the files, the line saying so,
/// the message in the box.
async fn finish(wb: &Workbench, asked: &TakeOut, op: &str) {
    let a = &wb.agents;
    let (put, left) = if asked.put_back {
        put_back(wb, &asked.files).await
    } else {
        (Vec::new(), Vec::new())
    };
    if (!put.is_empty() || !left.is_empty())
        && let Some(daemon) = wb.daemon()
    {
        let _: anyhow::Result<Value> = daemon
            .call_in_order(Call::TellTerminal {
                terminal: asked.conversation.clone(),
                command: json!({"kind": "chat_note", "event": {
                    "kind": "put_back", "op": op, "files": put, "left": left}}),
            })
            .await;
    }
    a.take_out.set(None);
    if asked.what != What::Remove
        && a.selected.get_untracked().as_deref() == Some(&asked.conversation)
    {
        refill(a, &asked.text, &asked.chips);
    }
}

/// The message back in the box with its chips; a Guide chip goes back as
/// the box's own Guide chip.
fn refill(a: &super::Agents, text: &str, chips: &[Value]) {
    let guide = chips.iter().find(|c| c["kind"] == "guide").cloned();
    let refs: Vec<Value> = chips
        .iter()
        .filter(|c| c["kind"] != "guide")
        .cloned()
        .collect();
    a.recall.set(None);
    a.update_draft(|draft| {
        draft.text = text.to_string();
        draft.refs = refs;
        if let Some(chip) = guide {
            draft.guide = GuideChip::About(chip);
        }
    });
    super::view::fill_box(a, text);
}

/// Puts back each file as it was before the turns, from their recorded
/// changes, only where the file is still as they left it. Returns the
/// paths put back and those left as they are.
async fn put_back(wb: &Workbench, files: &[MadeFile]) -> (Vec<String>, Vec<String>) {
    let (mut put, mut left) = (Vec::new(), Vec::new());
    let Some(daemon) = wb.daemon() else {
        return (put, files.iter().map(|f| f.path.clone()).collect());
    };
    for file in files {
        let path = if file.path.starts_with('/') {
            Some(file.path.clone())
        } else {
            wb.join(&file.path)
        };
        let Some(path) = path else {
            left.push(file.path.clone());
            continue;
        };
        let changes = super::earlier::known_now(wb, &file.changes);
        let done = async {
            let now: FileText = daemon
                .call(Call::ReadFile { path: path.clone() })
                .await
                .ok()?;
            match undo(&now.text, &changes)? {
                Back::Text(text) => {
                    let _: FileWritten = daemon
                        .call(Call::WriteFile {
                            path: path.clone(),
                            text,
                            expected_mtime_ms: Some(now.mtime_ms),
                            base64: false,
                            create: false,
                        })
                        .await
                        .ok()?;
                }
                // A file the turns made goes to the Trash.
                Back::Remove => {
                    let _: Deleted = daemon
                        .call(Call::DeletePath {
                            path: path.clone(),
                            trash: true,
                        })
                        .await
                        .ok()?;
                }
            }
            Some(())
        }
        .await;
        match done {
            Some(()) => put.push(file.path.clone()),
            None => left.push(file.path.clone()),
        }
    }
    (put, left)
}

/// A file as it was before some changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Back {
    Text(String),
    /// The changes made the file: it goes.
    Remove,
}

/// `now` with `changes` undone, the last first: `None` when the file
/// isn't as they left it, or a change can't be undone (its lines weren't
/// recorded, or file history hasn't said what it replaced).
pub(crate) fn undo(now: &str, changes: &[Change]) -> Option<Back> {
    let mut text = now.to_string();
    for (at, change) in changes.iter().enumerate().rev() {
        if change.earlier.is_some() || change.added.is_none() || change.removed.is_none() {
            return None;
        }
        if change.diff.trim().is_empty() {
            continue;
        }
        let hunks = hunks(&change.diff)?;
        // The first change made the file: it goes, if it is as made.
        if at == 0 && change.made {
            let made: Vec<&str> = hunks
                .iter()
                .flat_map(|h| h.new.iter().map(String::as_str))
                .collect();
            let lines: Vec<&str> = text.lines().collect();
            return (lines == made).then_some(Back::Remove);
        }
        text = undo_hunks(&text, &hunks)?;
    }
    Some(Back::Text(text))
}

struct Hunk {
    /// Where its new lines start (from 1), when its header says.
    new_start: Option<usize>,
    old: Vec<String>,
    new: Vec<String>,
}

fn hunks(diff: &str) -> Option<Vec<Hunk>> {
    let mut all: Vec<Hunk> = Vec::new();
    for line in diff.lines() {
        if let Some(header) = line.strip_prefix("@@") {
            let numbers = header.split("@@").next().unwrap_or_default();
            let new_start = numbers
                .split_whitespace()
                .find_map(|w| w.strip_prefix('+'))
                .and_then(|p| p.split(',').next())
                .and_then(|n| n.parse().ok());
            all.push(Hunk {
                new_start,
                old: Vec::new(),
                new: Vec::new(),
            });
            continue;
        }
        if line.starts_with("---") && all.is_empty() || line.starts_with("+++") && all.is_empty() {
            continue;
        }
        if line.starts_with('\\') {
            continue;
        }
        let hunk = all.last_mut()?;
        match line.chars().next() {
            Some('+') => hunk.new.push(line[1..].to_string()),
            Some('-') => hunk.old.push(line[1..].to_string()),
            Some(' ') => {
                hunk.old.push(line[1..].to_string());
                hunk.new.push(line[1..].to_string());
            }
            // An empty context line, as some diffs write it.
            None => {
                hunk.old.push(String::new());
                hunk.new.push(String::new());
            }
            _ => return None,
        }
    }
    (!all.is_empty()).then_some(all)
}

/// `text` with each hunk's new lines put back to its old ones, the last
/// hunk first. A hunk's new lines must be found where its header says, or
/// once in the file.
fn undo_hunks(text: &str, hunks: &[Hunk]) -> Option<String> {
    // Each line ends with a new line, but perhaps the last: "" has no
    // lines and "\n" one empty line.
    let unended = !text.is_empty() && !text.ends_with('\n');
    let mut lines: Vec<String> = if text.is_empty() {
        Vec::new()
    } else {
        let body = text.strip_suffix('\n').unwrap_or(text);
        body.split('\n').map(str::to_string).collect()
    };
    for hunk in hunks.iter().rev() {
        let at = if hunk.new.is_empty() {
            // Only lines removed, with no context: they go back where the
            // header says.
            let at = hunk.new_start?;
            (at <= lines.len()).then_some(at)?
        } else {
            find(&lines, &hunk.new, hunk.new_start)?
        };
        lines.splice(at..at + hunk.new.len(), hunk.old.iter().cloned());
    }
    let mut out = String::new();
    for (at, line) in lines.iter().enumerate() {
        out.push_str(line);
        if at + 1 < lines.len() || !unended {
            out.push('\n');
        }
    }
    Some(out)
}

fn find(lines: &[String], block: &[String], hint: Option<usize>) -> Option<usize> {
    let matches = |at: usize| lines.get(at..at + block.len()) == Some(block);
    if let Some(at) = hint.map(|n| n.saturating_sub(1))
        && matches(at)
    {
        return Some(at);
    }
    let mut found = (0..=lines.len().saturating_sub(block.len())).filter(|&at| matches(at));
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

/// The question's words: its title, the tick's label, what stays.
pub(crate) fn words(asked: &TakeOut) -> (String, Option<String>, &'static str, &'static str) {
    let after = asked.turns.len().saturating_sub(1);
    let title = match asked.what {
        What::Resend => "Take this turn out and put your message back in the box?".to_string(),
        What::Remove => "Take this turn out of the conversation?".to_string(),
        What::Edit => match after {
            0 => "Edit this message? It and its reply leave the conversation.".to_string(),
            1 => "Edit this message? It and the turn after it leave the conversation.".to_string(),
            n => {
                format!("Edit this message? It and the {n} turns after it leave the conversation.")
            }
        },
    };
    let changes: usize = asked.files.iter().map(|f| f.changes.len()).sum();
    let tick = match asked.files.as_slice() {
        [] => None,
        [file] => {
            let name = chat::step_details::base_name(&file.path);
            let (added, removed) = chat::story::total(&file.changes);
            Some(match (asked.turns.len(), added, removed) {
                (1, Some(added), Some(removed)) => {
                    format!("Also put back {name} as it was before (+{added} −{removed})")
                }
                (1, ..) => format!("Also put back {name} as it was before"),
                _ if changes > 1 => {
                    format!("Also put back {name} as it was before them ({changes} changes)")
                }
                _ => format!("Also put back {name} as it was before them"),
            })
        }
        many => Some(format!(
            "Also put back {} files as they were before: {}",
            many.len(),
            many.iter()
                .map(|f| chat::step_details::base_name(&f.path))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    };
    let stays = if asked.turns.len() > 1 {
        "Code they ran in your R or Python session stays: its variables, plots and the files that code wrote."
    } else {
        "Code it ran in your R or Python session stays: its variables, plots and the files that code wrote."
    };
    let verb = match asked.what {
        What::Resend => "Take Out",
        What::Remove => "Remove",
        What::Edit => "Edit",
    };
    (title, tick, stays, verb)
}

/// The question in place: its title, the files' tick, what stays, then
/// Cancel before the red verb (CLAUDE.md's rule for a destructive action
/// on one item; Escape is Cancel, from the box).
pub(crate) fn question(wb: &Workbench, asked: TakeOut) -> View {
    let a = wb.agents.clone();
    let (title, tick, stays, verb) = words(&asked);
    let working = asked.op.is_some();
    let p = palette();
    let mut card = view()
        .w_full()
        .gap(px(look::GAP_6))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .bg(p.ink(look::ROW_HOVER))
        .test_id("agent-take-out-question")
        .child(
            text(title)
                .text_size(move || px(look::body()))
                .text_color(p.text)
                .style_with(|s| s.font_weight(FontWeight::SEMIBOLD)),
        );
    if let Some(label) = tick {
        let toggle = a.clone();
        card = card.child(
            widgets::wrapping_checkbox(asked.put_back, &label, move |on| {
                toggle.take_out.update(|t| {
                    if let Some(t) = t {
                        t.put_back = on;
                    }
                });
            })
            .test_id("agent-take-out-files"),
        );
    }
    let cancel = a.clone();
    let confirm_wb = wb.clone();
    card.child(widgets::small(stays, p.muted)).child(
        view()
            .flex_row()
            .justify_end()
            .gap(px(look::GAP_6))
            .child(widgets::enabled(
                widgets::button("Cancel", None, Kind::Plain, Size::Row)
                    .test_id("agent-take-out-cancel")
                    .on_press(move || cancel.take_out.set(None)),
                !working,
            ))
            .child(widgets::enabled(
                widgets::button(verb, None, Kind::Danger, Size::Row)
                    .test_id("agent-take-out-confirm")
                    .on_press(move || confirm(&confirm_wb)),
                !working,
            )),
    )
}

/// Under the stopped turn: Edit and Resend and Remove, or their question.
pub(crate) fn row(wb: &Workbench, turn: String) -> View {
    let a = wb.agents.clone();
    let Some(c) = a.current() else {
        return view();
    };
    if let Some(asked) = a
        .take_out
        .get()
        .filter(|t| t.turn == turn && t.conversation == c.info.id && t.what != What::Edit)
    {
        return question(wb, asked);
    }
    let usable = available(&c.info.kind) && !c.going();
    let (resend, remove) = (a.clone(), a.clone());
    let (resend_c, remove_c) = (c.clone(), c.clone());
    let (resend_turn, remove_turn) = (turn.clone(), turn);
    let note = if available(&c.info.kind) {
        "This turn stays until you choose."
    } else {
        NOT_YET
    };
    view()
        .gap(px(look::GAP_4))
        .test_id("agent-take-out")
        .child(
            view()
                .flex_row()
                .gap(px(look::GAP_6))
                .child(widgets::enabled(
                    widgets::button(
                        "Edit and Resend",
                        Some("edit.rename"),
                        Kind::Plain,
                        Size::Row,
                    )
                    .test_id("agent-take-out-resend")
                    .on_press(move || ask(&resend, &resend_c, &resend_turn, What::Resend)),
                    usable,
                ))
                .child(widgets::enabled(
                    widgets::button("Remove", None, Kind::Plain, Size::Row)
                        .test_id("agent-take-out-remove")
                        .on_press(move || ask(&remove, &remove_c, &remove_turn, What::Remove)),
                    usable,
                )),
        )
        .child(widgets::small(note, palette().muted).test_id("agent-take-out-note"))
}

/// Edit, under one of the user's messages while the pointer is over it;
/// greyed with why for Claude Code.
pub(crate) fn edit_button(wb: &Workbench, turn: String) -> Option<View> {
    let a = wb.agents.clone();
    let c = a.current()?;
    if c.read_only() || c.going() {
        return None;
    }
    let usable = available(&c.info.kind);
    let b = widgets::button("Edit", Some("edit.rename"), Kind::Plain, Size::Row)
        .test_id("agent-message-edit")
        .tooltip(look::tip(if usable {
            "Edit this message and send it again"
        } else {
            NOT_YET
        }))
        .on_press(move || ask(&a, &c, &turn, What::Edit));
    Some(widgets::enabled(b, usable))
}

/// Whether `turn`'s message is among those an Edit question would take
/// out (they show faded while it asks).
pub(crate) fn fading(a: &super::Agents, turn: &str) -> bool {
    a.take_out.with(|t| {
        t.as_ref()
            .is_some_and(|t| t.what == What::Edit && t.turns.iter().any(|id| id == turn))
    })
}

#[cfg(test)]
mod tests;
