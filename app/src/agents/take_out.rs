//! Taking a stopped turn back out (Juanjose, 2026-12-16, E1 B, E3 A, E4 A;
//! `docs/design/agent-stop-edit-plan.md`), and putting back the files turns
//! changed.
//!
//! Under a stopped turn, Edit and Resend and Remove. Edit and Resend, and
//! Edit beside each of the user's messages, make a version of the
//! conversation since 2026-12-18 (Q1512; `super::versions`). Remove asks
//! once in place, naming the files the turn changed (ticked: they are put
//! back), and saying that code run in the R or Python session stays. Then
//! the agent takes the turn out of its conversation (Codex:
//! `thread/revert` before the turn; Claude Code: its rewind menu, driven by
//! keys, `super::rewind`), and Sandhill puts the files back from the
//! changes it recorded for the turn's file cards, only where a file is
//! still as the turn left it. Claude Code forgets a take-out when it starts
//! again unless a message was sent after it, so Sandhill takes the same
//! turns out again first whenever it starts Claude Code again (Juanjose,
//! 2026-12-16, Q1415).

use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_daemon::line_ends::{kept, shown};
use sandhill_proto::{Call, Deleted, FileText, FileWritten};
use serde_json::{Value, json};

use self::chunks::Edit;
use super::Conversation;
use super::chat::{self, story::Change, story::MadeFile};
use crate::{
    look::{self, palette},
    welcome::widgets::{self, Kind, Size},
    workbench::Workbench,
};

mod chunks;

/// A take-out being asked about, or under way once `op` is set.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TakeOut {
    pub conversation: String,
    /// The first turn taken out.
    pub turn: String,
    /// It and the turns after it.
    pub turns: Vec<String>,
    /// The first turn's message, as Claude Code's rewind menu shows it.
    pub text: String,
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
pub(crate) fn ask(wb: &Workbench, c: &Conversation, turn: &str) {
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
                Some(kept) => kept.join(file),
                None => files.push(file.clone()),
            }
        }
    }
    files.retain(|f| undoable(&f.path, &super::earlier::known_now(wb, &f.changes)));
    a.take_out.set(Some(TakeOut {
        conversation: c.info.id.clone(),
        turn: turn.to_string(),
        turns: taken.iter().map(|t| t.id.clone()).collect(),
        text: taken[0].text.clone(),
        put_back: !files.is_empty(),
        files,
        op: None,
    }));
    // Under the stopped turn, the question takes the row's place at the
    // end and is taller: it stays in view while the conversation follows
    // its end.
    a.follow.scroll_to_end();
}

/// The question's verb: the agent takes the turns out, then Sandhill puts
/// the files back.
pub(crate) fn confirm(wb: &Workbench) {
    let a = wb.agents.clone();
    let Some(mut asked) = a.take_out.get_untracked().filter(|t| t.op.is_none()) else {
        return;
    };
    let Some(daemon) = wb.daemon() else { return };
    let op = format!("take-out-{}", crate::workbench::now_ms());
    asked.op = Some(op.clone());
    a.take_out.set(Some(asked.clone()));
    let what = "stopped";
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

/// After the agent took the turns out: the files, and the line saying so.
async fn finish(wb: &Workbench, asked: &TakeOut, op: &str) {
    if asked.put_back {
        put_back_and_say(wb, &asked.conversation, op, &asked.files).await;
    }
    wb.agents.take_out.set(None);
}

/// Puts `files` back as they were before their changes, and says so in
/// `conversation` (the line `op` names): which went back, which had
/// changed since and were left, and which couldn't.
pub(crate) async fn put_back_and_say(
    wb: &Workbench,
    conversation: &str,
    op: &str,
    files: &[MadeFile],
) -> Moved {
    let back = put_back(wb, files).await;
    if !(back.put.is_empty() && back.changed.is_empty() && back.unable.is_empty())
        && let Some(daemon) = wb.daemon()
    {
        let _: anyhow::Result<Value> = daemon
            .call_in_order(Call::TellTerminal {
                terminal: conversation.to_string(),
                command: json!({"kind": "chat_note", "event": {
                    "kind": "put_back", "op": op, "files": back.put,
                    "left": back.changed, "unable": back.unable}}),
            })
            .await;
    }
    back
}

/// What moving the files did: the paths moved, those already as they
/// should be, those changed since (left as they are), and those it
/// couldn't move.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Moved {
    pub put: Vec<String>,
    pub already: Vec<String>,
    pub changed: Vec<String>,
    pub unable: Vec<String>,
}

