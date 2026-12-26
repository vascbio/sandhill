//! Making, showing and removing versions (`docs/design/ai-branches-plan.md`).
//!
//! A version starts as a conversation of its own with the chat before the
//! message it changes (the daemon copies it). Codex copies its thread
//! through the turn before that message; Claude Code resumes a copy of its
//! session, and Sandhill takes the message and the turns after it out of
//! the copy by its rewind menu's keys. The files are then put back if the
//! box's tick says so, and the message goes.

use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{Call, TerminalInfo};
use serde_json::Value;

use super::super::{
    Agents, Conversation, SCREEN, chat::story::MadeFile, rewind, send_existing, take_out,
};
use super::{Making, group_key, view::group_of};
use crate::{settings, workbench::Workbench};

/// Why no version was made, in the words the pane shows.
fn rewind_words(why: rewind::Why) -> &'static str {
    match why {
        rewind::Why::NotReady => "Claude Code wasn't at its prompt, so no version was made.",
        rewind::Why::Typed => {
            "Claude Code's command line has text in it, so no version was made. Clear it there, then try again."
        }
        // The new words would be typed after the old ones.
        rewind::Why::Kept => {
            "Claude Code kept the old message in its command line, so no version was made."
        }
        rewind::Why::Gone => "Claude Code ended, so no version was made.",
        rewind::Why::Unexpected => {
            "Claude Code's rewind menu wasn't as Sandhill expected, so no version was made."
        }
    }
}

impl Agents {
    /// The open conversation, untracked.
    pub(in crate::agents) fn current_untracked(&self) -> Option<Conversation> {
        let id = self.selected.get_untracked()?;
        self.conversations
            .with_untracked(|all| all.iter().find(|c| c.info.id == id).cloned())
    }

    /// Notes that the version `id` was shown, when it has others: a
    /// conversation opens on its version shown last (Q1515).
    pub(in crate::agents) fn note_shown(&self, id: &str) {
        let grouped = self
            .conversations
            .with_untracked(|all| group_of(all, id).is_some());
        if !grouped {
            return;
        }
        let ms = crate::workbench::now_ms();
        self.versions.shown.update(|all| {
            all.insert(id.to_string(), ms);
        });
        settings::save_version_shown(id, ms);
    }

    /// The group of conversation `id`, for the open conversation's view.
    pub(in crate::agents) fn group_of_id(&self, id: &str) -> String {
        self.conversations.with_untracked(|all| {
            all.iter()
                .find(|c| c.info.id == id)
                .map_or_else(|| id.to_string(), |c| group_key(&c.info).to_string())
        })
    }

    /// Shows the version `id` of the open conversation in its place: the
    /// rows from its message `at` on slide in from `side` (-1 left, 1
    /// right), and the place read stays (Q1513).
    pub(in crate::agents) fn show_version(&self, id: &str, side: f32, at: usize) {
        let Some(c) = self
            .conversations
            .with_untracked(|all| all.iter().find(|c| c.info.id == id).cloned())
        else {
            return;
        };
        let chart = c.chart();
        let keys: Vec<String> = chart
            .turns
            .get(at)
            .and_then(|t| {
                let user = format!("u{}", t.id);
                chart.items.iter().position(
                    |i| matches!(i, super::super::chat::Item::User { key, .. } if *key == user),
                )
            })
            .map(|start| {
                chart.items[start..]
                    .iter()
                    .map(super::super::view::item_key)
                    .collect()
            })
            .unwrap_or_default();
        let show_terminal = !c.read_only()
            && c.info
                .agent
                .as_ref()
                .is_some_and(|a| a["view_mode"] == "terminal");
        batch(|| {
            self.versions.slide.set(Some((side, keys)));
            self.selected.set(Some(id.to_string()));
            self.menu.set(None);
            self.problem.set(None);
            self.rename.set(None);
            self.confirm_remove.set(false);
            if self
                .take_out
                .get_untracked()
                .is_some_and(|t| t.op.is_none())
            {
                self.take_out.set(None);
            }
            self.versions.clear();
            self.command_line.set(show_terminal);
            self.switching_view.set(false);
            self.recall.set(None);
            // The place read stays: the rows before the message are the
            // same in every version. A conversation that fits the view
            // goes on following, with no Latest.
            self.follow.read_back();
        });
        self.note_shown(id);
        // The slide is for the rows made by this switch only.
        let slide = self.versions.slide;
        request_animation_frame(move |_| slide.set(None));
    }

