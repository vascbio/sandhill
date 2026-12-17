//! Taking a turn back out after Stop, and editing an earlier message
//! (Juanjose, 2026-12-16, E1 B, E2 A, E3 A, E4 A;
//! `docs/design/agent-stop-edit-plan.md`).
//!
//! Under a stopped turn, Edit and Resend and Remove; under each of the
//! user's messages, Edit while the pointer is over it. Each asks once in
//! place, naming the files the turns taken out changed (ticked: they are
//! put back), and saying that code run in the R or Python session stays.
//! Then the agent takes the turns out of its conversation (Codex:
//! `thread/revert` before the turn; Claude Code: its rewind menu, driven by
//! keys, `super::rewind`), Sandhill puts the files back from the changes it
//! recorded for the turns' file cards, only where a file is still as the
//! turns left it, and the message goes back in the box with its chips (not
//! after Remove). Claude Code forgets a take-out when it starts again unless
//! a message was sent after it, so Sandhill takes the same turns out again
//! first whenever it starts Claude Code again (Juanjose, 2026-12-16, Q1415).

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

/// Whether this agent can take turns out.
pub(crate) fn available(kind: &str) -> bool {
    matches!(kind, "codex" | "claude")
}

/// The question, for `turn` of `c` and the turns after it. Only files
/// Sandhill can put back are named and ticked.
pub(crate) fn ask(wb: &Workbench, c: &Conversation, turn: &str, what: What) {
    let a = &wb.agents;
    // Not while Sandhill starts the agent again (it may be taking turns
    // out of Claude Code by keys).
    if !available(&c.info.kind) || c.going() || a.pending.get_untracked() {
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
    files.retain(|f| undoable(&f.path, &super::earlier::known_now(wb, &f.changes)));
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
    // Under the stopped turn, the question takes the row's place at the
    // end and is taller: it stays in view while the conversation follows
    // its end (an Edit far up asks where its message is).
    if what != What::Edit {
        a.follow.scroll_to_end();
    }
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
    let claude = a.conversations.with_untracked(|all| {
        all.iter()
            .find(|c| c.info.id == asked.conversation && c.info.kind == "claude")
            .cloned()
    });
    if let Some(c) = claude {
        take_out_of_claude(wb, c, asked, op, what);
        return;
    }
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

/// Claude Code: Sandhill takes the turns out through its rewind menu, then
/// writes the take-out itself (the host keeps it). A Claude Code that
/// isn't running is started again first, without a message. One that ends
/// before the next message owes the take-out: Sandhill takes it out by
/// keys first when it starts Claude Code again (`super::rewind::owed`).
fn take_out_of_claude(wb: &Workbench, c: Conversation, asked: TakeOut, op: String, what: &str) {
    let Some(daemon) = wb.daemon() else { return };
    let workbench = wb.clone();
    let what = what.to_string();
    wb.task(async move {
        let a = &workbench.agents;
        let message = c
            .entries
            .values()
            .find(|e| e.event["kind"] == "prompt" && e.event["turn"] == asked.turn.as_str())
            .and_then(|e| e.event["text"].as_str())
            .unwrap_or(&asked.text)
            .to_string();
        let screen = if c.info.running {
            c.screen.clone()
        } else {
            match a.start_for_take_out(&workbench, &c).await {
                Some(screen) => Some(screen),
                None => {
                    a.take_out.set(None);
                    if a.problem.get_untracked().is_none() {
                        a.problem
                            .set(Some(super::rewind::Why::NotReady.words().into()));
                    }
                    return;
                }
            }
        };
        let outcome = match &screen {
            Some(screen) => super::rewind::rewind(screen, asked.turns.len(), &message).await,
            None => Err(super::rewind::Why::Unexpected),
        };
        let event = match outcome {
            Ok(()) | Err(super::rewind::Why::Kept) => json!({"kind": "revert",
                "turn": asked.turn, "turns": asked.turns, "op": op, "what": what}),
            Err(why) => json!({"kind": "error", "op": op, "text": why.words()}),
        };
        let noted: anyhow::Result<Value> = daemon
            .call_in_order(Call::TellTerminal {
                terminal: asked.conversation.clone(),
                command: json!({"kind": "chat_note", "event": event}),
            })
            .await;
        // Finished once the conversation has the entry, as for Codex: a
        // message sent or a start before it would miss the take-out.
        for _ in 0..100 {
            let arrived = a.conversations.with_untracked(|all| {
                all.iter()
                    .find(|c| c.info.id == asked.conversation)
                    .is_some_and(|c| c.entries.values().any(|e| e.event["op"] == op.as_str()))
            });
            if arrived || noted.is_err() {
                break;
            }
            timer(Duration::from_millis(50)).await;
        }
        match (outcome, noted) {
            (_, Err(err)) => {
                a.take_out.set(None);
                a.problem.set(Some(format!("{err:#}")));
            }
            (Ok(()), Ok(_)) => finish(&workbench, &asked, &op).await,
            (Err(super::rewind::Why::Kept), Ok(_)) => {
                finish(&workbench, &asked, &op).await;
                a.problem.set(Some(super::rewind::Why::Kept.words().into()));
            }
            (Err(_), Ok(_)) => a.take_out.set(None),
        }
    });
}

/// After the agent took the turns out: the files, the line saying so,
/// the message in the box.
async fn finish(wb: &Workbench, asked: &TakeOut, op: &str) {
    let a = &wb.agents;
    let back = if asked.put_back {
        put_back(wb, &asked.files).await
    } else {
        PutBack::default()
    };
    if !(back.put.is_empty() && back.changed.is_empty() && back.unable.is_empty())
        && let Some(daemon) = wb.daemon()
    {
        let _: anyhow::Result<Value> = daemon
            .call_in_order(Call::TellTerminal {
                terminal: asked.conversation.clone(),
                command: json!({"kind": "chat_note", "event": {
                    "kind": "put_back", "op": op, "files": back.put,
                    "left": back.changed, "unable": back.unable}}),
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

/// What putting the files back did: the paths put back, those that had
/// changed since (left as they are), and those it couldn't.
#[derive(Default)]
struct PutBack {
    put: Vec<String>,
    changed: Vec<String>,
    unable: Vec<String>,
}

/// Puts back each file as it was before the turns, from their recorded
/// changes, only where the file is still as they left it: the open
/// document in the window when it holds the newest text (an agent's cell
/// edits go through it), else the file on disk.
async fn put_back(wb: &Workbench, files: &[MadeFile]) -> PutBack {
    let mut back = PutBack::default();
    let Some(daemon) = wb.daemon() else {
        back.unable = files.iter().map(|f| f.path.clone()).collect();
        return back;
    };
    for file in files {
        let path = if file.path.starts_with('/') {
            Some(file.path.clone())
        } else {
            wb.join(&file.path)
        };
        let changes = super::earlier::known_now(wb, &file.changes);
        let done: Result<(), Why> = async {
            let path = path.ok_or(Why::Unable)?;
            let ipynb = crate::notebook::format_of(&path) == Some(crate::notebook::Format::Ipynb);
            let read = if ipynb {
                Call::ReadNotebook { path: path.clone() }
            } else {
                Call::ReadFile { path: path.clone() }
            };
            let now: FileText = daemon.call(read).await.map_err(|_| Why::Unable)?;
            // The open document holds the agent's cell edits: they go back
            // there, and it is saved as the agent's edit was.
            if wb.open_and_current(&path, now.mtime_ms)
                && changes.iter().all(|c| cell_of(&c.diff).is_some())
            {
                let mut cells: Vec<(String, String)> = Vec::new();
                for change in changes.iter().rev() {
                    let cell = cell_of(&change.diff).ok_or(Why::Unable)?;
                    let at = cells.iter().position(|(id, _)| *id == cell);
                    let source = match at {
                        Some(at) => cells[at].1.clone(),
                        None => wb
                            .source_text(&cell)
                            .or_else(|| {
                                wb.notebook.with_untracked(|nb| {
                                    nb.as_ref()?
                                        .cells
                                        .iter()
                                        .find(|c| c.id == cell)
                                        .map(|c| c.source.clone())
                                })
                            })
                            .ok_or(Why::Unable)?,
                    };
                    let undone = undo_cell_text(&source, change)?;
                    match at {
                        Some(at) => cells[at].1 = undone,
                        None => cells.push((cell, undone)),
                    }
                }
                if !wb.set_cells(&path, &cells) {
                    return Err(Why::Unable);
                }
                let (sent, saved) = tokio::sync::oneshot::channel();
                wb.autosave_then(move |ok| {
                    let _ = sent.send(ok);
                });
                return if saved.await.unwrap_or(false) {
                    Ok(())
                } else {
                    Err(Why::Unable)
                };
            }
            match undo(&path, &now.text, &changes)? {
                Back::Text(text) => {
                    let write = if ipynb {
                        Call::WriteNotebook {
                            path: path.clone(),
                            text: text.clone(),
                            expected_mtime_ms: Some(now.mtime_ms),
                        }
                    } else {
                        Call::WriteFile {
                            path: path.clone(),
                            text: text.clone(),
                            expected_mtime_ms: Some(now.mtime_ms),
                            base64: false,
                            create: false,
                        }
                    };
                    let written: FileWritten = daemon.call(write).await.map_err(|_| Why::Unable)?;
                    // An open document that already shows this text (it
                    // never saw the agent's change) saves from here on.
                    wb.caught_up(&path, &text, written.mtime_ms);
                }
                // A file the turns made goes to the Trash.
                Back::Remove => {
                    let _: Deleted = daemon
                        .call(Call::DeletePath {
                            path: path.clone(),
                            trash: true,
                        })
                        .await
                        .map_err(|_| Why::Unable)?;
                }
            }
            Ok(())
        }
        .await;
        match done {
            Ok(()) => back.put.push(file.path.clone()),
            Err(Why::Changed) => back.changed.push(file.path.clone()),
            Err(Why::Unable) => back.unable.push(file.path.clone()),
        }
    }
    back
}

/// A file as it was before some changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Back {
    Text(String),
    /// The changes made the file: it goes.
    Remove,
}

/// Why a file was left as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    /// It isn't as the turns left it.
    Changed,
    /// Its changes can't be undone: their lines weren't recorded, file
    /// history didn't say what they replaced, a cell was added or
    /// deleted, or the file couldn't be read or written.
    Unable,
}

/// The cell a change is to (`@@ … @@ cell ID`), when it is a cell's own.
fn cell_of(diff: &str) -> Option<String> {
    diff.lines()
        .find(|line| line.starts_with("@@"))
        .and_then(|header| header.rsplit_once("@@ cell "))
        .map(|(_, id)| id.trim().to_string())
}

/// Whether Sandhill can undo `changes` to `path`: their lines were
/// recorded, and in a notebook none adds or deletes a cell or a chunk.
pub(crate) fn undoable(path: &str, changes: &[Change]) -> bool {
    let notebook = matches!(
        crate::notebook::format_of(path),
        Some(crate::notebook::Format::Ipynb | crate::notebook::Format::Quarto)
    );
    changes.iter().all(|change| {
        if change.earlier.is_some() || change.added.is_none() || change.removed.is_none() {
            return false;
        }
        let whole = change
            .diff
            .lines()
            .find(|l| l.starts_with("@@"))
            .is_some_and(|h| h.starts_with("@@ -0,0 ") || h.contains(" +0,0 @@"));
        !(notebook && whole && !change.made)
    })
}

/// A cell's text with one change to it undone.
fn undo_cell_text(source: &str, change: &Change) -> Result<String, Why> {
    let hunks = hunks(&change.diff).ok_or(Why::Unable)?;
    undo_hunks(source, &hunks).ok_or(Why::Changed)
}

/// `now`, the text of the file at `path`, with `changes` undone, the last
/// first. A cell's own change is undone in that cell of the notebook, the
/// rest in the text.
pub(crate) fn undo(path: &str, now: &str, changes: &[Change]) -> Result<Back, Why> {
    if !undoable(path, changes) {
        return Err(Why::Unable);
    }
    let mut text = now.to_string();
    for (at, change) in changes.iter().enumerate().rev() {
        if change.diff.trim().is_empty() {
            continue;
        }
        let hunks = hunks(&change.diff).ok_or(Why::Unable)?;
        // The first change made the file: it goes, if it is as made.
        if at == 0 && change.made {
            let made: Vec<&str> = hunks
                .iter()
                .flat_map(|h| h.new.iter().map(String::as_str))
                .collect();
            let lines: Vec<&str> = text.lines().collect();
            return if lines == made {
                Ok(Back::Remove)
            } else {
                Err(Why::Changed)
            };
        }
        text = match cell_of(&change.diff) {
            Some(cell) => {
                let nb = crate::notebook::parse(path, &text).map_err(|_| Why::Unable)?;
                let ix = nb
                    .cells
                    .iter()
                    .position(|c| c.id == cell)
                    .ok_or(Why::Changed)?;
                let mut sources: Vec<String> = nb.cells.iter().map(|c| c.source.clone()).collect();
                sources[ix] = undo_cell_text(&sources[ix], change)?;
                nb.render(&sources).map_err(|_| Why::Unable)?
            }
            None => undo_hunks(&text, &hunks).ok_or(Why::Changed)?,
        };
    }
    Ok(Back::Text(text))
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
    if !available(&c.info.kind) {
        return view();
    }
    let usable = !c.going();
    let (resend, remove) = (wb.clone(), wb.clone());
    let (resend_c, remove_c) = (c.clone(), c.clone());
    let (resend_turn, remove_turn) = (turn.clone(), turn);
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
        .child(
            widgets::small("This turn stays until you choose.", palette().muted)
                .test_id("agent-take-out-note"),
        )
}

/// Edit, under one of the user's messages while the pointer is over it.
pub(crate) fn edit_button(wb: &Workbench, turn: String) -> Option<View> {
    let a = wb.agents.clone();
    let c = a.current()?;
    if c.read_only() || c.going() || !available(&c.info.kind) {
        return None;
    }
    let edit_wb = wb.clone();
    Some(
        widgets::button("Edit", Some("edit.rename"), Kind::Plain, Size::Row)
            .test_id("agent-message-edit")
            .tooltip(look::tip("Edit this message and send it again"))
            .on_press(move || ask(&edit_wb, &c, &turn, What::Edit)),
    )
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