/// A file's recorded changes to take back, the last first, then to make
/// again, the first first. A take-out only takes back; a switch to another
/// version of the conversation takes back the shown version's own changes
/// and makes the other's (`super::versions`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shift {
    pub path: String,
    pub back: Vec<Change>,
    pub again: Vec<Change>,
    /// The cells those turns deleted, which stay as they are.
    pub deleted: usize,
}

/// Puts back each file as it was before the turns, from their recorded
/// changes, only where the file is still as they left it.
pub(crate) async fn put_back(wb: &Workbench, files: &[MadeFile]) -> Moved {
    let shifts: Vec<Shift> = files
        .iter()
        .map(|f| Shift {
            path: f.path.clone(),
            back: f.changes.clone(),
            again: Vec::new(),
            deleted: f.deleted,
        })
        .collect();
    shift(wb, &shifts).await
}

/// A file a shift would move, as worked out before asking: how many lines
/// it adds and removes, and how it would go.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Planned {
    pub path: String,
    pub added: usize,
    pub removed: usize,
    /// As its shift's.
    pub deleted: usize,
    pub how: How,
}

/// How a file would go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum How {
    Moves,
    Already,
    Changed,
    Unable,
}

/// What `shifts` would do to each file, read now and written nowhere.
pub(crate) async fn plan(wb: &Workbench, shifts: &[Shift]) -> Vec<Planned> {
    let Some(daemon) = wb.daemon() else {
        return Vec::new();
    };
    let mut all = Vec::new();
    for one in shifts {
        let (how, (added, removed)) = match work_out(wb, &daemon, one).await {
            Ok(worked) => match &worked.becomes {
                Becomes::Same => (How::Already, (0, 0)),
                _ => (How::Moves, worked.counts()),
            },
            Err(Why::Changed) => (How::Changed, (0, 0)),
            Err(Why::Unable) => (How::Unable, (0, 0)),
        };
        all.push(Planned {
            path: one.path.clone(),
            added,
            removed,
            deleted: one.deleted,
            how,
        });
    }
    all
}

/// Moves each file by its shift, only where the file is as the shift
/// expects: the open document in the window when it holds the newest text
/// (an agent's cell edits go through it), else the file on disk. A file
/// worked out in full is written; one that isn't is left as it is.
pub(crate) async fn shift(wb: &Workbench, shifts: &[Shift]) -> Moved {
    let mut moved = Moved::default();
    let Some(daemon) = wb.daemon() else {
        moved.unable = shifts.iter().map(|f| f.path.clone()).collect();
        return moved;
    };
    for one in shifts {
        let done = match work_out(wb, &daemon, one).await {
            Ok(worked) => write(wb, &daemon, worked).await,
            Err(why) => Err(why),
        };
        match done {
            Ok(true) => moved.put.push(one.path.clone()),
            Ok(false) => moved.already.push(one.path.clone()),
            Err(Why::Changed) => moved.changed.push(one.path.clone()),
            Err(Why::Unable) => moved.unable.push(one.path.clone()),
        }
    }
    moved
}

/// A file as read now, and what it becomes.
struct Worked {
    path: String,
    ipynb: bool,
    now: Option<FileText>,
    becomes: Becomes,
}

enum Becomes {
    /// It is as it should be already.
    Same,
    Text(String),
    /// It goes to the Trash.
    Remove,
    /// The open notebook's cells, changed there and saved: each cell's
    /// text before and after.
    Cells(Vec<(String, String, String)>),
    /// The chunks of the Quarto page shown, changed there.
    Page(chunks::Moved),
}

/// The lines cells' texts add and remove, before and after.
fn lines<'a>(cells: impl Iterator<Item = (&'a String, &'a String)>) -> (usize, usize) {
    cells.fold((0, 0), |(a, r), (old, new)| {
        let (x, y) = chat::story::line_changes(old, new);
        (a + x, r + y)
    })
}

impl Worked {
    /// The lines it adds and removes.
    fn counts(&self) -> (usize, usize) {
        let now = self.now.as_ref().map_or("", |n| n.text.as_str());
        match &self.becomes {
            Becomes::Same => (0, 0),
            Becomes::Text(text) => chat::story::line_changes(now, text),
            Becomes::Remove => chat::story::line_changes(now, ""),
            Becomes::Cells(cells) => lines(cells.iter().map(|(_, old, new)| (old, new))),
            Becomes::Page(cells) => lines(cells.iter().map(|(_, old, new)| (old, new))),
        }
    }
}