    /// Makes a version of `c` whose message `turn` says `words` with
    /// `chips`, after putting `files` back as they were before it (the
    /// box's tick). The version shows once its message is sent; if it
    /// can't be made, it goes and the pane says why.
    pub(in crate::agents) fn make_version(
        &self,
        wb: &Workbench,
        c: &Conversation,
        turn: &str,
        words: String,
        chips: Vec<Value>,
        put_back: bool,
    ) {
        if !wb.trusted()
            || self.pending.get_untracked()
            || self.versions.making.get_untracked().is_some()
            || c.read_only()
            || c.going()
            || !take_out::available(&c.info.kind)
        {
            return;
        }
        let Some(daemon) = wb.daemon() else { return };
        let entries: Vec<super::super::chat::Entry> = c.entries.values().cloned().collect();
        let Some(at) = entries
            .iter()
            .position(|e| e.event["kind"] == "prompt" && e.event["turn"] == turn)
        else {
            return;
        };
        let message = entries[at].event["text"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        // Claude Code's copy holds the messages from this one to its end,
        // and those taken out since the last message, which it forgot.
        let chart = c.chart();
        let shown = chart
            .turns
            .iter()
            .position(|t| t.id == turn)
            .map_or(1, |i| chart.turns.len() - i);
        let back = shown + rewind::owed(&entries).map_or(0, |o| o.back);
        // What the turns from this message on changed: put back if ticked;
        // what stays goes with the version (`carried`).
        let files = super::view::files_from(wb, c, turn);
        let mut options = self.options(Some(c));
        options.fork = Some(c.info.id.clone());
        options.fork_before = Some(turn.to_string());
        options.refs = Vec::new();
        let kind = c.info.kind.clone();
        let source = c.info.id.clone();
        let request = Call::StartTerminal {
            kind: kind.clone(),
            cwd: Some(c.info.cwd.clone()),
            project: c.info.project.clone(),
            cols: Some(SCREEN.0),
            rows: Some(SCREEN.1),
            options,
            prompt: None,
        };
        let generation = self.generation.get_untracked();
        batch(|| {
            self.pending.set(true);
            self.problem.set(None);
            self.versions.editing.set(None);
            self.versions.making.set(Some(Making {
                conversation: source.clone(),
                turn: turn.to_string(),
                words: words.clone(),
            }));
        });
        let this = self.clone();
        let workbench = wb.clone();
        wb.task(async move {
            let started = daemon.call::<TerminalInfo>(request).await;
            if this.generation.get_untracked() != generation {
                return;
            }
            let made = match started {
                Ok(info) => {
                    let id = info.id.clone();
                    // Its own entries come after it was made; what was
                    // copied is older.
                    let since = info.created_ms;
                    this.follow(&workbench, info);
                    let sent = this
                        .send_version(
                            &workbench,
                            &id,
                            since,
                            Sending {
                                kind: &kind,
                                back,
                                message: &message,
                                words,
                                chips,
                                files: &files,
                                put_back,
                            },
                        )
                        .await;
                    match sent {
                        Ok(()) => Ok(id),
                        Err(why) => {
                            this.drop_version(&workbench, &id).await;
                            Err(why)
                        }
                    }
                }
                Err(err) => Err(format!("No version was made: {err:#}")),
            };
            batch(|| {
                this.pending.set(false);
                this.versions.making.set(None);
            });
            match made {
                Ok(id) => {
                    if this.selected.get_untracked().as_deref() == Some(source.as_str()) {
                        this.select_later(Some(id));
                    }
                }
                Err(why) => this.problem.set(Some(why)),
            }
        });
    }

    /// The version `id`, started at `since`: once its agent has its
    /// conversation, Claude Code's copy loses the message and the turns
    /// after it, the files go back, and the message goes.
    async fn send_version(
        &self,
        wb: &Workbench,
        id: &str,
        since: i64,
        sending: Sending<'_>,
    ) -> Result<(), String> {
        let daemon = wb.daemon().ok_or("Sandhill lost its connection.")?;
        self.version_ready(id, since).await?;
        if sending.kind == "claude" {
            let screen = self
                .ready_screen(id)
                .await
                .ok_or(rewind_words(rewind::Why::NotReady))?;
            rewind::rewind(&screen, sending.back, sending.message)
                .await
                .map_err(|why| rewind_words(why).to_string())?;
        }
        // The files go back first, so the agent finds them as they were.
        // What stays is noted with the version: a switch to it later puts
        // those changes in as well, as its files had them.
        let moved = if sending.put_back && !sending.files.is_empty() {
            take_out::put_back(wb, sending.files).await
        } else {
            take_out::Moved::default()
        };
        let carried: Vec<MadeFile> = sending
            .files
            .iter()
            .filter(|f| !moved.put.contains(&f.path) && !moved.already.contains(&f.path))
            .map(|f| MadeFile {
                path: f.path.clone(),
                changes: super::super::earlier::known_now(wb, &f.changes),
                deleted: f.deleted,
            })
            .collect();
        let op = format!("version-{}", crate::workbench::now_ms());
        let _: anyhow::Result<Value> = daemon
            .call_in_order(Call::TellTerminal {
                terminal: id.to_string(),
                command: serde_json::json!({"kind": "chat_note", "event": {
                    "kind": "put_back", "op": op, "files": moved.put,
                    "left": moved.changed, "unable": moved.unable,
                    "carried": super::super::chat::story::files_json(&carried)}}),
            })
            .await;
        let refs: Vec<Value> = sending.chips;
        send_existing(&daemon, sending.kind, id.to_string(), sending.words, refs)
            .await
            .map_err(|err| format!("The message wasn't sent: {err:#}"))?;
        // Sent once the version's chat has it.
        for _ in 0..300 {
            let sent = self.conversations.with_untracked(|all| {
                all.iter()
                    .find(|c| c.info.id == id)
                    .is_some_and(|c| own(c, since).any(|e| e.event["kind"] == "prompt"))
            });
            if sent {
                return Ok(());
            }
            timer(Duration::from_millis(100)).await;
        }
        Err("The agent didn't take the message, so no version was made.".into())
    }

    /// Waits until the version's agent says its conversation started (a
    /// `session` entry of its own), or why it couldn't.
    async fn version_ready(&self, id: &str, since: i64) -> Result<(), String> {
        for _ in 0..600 {
            let seen = self.conversations.with_untracked(|all| {
                let c = all.iter().find(|c| c.info.id == id)?;
                own(c, since).find_map(|e| match e.event["kind"].as_str() {
                    Some("session") => Some(Ok(())),
                    Some("error") => Some(Err(e.event["text"]
                        .as_str()
                        .unwrap_or("The agent couldn't start.")
                        .to_string())),
                    _ => None,
                })
            });
            if let Some(seen) = seen {
                return seen;
            }
            timer(Duration::from_millis(100)).await;
        }
        Err("The agent didn't start, so no version was made.".into())
    }

    /// The version's Claude Code screen, once it has been read.
    async fn ready_screen(&self, id: &str) -> Option<super::super::AgentTerminal> {
        for _ in 0..300 {
            let screen = self.screen_of(id).filter(|s| s.offset().is_some());
            if screen.is_some() {
                timer(Duration::from_millis(800)).await;
                return screen;
            }
            timer(Duration::from_millis(100)).await;
        }
        None
    }

    /// A version that couldn't be made goes.
    async fn drop_version(&self, wb: &Workbench, id: &str) {
        if let Some(daemon) = wb.daemon() {
            let _: anyhow::Result<Value> = daemon
                .call_in_order(Call::CloseTerminal {
                    terminal: id.to_string(),
                })
                .await;
        }
        self.conversations
            .update(|all| all.retain(|c| c.info.id != id));
        self.drafts.update(|drafts| {
            drafts.remove(&Some(id.to_string()));
        });
    }

    /// Remove Version… confirmed: the version `id` goes, and the version
    /// beside it at the message where it parts shows (Q1516).
    pub(in crate::agents) fn remove_version(&self, wb: &Workbench, id: &str) {
        let Some(next) = super::view::neighbour(self, id) else {
            return;
        };
        let Some(daemon) = wb.daemon() else { return };
        let call = daemon.call_in_order::<Value>(Call::CloseTerminal {
            terminal: id.to_string(),
        });
        let this = self.clone();
        let id = id.to_string();
        let generation = self.generation.get_untracked();
        self.versions.removing.set(false);
        wb.task(async move {
            let result = call.await;
            if this.generation.get_untracked() != generation {
                return;
            }
            match result {
                Ok(_) => {
                    this.conversations
                        .update(|all| all.retain(|c| c.info.id != id));
                    this.drafts.update(|drafts| {
                        drafts.remove(&Some(id.clone()));
                    });
                    if this.selected.get_untracked().as_deref() == Some(id.as_str()) {
                        this.select_later(Some(next));
                    }
                }
                Err(err) => this.problem.set(Some(format!("{err:#}"))),
            }
        });
    }
}

/// A version's own entries: those written since it was made at `since`,
/// not the ones copied from its conversation.
fn own(c: &Conversation, since: i64) -> impl Iterator<Item = &super::super::chat::Entry> + '_ {
    c.entries
        .values()
        .filter(move |e| e.event["at_ms"].as_i64().is_some_and(|at| at >= since))
}

/// What a new version sends once its agent is ready.
struct Sending<'a> {
    kind: &'a str,
    /// Claude Code: how many messages its rewind menu goes up.
    back: usize,
    /// The message the version changes, as Claude Code's menu shows it.
    message: &'a str,
    words: String,
    chips: Vec<Value>,
    /// What the turns from the message on changed, each file once.
    files: &'a [MadeFile],
    /// The tick: put them back.
    put_back: bool,
}