/// Reads the file `one` is for and works out what it becomes: its text
/// now with the shift's changes taken back and made, or the open
/// notebook's cells.
async fn work_out(
    wb: &Workbench,
    daemon: &crate::daemon::Daemon,
    one: &Shift,
) -> Result<Worked, Why> {
    let path = if one.path.starts_with('/') {
        Some(one.path.clone())
    } else {
        wb.join(&one.path)
    }
    .ok_or(Why::Unable)?;
    let back = super::earlier::known_now(wb, &one.back);
    let again = super::earlier::known_now(wb, &one.again);
    let ipynb = crate::notebook::format_of(&path) == Some(crate::notebook::Format::Ipynb);
    let edits = |changes: &[Change]| {
        let all = changes.iter().map(|change| Edit::of(&path, change));
        all.collect::<Option<Vec<Edit>>>()
    };
    if let (Some(back), Some(again)) = (edits(&back), edits(&again)) {
        // The page holds the agent's changes, saved or not; a tab behind
        // has no editor to change.
        let becomes = if wb.shows_page(&path) {
            match chunks::in_page(wb, &back, &again) {
                Ok(moved) if moved.is_empty() => Some(Becomes::Same),
                Ok(moved) => Some(Becomes::Page(moved)),
                Err(_) if !again.is_empty() && chunks::in_page(wb, &again, &[]).is_ok() => {
                    Some(Becomes::Same)
                }
                Err(why) => return Err(why),
            }
        } else if wb.quarto_behind().contains(&path) {
            return Err(Why::Unable);
        } else {
            None
        };
        if let Some(becomes) = becomes {
            return Ok(Worked {
                path,
                ipynb,
                now: None,
                becomes,
            });
        }
    }
    let stat: Vec<sandhill_proto::FileStat> = daemon
        .call(Call::StatFiles {
            paths: vec![path.clone()],
            pixels: false,
        })
        .await
        .map_err(|_| Why::Unable)?;
    let there = stat.first().is_some_and(|s| s.mtime_ms.is_some());
    let now: Option<FileText> = if there {
        let read = if ipynb {
            Call::ReadNotebook { path: path.clone() }
        } else {
            Call::ReadFile { path: path.clone() }
        };
        Some(daemon.call(read).await.map_err(|_| Why::Unable)?)
    } else {
        None
    };
    // The open document holds the agent's cell edits: they move there,
    // and it is saved as the agent's edit was.
    if let Some(read) = &now
        && wb.open_and_current(&path, read.mtime_ms)
        && back
            .iter()
            .chain(&again)
            .all(|c| cell_of(&c.diff).is_some())
    {
        let source = |cell: &str| {
            wb.notebook.with_untracked(|nb| {
                let mut cells = nb.as_ref()?.cells.iter();
                Some(wb.text_shown(cells.find(|c| c.id == cell)?))
            })
        };
        let becomes = match shift_cells(&source, &back, &again) {
            Ok(cells) if cells.iter().all(|(_, old, new)| old == new) => Becomes::Same,
            Ok(cells) => Becomes::Cells(cells),
            Err(why) => {
                if !again.is_empty() && shift_cells(&source, &again, &[]).is_ok() {
                    Becomes::Same
                } else {
                    return Err(why);
                }
            }
        };
        return Ok(Worked {
            path,
            ipynb,
            now,
            becomes,
        });
    }
    let text = now.as_ref().map(|n| n.text.as_str());
    let becomes = match switch_file(&path, text, &back, &again)? {
        None if text.is_none() => Becomes::Same,
        None => Becomes::Remove,
        Some(new) if Some(new.as_str()) == text => Becomes::Same,
        Some(new) => Becomes::Text(new),
    };
    Ok(Worked {
        path,
        ipynb,
        now,
        becomes,
    })
}

/// Writes what a file becomes; `false` when it was as it should be.
async fn write(
    wb: &Workbench,
    daemon: &crate::daemon::Daemon,
    worked: Worked,
) -> Result<bool, Why> {
    let Worked {
        path,
        ipynb,
        now,
        becomes,
    } = worked;
    match becomes {
        Becomes::Same => Ok(false),
        Becomes::Page(moved) => chunks::write(wb, &moved),
        Becomes::Cells(cells) => {
            let cells: Vec<(String, String)> =
                cells.into_iter().map(|(id, _, new)| (id, new)).collect();
            if !wb.set_cells(&path, &cells) {
                return Err(Why::Unable);
            }
            let (sent, saved) = tokio::sync::oneshot::channel();
            wb.autosave_then(move |ok| {
                let _ = sent.send(ok);
            });
            if saved.await.unwrap_or(false) {
                Ok(true)
            } else {
                Err(Why::Unable)
            }
        }
        Becomes::Text(text) => {
            let mtime = now.as_ref().map(|n| n.mtime_ms);
            let call = if ipynb && now.is_some() {
                Call::WriteNotebook {
                    path: path.clone(),
                    text: text.clone(),
                    expected_mtime_ms: mtime,
                }
            } else {
                Call::WriteFile {
                    path: path.clone(),
                    text: text.clone(),
                    expected_mtime_ms: mtime,
                    base64: false,
                    // A file a version made comes back only where nothing is.
                    create: now.is_none(),
                }
            };
            let written: FileWritten = daemon.call(call).await.map_err(|_| Why::Unable)?;
            // An open document that already shows this text (it never saw
            // the agent's change) saves from here on.
            wb.caught_up(&path, &text, written.mtime_ms);
            Ok(true)
        }
        // A file the turns made goes to the Trash.
        Becomes::Remove => {
            let _: Deleted = daemon
                .call(Call::DeletePath {
                    path: path.clone(),
                    trash: true,
                })
                .await
                .map_err(|_| Why::Unable)?;
            Ok(true)
        }
    }
}

/// The open notebook's cells with `back` taken back, the last first, then
/// `again` made, the first first: each changed cell's text before and
/// after.
fn shift_cells(
    source: &dyn Fn(&str) -> Option<String>,
    back: &[Change],
    again: &[Change],
) -> Result<Vec<(String, String, String)>, Why> {
    let mut cells: Vec<(String, String, String)> = Vec::new();
    let steps = back
        .iter()
        .rev()
        .map(|c| (c, false))
        .chain(again.iter().map(|c| (c, true)));
    for (change, forward) in steps {
        let cell = cell_of(&change.diff).ok_or(Why::Unable)?;
        let at = match cells.iter().position(|(id, ..)| *id == cell) {
            Some(at) => at,
            None => {
                let text = source(&cell).ok_or(Why::Unable)?;
                cells.push((cell, text.clone(), text));
                cells.len() - 1
            }
        };
        cells[at].2 = if forward {
            redo_cell_text(&cells[at].2, change)?
        } else {
            undo_cell_text(&cells[at].2, change)?
        };
    }
    Ok(cells)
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
        if let Some(edit) = Edit::of(path, change) {
            text = edit.in_text(&text, false)?;
            continue;
        }
        text = match cell_of(&change.diff) {
            Some(cell) => {
                let nb = crate::notebook::parse_for_agent(path, &text).map_err(|_| Why::Unable)?;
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

/// What a file becomes when one version of a conversation gives way to
/// another (`super::versions`): `back`, the shown version's own changes,
/// taken back, the last first, then `again`, the other's, made, the first
/// first. A file that already holds the other's changes (left there by a
/// switch that didn't move it) stays as it is. `None` for a file that
/// isn't there, or goes.
pub(crate) fn switch_text(
    path: &str,
    now: Option<&str>,
    back: &[Change],
    again: &[Change],
) -> Result<Option<String>, Why> {
    let base = match taken_back(path, now, back) {
        Ok(base) => base,
        Err(_) if holds(path, now, again) => return Ok(now.map(str::to_string)),
        Err(why) => return Err(why),
    };
    if again.is_empty() {
        return Ok(base);
    }
    match redo(path, base.as_deref(), again) {
        Ok(text) => Ok(Some(text)),
        Err(_) if holds(path, base.as_deref(), again) => Ok(base),
        Err(why) => Err(why),
    }
}

/// [`switch_text`] of a file as it is on disk, which keeps its own line
/// ends: the changes can name its lines without them.
fn switch_file(
    path: &str,
    now: Option<&str>,
    back: &[Change],
    again: &[Change],
) -> Result<Option<String>, Why> {
    let lines = now.map(shown);
    let new = switch_text(path, lines.as_deref(), back, again)?;
    Ok(new.map(|new| kept(now.unwrap_or_default(), &new, None)))
}

/// `now` with `back` taken back: `None` when the changes made the file.
fn taken_back(path: &str, now: Option<&str>, back: &[Change]) -> Result<Option<String>, Why> {
    if back.is_empty() {
        return Ok(now.map(str::to_string));
    }
    let now = now.ok_or(Why::Changed)?;
    Ok(match undo(path, now, back)? {
        Back::Text(text) => Some(text),
        Back::Remove => None,
    })
}

/// Whether the file holds `changes` already: they can be taken back from
/// it.
fn holds(path: &str, now: Option<&str>, changes: &[Change]) -> bool {
    !changes.is_empty() && now.is_some_and(|now| undo(path, now, changes).is_ok())
}

/// `now` with `changes` made again, the first first: the text they left.
/// `None` for a file that isn't there, which only a first change that made
/// the file can fill. A cell's own change is made in that cell of the
/// notebook, the rest in the text.
pub(crate) fn redo(path: &str, now: Option<&str>, changes: &[Change]) -> Result<String, Why> {
    if !undoable(path, changes) {
        return Err(Why::Unable);
    }
    let mut text = now.map(str::to_string);
    for (at, change) in changes.iter().enumerate() {
        if change.diff.trim().is_empty() {
            continue;
        }
        let hunks = hunks(&change.diff).ok_or(Why::Unable)?;
        // The first change made the file: it comes back, where nothing is.
        if at == 0 && change.made {
            if text.is_some() {
                return Err(Why::Changed);
            }
            text = Some(made_text(&change.diff, &hunks));
            continue;
        }
        let before = text.as_deref().ok_or(Why::Changed)?;
        if let Some(edit) = Edit::of(path, change) {
            text = Some(edit.in_text(before, true)?);
            continue;
        }
        text = Some(match cell_of(&change.diff) {
            Some(cell) => {
                let nb = crate::notebook::parse_for_agent(path, before).map_err(|_| Why::Unable)?;
                let ix = nb
                    .cells
                    .iter()
                    .position(|c| c.id == cell)
                    .ok_or(Why::Changed)?;
                let mut sources: Vec<String> = nb.cells.iter().map(|c| c.source.clone()).collect();
                sources[ix] = redo_cell_text(&sources[ix], change)?;
                nb.render(&sources).map_err(|_| Why::Unable)?
            }
            None => redo_hunks(before, &hunks).ok_or(Why::Changed)?,
        });
    }
    text.ok_or(Why::Changed)
}

/// The text a change that made a file wrote: its lines, each ended but the
/// last when the diff says it has no new line.
fn made_text(diff: &str, hunks: &[Hunk]) -> String {
    let mut text: String = hunks
        .iter()
        .flat_map(|h| h.new.iter())
        .map(|line| format!("{line}\n"))
        .collect();
    if diff.lines().last().is_some_and(|l| l.starts_with('\\')) {
        text.pop();
    }
    text
}

/// A cell's text with one change to it made again.
fn redo_cell_text(source: &str, change: &Change) -> Result<String, Why> {
    let hunks = hunks(&change.diff).ok_or(Why::Unable)?;
    redo_hunks(source, &hunks).ok_or(Why::Changed)
}

struct Hunk {
    /// Where its old lines start (from 1), when its header says.
    old_start: Option<usize>,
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
            let start = |sign: char| {
                numbers
                    .split_whitespace()
                    .find_map(|w| w.strip_prefix(sign))
                    .and_then(|p| p.split(',').next())
                    .and_then(|n| n.parse().ok())
            };
            all.push(Hunk {
                old_start: start('-'),
                new_start: start('+'),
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
    let (mut lines, unended) = lines_of(text);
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
    Some(joined_lines(&lines, unended))
}

/// `text` with each hunk's old lines made its new ones again, the last
/// hunk first. A hunk's old lines must be found where its header says, or
/// once in the file.
fn redo_hunks(text: &str, hunks: &[Hunk]) -> Option<String> {
    let (mut lines, unended) = lines_of(text);
    for hunk in hunks.iter().rev() {
        let at = if hunk.old.is_empty() {
            // Only lines added, with no context: they go where the header
            // says.
            let at = hunk.old_start?;
            (at <= lines.len()).then_some(at)?
        } else {
            find(&lines, &hunk.old, hunk.old_start)?
        };
        lines.splice(at..at + hunk.old.len(), hunk.new.iter().cloned());
    }
    Some(joined_lines(&lines, unended))
}

/// A text's lines, and whether its last line has no new line: "" has no
/// lines and "\n" one empty line.
fn lines_of(text: &str) -> (Vec<String>, bool) {
    let unended = !text.is_empty() && !text.ends_with('\n');
    let lines = if text.is_empty() {
        Vec::new()
    } else {
        let body = text.strip_suffix('\n').unwrap_or(text);
        body.split('\n').map(str::to_string).collect()
    };
    (lines, unended)
}

/// Lines put back together, each ended but perhaps the last.
fn joined_lines(lines: &[String], unended: bool) -> String {
    let mut out = String::new();
    for (at, line) in lines.iter().enumerate() {
        out.push_str(line);
        if at + 1 < lines.len() || !unended {
            out.push('\n');
        }
    }
    out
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
    let title = "Take this turn out of the conversation?".to_string();
    let changes: usize = asked.files.iter().map(|f| f.changes.len()).sum();
    let but = chat::story::but_deleted(asked.files.iter().map(|f| f.deleted).sum());
    let tick = match asked.files.as_slice() {
        [] => None,
        [file] => {
            let name = chat::step_details::base_name(&file.path);
            let (added, removed) = chat::story::total(&file.changes);
            Some(match (asked.turns.len(), added, removed) {
                (1, Some(added), Some(removed)) => {
                    format!("Also put back {name} as it was before (+{added} −{removed}){but}")
                }
                (1, ..) => format!("Also put back {name} as it was before{but}"),
                _ if changes > 1 => {
                    format!("Also put back {name} as it was before them ({changes} changes){but}")
                }
                _ => format!("Also put back {name} as it was before them{but}"),
            })
        }
        many => Some(format!(
            "Also put back {} files as they were before{but}: {}",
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
    (title, tick, stays, "Remove")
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
            .child(
                widgets::red_button(verb, Size::Row, !working, move || confirm(&confirm_wb))
                    .test_id("agent-take-out-confirm"),
            ),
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
        .filter(|t| t.turn == turn && t.conversation == c.info.id)
    {
        return question(wb, asked);
    }
    if !available(&c.info.kind) {
        return view();
    }
    let usable = !c.going();
    let (resend, remove) = (wb.clone(), wb.clone());
    let remove_c = c.clone();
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
                    // The stopped turn stays as version 1; its message is
                    // edited in place and sent as version 2 (Q1512).
                    .on_press(move || super::versions::view::start_editing(&resend, &resend_turn)),
                    usable,
                ))
                .child(widgets::enabled(
                    widgets::button("Remove", None, Kind::Plain, Size::Row)
                        .test_id("agent-take-out-remove")
                        .on_press(move || ask(&remove, &remove_c, &remove_turn)),
                    usable,
                )),
        )
        .child(
            widgets::small("This turn stays until you choose.", palette().muted)
                .test_id("agent-take-out-note"),
        )
}

/// Edit, left of one of the user's messages while the pointer is over it:
/// the message is edited in place and sent as a version (Q1512). Faded
/// while a turn runs or waits for the user. With less `room` beside the
/// bubble than its word needs, the pencil alone.
pub(crate) fn edit_button(wb: &Workbench, turn: String, room: f32) -> Option<View> {
    let a = wb.agents.clone();
    let c = a.current()?;
    if c.read_only() || !available(&c.info.kind) {
        return None;
    }
    let (button, h) = if room >= look::ai_edit_room() {
        let named = widgets::button("Edit", Some("edit.rename"), Kind::Plain, Size::Row);
        (named, look::control_row())
    } else {
        let pencil = look::icon_button("edit.rename", false, || false).label("Edit".to_owned());
        (pencil, look::tab_track())
    };
    let button = button
        .absolute()
        .right(px(look::GAP_6))
        .bottom(px(look::ai_edit_up(h)))
        .test_id("agent-message-edit");
    if c.going() {
        return Some(
            button
                .opacity(0.4)
                .tooltip(look::tip(super::versions::view::BUSY)),
        );
    }
    let edit_wb = wb.clone();
    Some(
        button
            .tooltip(look::tip("Edit this message and send it as a new version"))
            .on_press(move || super::versions::view::start_editing(&edit_wb, &turn)),
    )
}

#[cfg(test)]
mod tests;
