//! Project conversations. sandhilld owns the processes, chat history and
//! live-kernel tools; the pane sends choices and follows terminal events.

pub mod allowance;
pub mod cell_ai;
pub mod changes;
pub mod chat;
pub mod checks;
pub mod composer;
mod context_panel;
mod earlier;
mod edits;
pub(crate) mod follow;
pub mod history;
mod mentions;
pub(crate) mod notes;
pub mod notify;
mod picker;
mod pictures;
pub mod quick;
mod rewind;
mod suggestions;
pub(crate) mod surfaces;
mod take_out;
mod terminal;
pub mod title_usage;
pub(crate) mod todos;
mod versions;
mod view;

use nsh_core::prelude::*;
use sandhill_proto::{
    AgentAccount, AgentInfo, AgentOptions, Call, SessionInfo, TerminalEvent, TerminalInfo,
    TerminalSubscribed,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

use crate::{
    layout::{Panel, RightTab},
    settings,
    workbench::Workbench,
};
use composer::{Mention, Models};

pub use edits::ask_cell;
pub(crate) use edits::{make_edit, on_request, selection_menu, watch_focus};
pub(crate) use terminal::AgentTerminal;
pub use view::pane;

pub struct Kind {
    pub kind: &'static str,
    pub name: &'static str,
    pub plan: &'static str,
    pub placeholder: &'static str,
}

/// The size, in cells, an agent's command line is started with: Sandhill
/// reads its screen at this size until a view of it is shown.
const SCREEN: (u16, u16) = (100, 30);

pub const KINDS: &[Kind] = &[
    Kind {
        kind: "claude",
        name: "Claude Code",
        plan: "Terminal · your Claude plan",
        placeholder: "Ask Claude…",
    },
    Kind {
        kind: "codex",
        name: "Codex",
        plan: "Codex app-server · your ChatGPT plan",
        placeholder: "Ask Codex…",
    },
];

/// A running AI conversation about a file, for the close card.
#[derive(Clone, Debug, PartialEq)]
pub struct AboutFile {
    pub id: String,
    pub title: String,
    /// "Codex".
    pub agent: String,
    /// Working now (not waiting for a message).
    pub working: bool,
}

/// Whether a conversation is about the file: pinned to it, given it at the
/// start, working in it now, or with it @-mentioned in any message
/// (today's `close_file.rs` `mentions`). `names` are the file's path
/// relative to the project and in full.
fn mentions(c: &Conversation, names: &[&str]) -> bool {
    let is = |v: &serde_json::Value| v.as_str().is_some_and(|s| names.contains(&s));
    let t = &c.info;
    let report = t.agent.as_ref();
    let pinned = report.is_some_and(|a| is(&a["pin"]))
        || t.options.pin.as_deref().is_some_and(|p| names.contains(&p));
    let working_in = report.is_some_and(|a| is(&a["document"]));
    let given = t
        .options
        .refs
        .iter()
        .any(|r| r["kind"] == "file" && is(&r["path"]));
    let mentioned = c.entries.values().any(|e| {
        e.event["kind"] == "prompt"
            && e.event["place"]["refs"]
                .as_array()
                .is_some_and(|refs| refs.iter().any(is))
    });
    pinned || working_in || given || mentioned
}

pub fn kind_of(kind: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.kind == kind)
}

pub fn turned_off(kind: &str) -> bool {
    kind_of(kind).is_none() || settings::agents_off().contains(kind)
}

/// Whether the message `text` begins a turn: a command of Claude Code's own
/// ("/compact") may not.
fn begins_turn(kind: &str, text: &str) -> bool {
    kind != "claude" || !text.starts_with('/')
}

/// Whether `event` shows the turn of a message sent before it: the agent
/// works or asks, the message is in the chat, or it couldn't go. `idle`
/// says nothing: it may be the turn before that ended.
fn turn_shows(event: &TerminalEvent) -> bool {
    let is = |value: &Value, words: &[&str]| value.as_str().is_some_and(|v| words.contains(&v));
    event.exit.is_some()
        || (event.agent.as_ref()).is_some_and(|a| is(&a["state"], &["busy", "waiting"]))
        || (event.chat.as_ref()).is_some_and(|e| is(&e.event["kind"], &["prompt", "error"]))
}

pub fn drives_chat(kind: &str) -> bool {
    kind == "codex"
}

/// A new conversation's options: its code goes to the Console (Juanjose,
/// 2026-11-27; it went into the file in front). A conversation keeps what
/// it was started with.
pub(super) fn fresh_options() -> AgentOptions {
    AgentOptions {
        code: Some("console".into()),
        ..Default::default()
    }
}

/// What General's switches say now, which a conversation keeps from when it
/// starts.
fn general_choices(options: &mut AgentOptions) {
    let now = settings::general();
    options.use_pubomixr_for_ai_plots = Some(now.use_pubomixr_for_ai_plots);
    options.suggest_notes = Some(now.suggest_notes);
}

fn default_kind() -> String {
    ["codex", "claude"]
        .into_iter()
        .find(|k| !turned_off(k))
        .unwrap_or("codex")
        .into()
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Draft {
    text: String,
    refs: Vec<Value>,
    /// The Guide chip of a guided analysis's message.
    guide: GuideChip,
}

/// The Guide chip in a guided analysis's message box
/// (`docs/design/ai-guide-plan.md`, Juanjose, 2026-12-13, Q1318): it says
/// which step the message is about, in one line the agent receives, and
/// is the one thing in the box the user didn't add by hand. It is shown,
/// and its × takes it off this message.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum GuideChip {
    /// The step open in the Guide when the message is sent.
    #[default]
    Follow,
    /// Taken off this message with its ×.
    Off,
    /// The subject picked from the Guide or a new conversation's starter.
    About(Value),
}

#[derive(Clone, Debug, PartialEq)]
enum Menu {
    Models,
    Mode,
    Context,
    History,
    Actions,
    /// The map of the conversation's versions, in a narrow pane (Q1514).
    Versions,
    Mention {
        sign: char,
        query: String,
        typed: bool,
        active: usize,
    },
}

#[derive(Clone, PartialEq)]
struct Conversation {
    info: TerminalInfo,
    entries: BTreeMap<u64, chat::Entry>,
    screen: Option<AgentTerminal>,
    /// When it was sent a message whose turn hasn't shown yet
    /// ([`Agents::turn_due`]).
    due: Option<std::time::Instant>,
}

/// How long Send waits for the turn of the message just sent: one that
/// begins none (an agent that asks to sign in first) doesn't hold it.
const TURN_DUE: std::time::Duration = std::time::Duration::from_secs(10);

impl Conversation {
    fn read_only(&self) -> bool {
        kind_of(&self.info.kind).is_none()
    }

    fn in_history(&self) -> bool {
        !self.read_only()
            || self.entries.values().any(|entry| {
                entry.event["text"]
                    .as_str()
                    .is_some_and(|text| !text.trim().is_empty())
            })
    }

    fn active(&self) -> bool {
        !self.read_only()
            && self.info.running
            && self
                .info
                .agent
                .as_ref()
                .is_some_and(|a| a["state"] == "busy")
    }

    /// Whether its turn goes on: busy, or waiting for the user's answer
    /// (a turn that asks hasn't ended).
    fn going(&self) -> bool {
        !self.read_only()
            && self.info.running
            && self
                .info
                .agent
                .as_ref()
                .is_some_and(|a| a["state"] == "busy" || a["state"] == "waiting")
    }

    fn chart(&self) -> chat::Chat {
        chat::build(
            &self.entries.values().cloned().collect::<Vec<_>>(),
            self.going(),
        )
    }

    /// What History, and the notifications, know of it.
    fn summary(&self) -> history::Summary {
        history::Summary {
            id: self.info.id.clone(),
            name: self.name(),
            kind: self.info.kind.clone(),
            agent: kind_of(&self.info.kind)
                .map_or_else(|| self.info.kind.clone(), |k| k.name.to_string()),
            last_ms: chat::last_active(&self.entries.values().cloned().collect::<Vec<_>>())
                .unwrap_or(self.info.created_ms),
            running: self.info.running && !self.read_only(),
            reported: self
                .info
                .agent
                .as_ref()
                .and_then(|agent| agent["state"].as_str())
                .map(str::to_string),
            chat: self.chart(),
            file: history::file_of(&self.info.options, self.info.agent.as_ref()),
        }
    }

    /// The turn of its latest message.
    fn latest_turn(&self) -> Option<String> {
        self.entries.values().rev().find_map(|entry| {
            (entry.event["kind"] == "prompt")
                .then(|| entry.event["turn"].as_str().map(str::to_owned))
                .flatten()
        })
    }

    fn name(&self) -> String {
        self.info
            .name
            .clone()
            .or_else(|| {
                self.entries.values().find_map(|entry| {
                    (entry.event["kind"] == "prompt")
                        .then(|| entry.event["text"].as_str())
                        .flatten()
                        .map(chat::title_of)
                })
            })
            .unwrap_or_else(|| self.info.title.clone())
    }
}

#[derive(Clone, PartialEq)]
pub struct Agents {
    generation: Signal<u64>,
    conversations: Signal<Vec<Conversation>>,
    selected: Signal<Option<String>>,
    drafts: Signal<HashMap<Option<String>, Draft>>,
    kind: Signal<String>,
    new_options: Signal<AgentOptions>,
    choices: Signal<HashMap<String, AgentOptions>>,
    installed: Signal<Vec<AgentInfo>>,
    accounts: Signal<Vec<AgentAccount>>,
    models: Signal<HashMap<String, Vec<Value>>>,
    sessions: Signal<Vec<SessionInfo>>,
    starter_tables: Signal<Vec<Value>>,
    /// Runs of one's own ended in the Console's session, counted: the new
    /// conversation page reads its tables again after each.
    ran: Signal<u64>,
    problem: Signal<Option<String>>,
    pending: Signal<bool>,
    menu: Signal<Option<Menu>>,
    /// The model popup's own state while it is open.
    picker: Signal<picker::State>,
    mentions: Signal<Option<Vec<Mention>>>,
    mention_request: Signal<u64>,
    command_line: Signal<bool>,
    switching_view: Signal<bool>,
    effort_sequence: Signal<u64>,
    summary: Signal<Option<String>>,
    /// The context panel's "Keep in mind" for Compact.
    compact_note: Signal<String>,
    /// The message box's dragged height, if it was dragged.
    box_height: Signal<Option<f32>>,
    /// How tall what stands at the pane's foot is: the message box and a
    /// card over it; 0 for none. The window's notices show above it.
    pub(crate) foot: Signal<f32>,
    composer: ComponentRef<nsh_base::rich_editor::view::RichEditor>,
    /// The agent's work on the open notebook (`cell_ai`).
    pub(crate) cell_ai: cell_ai::CellAi,
    /// The project notes (`notes`).
    pub(crate) notes: notes::Notes,
    preferences: Signal<u64>,
    confirm_remove: Signal<bool>,
    rename: Signal<Option<String>>,
    /// The open conversation's scroll view, following what the agent
    /// writes only at its end (`follow`).
    pub(crate) follow: follow::Follow,
    /// The project's pictures that answers show (`pictures`).
    pictures: crate::md_images::MdImages,
    #[allow(clippy::type_complexity)]
    recall: Signal<Option<(usize, String)>>,
    pub(crate) editor_changes: Signal<u64>,
    pub(crate) focus_report: Signal<Option<sandhill_proto::Focus>>,
    /// Finished turns whose steps were opened again (their work folds by
    /// default), and the steps whose code and output show, kept here so
    /// a reply coming in doesn't close them.
    pub(crate) open_turns: Signal<std::collections::HashSet<String>>,
    pub(crate) open_steps: Signal<std::collections::HashSet<String>>,
    /// A question's picks and its "Other…" words, by request and question,
    /// kept while another conversation is open (Juanjose, 2026-12-13,
    /// Q1298: they were lost).
    pub(crate) ask_picks: Signal<std::collections::HashMap<String, Vec<String>>>,
    pub(crate) ask_other: Signal<std::collections::HashMap<String, String>>,
    /// What History is searched for.
    pub(crate) history_search: Signal<String>,
    /// What file history said each step replaced (`earlier`).
    pub(crate) earlier: Signal<earlier::Lookups>,
    /// The notifications of this window's conversations (`notify`).
    pub(crate) notify: notify::Follow,
    /// Edit and Resend, Remove or Edit being asked about, or under way
    /// (`take_out`).
    take_out: Signal<Option<take_out::TakeOut>>,
    /// Claude Code's last Stop (`docs/design/agent-stop-edit-plan.md`,
    /// section 16).
    stopping: Signal<Option<Stopping>>,
    /// Versions of the conversations (`versions`).
    pub(crate) versions: versions::State,
}

/// Claude Code stops without a word to Sandhill; its terminal host ends
/// the turn when Claude Code's own record says it was interrupted. Here:
/// a second Stop soon after is passed over (two Escapes open Claude Code's
/// rewind menu), and if the turn still goes on a while later, a line under
/// the box says so (S1, Q1417).
#[derive(Clone, PartialEq)]
struct Stopping {
    conversation: String,
    turn: Option<String>,
    at: std::time::Instant,
    late: bool,
}

/// A Claude Code about to be started again, and the turns it will owe
/// (`rewind::owed`): its last entry before, and its screen then.
struct Restarted {
    owed: rewind::Owed,
    after: u64,
    /// How much of the last Claude Code's output the screen had read.
    before: Option<u64>,
}

impl Restarted {
    fn of(c: &Conversation) -> Option<Self> {
        if c.info.kind != "claude" {
            return None;
        }
        let entries: Vec<chat::Entry> = c.entries.values().cloned().collect();
        Some(Self {
            owed: rewind::owed(&entries)?,
            after: c.entries.keys().next_back().copied().unwrap_or(0),
            before: c.screen.as_ref().and_then(AgentTerminal::offset),
        })
    }
}

/// A second Stop this soon after one is passed over.
const STOP_AGAIN: std::time::Duration = std::time::Duration::from_secs(2);

/// How long after Stop the line shows when Claude Code hasn't stopped
/// (`SANDHILL_TEST_STOP_LINE_MS` shortens it for tests).
fn stop_line_after() -> std::time::Duration {
    std::env::var("SANDHILL_TEST_STOP_LINE_MS")
        .ok()
        .and_then(|ms| ms.parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        .map_or(
            std::time::Duration::from_secs(10),
            std::time::Duration::from_millis,
        )
}

pub(crate) const NOT_STOPPED: &str = "Claude Code hasn't stopped yet. Press Stop again, or show its command line to see what it's doing.";

impl Default for Agents {
    fn default() -> Self {
        Self {
            generation: signal(0),
            conversations: signal(Vec::new()),
            selected: signal(None),
            drafts: signal(HashMap::new()),
            kind: signal(default_kind()),
            new_options: signal(fresh_options()),
            choices: signal(HashMap::new()),
            installed: signal(Vec::new()),
            accounts: signal(Vec::new()),
            models: signal(HashMap::new()),
            sessions: signal(Vec::new()),
            starter_tables: signal(Vec::new()),
            ran: signal(0),
            problem: signal(None),
            pending: signal(false),
            menu: signal(None),
            picker: signal(picker::State::default()),
            mentions: signal(None),
            mention_request: signal(0),
            command_line: signal(false),
            foot: signal(0.0),
            switching_view: signal(false),
            effort_sequence: signal(0),
            summary: signal(None),
            compact_note: signal(String::new()),
            box_height: signal(settings::agent_input_height()),
            composer: component_ref(),
            cell_ai: cell_ai::CellAi::default(),
            notes: notes::Notes::new(),
            preferences: signal(0),
            confirm_remove: signal(false),
            rename: signal(None),
            follow: follow::Follow::default(),
            pictures: Default::default(),
            recall: signal(None),
            focus_report: signal(None),
            open_turns: signal(Default::default()),
            open_steps: signal(Default::default()),
            ask_picks: signal(Default::default()),
            ask_other: signal(Default::default()),
            history_search: signal(String::new()),
            earlier: signal(Default::default()),
            editor_changes: signal(0),
            notify: notify::Follow::default(),
            take_out: signal(None),
            stopping: signal(None),
            versions: versions::State::new(),
        }
    }
}

impl Agents {
    /// How much of the pane's foot floats over the conversation (tracked):
    /// the message box on Liquid Glass; 0 where it stands under it.
    pub(crate) fn foot_over(&self) -> f32 {
        if crate::panes::floats(crate::panes::Tab::Right(crate::layout::RightTab::Ai)) {
            self.foot.get()
        } else {
            0.0
        }
    }

    /// An agent waits for the user (tracked): its conversation is running
    /// and it says it waits, or it asks whether to trust the folder
    /// (today's `Agents::any_waiting`). The device capsule marks it.
    pub fn any_waiting(&self) -> bool {
        self.conversations.with(|all| {
            all.iter().any(|c| {
                !c.read_only()
                    && c.info.running
                    && (c
                        .info
                        .agent
                        .as_ref()
                        .is_some_and(|a| a["state"] == "waiting")
                        || c.screen.as_ref().is_some_and(AgentTerminal::asks_trust))
            })
        })
    }

    /// An agent works on a turn (tracked): its conversation runs and says
    /// it is busy. The AI tab's dot marks it while another tab shows.
    pub fn any_working(&self) -> bool {
        self.conversations
            .with(|all| all.iter().any(Conversation::active))
    }

    pub fn opened(&self, wb: &Workbench) {
        let Some(daemon) = wb.daemon() else { return };
        let Some(project) = wb.project_path() else {
            return;
        };
        let generation = self.generation.get_untracked() + 1;
        for past in self.conversations.get_untracked() {
            let _reply = daemon.call_in_order::<Value>(Call::UnsubscribeTerminal {
                terminal: past.info.id,
            });
        }
        batch(|| {
            self.generation.set(generation);
            self.conversations.set(Vec::new());
            self.drafts.set(HashMap::new());
            self.choices.set(HashMap::new());
            self.sessions.set(Vec::new());
            self.starter_tables.set(Vec::new());
            self.notes.clear();
            self.installed.set(Vec::new());
            self.accounts.set(Vec::new());
            self.models.set(HashMap::new());
            self.focus_report.set(None);
            self.summary.set(None);
            self.new_options.set(fresh_options());
            self.kind.set(default_kind());
            self.pending.set(false);
            self.select(None);
        });
        // The new project's notes, for its cards and its page.
        notes::load(wb);
        let list = daemon.call::<Vec<TerminalInfo>>(Call::ListTerminals);
        self.notify.begin();
        let this = self.clone();
        let load = wb.clone();
        wb.task(async move {
            match list.await {
                Ok(list) if this.generation.get_untracked() == generation => {
                    for info in list.into_iter().filter(|t| {
                        t.project.as_deref() == Some(&project)
                            && sandhill_proto::is_conversation_kind(&t.kind)
                    }) {
                        this.follow(&load, info);
                    }
                }
                Err(err) if this.generation.get_untracked() == generation => this
                    .problem
                    .set(Some(format!("Could not open conversations: {err:#}"))),
                _ => {}
            }
        });
        self.catalogue(wb);
    }

    /// What the new conversation page offers, read again: the project's
    /// sessions, for its chips, and the first tables of the Console's
    /// `session`, for Start with. Run by [`watch_start`]'s effect; it asks
    /// the daemon only while the page is on screen.
    pub(crate) fn refresh_start(&self, wb: &Workbench, session: Option<(String, String)>) {
        // All it follows is read before anything can return: it once
        // returned first for want of a daemon as the window opened and,
        // having read nothing, never ran again (Juanjose, 2026-12-17, Q1443).
        let shown = self.selected.with(Option::is_none)
            && wb.layout.right_tab.get() == RightTab::Ai
            && wb.layout.visible(Panel::Right);
        let trusted = wb
            .project
            .with(|p| p.as_ref().is_some_and(|project| project.trusted));
        let generation = self.generation.get();
        let ran = self.ran.get();
        let Some(daemon) = wb.daemon() else { return };
        if !shown || !trusted {
            return;
        }
        let state = self.clone();
        let workbench = wb.clone();
        wb.task(async move {
            let recent = daemon.call::<Vec<SessionInfo>>(Call::ListSessions).await;
            if state.generation.get_untracked() != generation {
                return;
            }
            if let Ok(recent) = recent {
                state.sessions.set(recent);
            }
            let Some((id, language)) = session else {
                state.starter_tables.set(Vec::new());
                return;
            };
            let listed = daemon
                .call_within::<sandhill_proto::Variables>(
                    Call::ListVariables {
                        session: id.clone(),
                        path: Vec::new(),
                    },
                    std::time::Duration::from_secs(4),
                )
                .await;
            // A newer reading follows a change of project, of the Console's
            // session or another run; this one leaves the rows to it.
            if state.generation.get_untracked() != generation
                || state.ran.get_untracked() != ran
                || !workbench
                    .bottom
                    .console
                    .current_session_untracked()
                    .is_some_and(|(current, _)| current == id)
            {
                return;
            }
            let tables: Vec<Value> = match listed {
                Ok(listed) => listed
                    .variables
                    .into_iter()
                    .filter(|v| v.table)
                    .take(2)
                    .map(|v| {
                        json!({"kind": "variable", "name": v.name, "session": id, "language": language})
                    })
                    .collect(),
                // Busy with a run or another pane's reading, or slow to
                // answer: the rows this session offered stay until the next
                // reading, rather than going and coming back.
                Err(_) => state.starter_tables.with_untracked(|rows| {
                    rows.iter()
                        .filter(|table| table["session"].as_str() == Some(id.as_str()))
                        .cloned()
                        .collect()
                }),
            };
            state.starter_tables.set(tables);
        });
    }

    /// A run of one's own ended in `session` (after Variables and the Data
    /// Explorer asked for theirs): the page reads the Console's tables again
    /// when that is the Console's session.
    pub(crate) fn console_ran(&self, wb: &Workbench, session: &str) {
        if wb
            .bottom
            .console
            .current_session_untracked()
            .is_some_and(|(id, _)| id == session)
        {
            self.ran.update(|n| *n = n.wrapping_add(1));
        }
    }

    pub fn catalogue(&self, wb: &Workbench) {
        self.preferences.update(|rev| *rev = rev.wrapping_add(1));
        let kind = self.kind.get_untracked();
        if turned_off(&kind) && !turned_off(&default_kind()) {
            self.kind.set(default_kind());
            self.new_options.set(fresh_options());
        }
        let Some(daemon) = wb.daemon() else { return };
        let generation = self.generation.get_untracked();
        let devices = daemon.call::<Vec<AgentInfo>>(Call::ListAgents);
        let accounts = daemon.call::<Vec<AgentAccount>>(Call::ListAgentAccounts {
            refresh: false,
            ids: None,
        });
        let sessions = daemon.call::<Vec<SessionInfo>>(Call::ListSessions);
        let this = self.clone();
        let workbench = wb.clone();
        wb.task(async move {
            let (devices, accounts, sessions) = (devices.await, accounts.await, sessions.await);
            if this.generation.get_untracked() != generation {
                return;
            }
            batch(|| {
                if let Ok(list) = devices {
                    this.installed.set(list);
                }
                if let Ok(list) = accounts {
                    this.accounts.set(list);
                }
                if let Ok(list) = sessions {
                    this.sessions.set(list);
                }
            });
            if workbench.trusted() {
                this.load_models(&workbench, &this.kind.get_untracked());
            }
        });
    }

    fn follow(&self, wb: &Workbench, info: TerminalInfo) {
        let Some(daemon) = wb.daemon() else { return };
        let id = info.id.clone();
        let previous = self
            .conversations
            .with_untracked(|all| all.iter().find(|c| c.info.id == id).cloned());
        let chat_from = previous
            .as_ref()
            .and_then(|c| c.entries.keys().next_back())
            .map_or(0, |n| n + 1);
        let read_only = kind_of(&info.kind).is_none();
        let screen = if read_only {
            None
        } else {
            previous
                .as_ref()
                .and_then(|c| c.screen.clone())
                .or_else(|| {
                    let screen = AgentTerminal::new(&info, daemon.clone(), SCREEN).ok()?;
                    // One started earlier may have another size; the
                    // screen read and the program's must agree.
                    if info.running {
                        drop(daemon.call_in_order::<Value>(Call::ResizeTerminal {
                            terminal: info.id.clone(),
                            cols: SCREEN.0,
                            rows: SCREEN.1,
                        }));
                    }
                    Some(screen)
                })
        };
        let from = if read_only {
            Some(u64::MAX)
        } else {
            screen.as_ref().and_then(AgentTerminal::offset)
        };
        match previous {
            Some(_) => self.conversations.update(|all| {
                if let Some(c) = all.iter_mut().find(|c| c.info.id == id) {
                    c.info = info;
                }
            }),
            None => self.conversations.update(|all| {
                all.push(Conversation {
                    info,
                    entries: BTreeMap::new(),
                    screen,
                    due: None,
                })
            }),
        }
        let done = daemon.call_in_order::<TerminalSubscribed>(Call::SubscribeTerminal {
            terminal: id,
            from,
            chat_from: Some(chat_from),
        });
        let this = self.clone();
        let generation = self.generation.get_untracked();
        wb.task(async move {
            if let Err(err) = done.await
                && this.generation.get_untracked() == generation
            {
                this.problem
                    .set(Some(format!("Could not follow the conversation: {err:#}")));
            }
        });
    }

    pub fn event(&self, event: &TerminalEvent) {
        let Some(read_only) = self.conversations.with_untracked(|all| {
            all.iter()
                .find(|c| c.info.id == event.terminal)
                .map(Conversation::read_only)
        }) else {
            return;
        };
        if read_only
            && !event.chat.as_ref().is_some_and(|entry| {
                matches!(entry.event["kind"].as_str(), Some("prompt" | "text"))
                    && entry.event["turn"].is_string()
                    && entry.event["text"].is_string()
            })
        {
            return;
        }
        self.conversations.update(|all| {
            let Some(c) = all.iter_mut().find(|c| c.info.id == event.terminal) else {
                return;
            };
            if let Some(screen) = &c.screen {
                screen.feed(event);
            }
            if turn_shows(event) {
                c.due = None;
            }
            if let Some(entry) = &event.chat {
                c.entries.insert(
                    entry.seq,
                    chat::Entry {
                        seq: entry.seq,
                        event: entry.event.clone(),
                    },
                );
            }
            if let Some(agent) = event.agent.as_ref().and_then(Value::as_object) {
                let status = c.info.agent.get_or_insert_with(|| json!({}));
                if let Some(status) = status.as_object_mut() {
                    status.extend(agent.clone());
                }
            }
            if let Some(exit) = &event.exit
                && exit.ended_ms >= c.info.started_ms
            {
                c.info.running = false;
                c.info.exit = Some(exit.clone());
            }
        });
        if event.chat.is_some() && self.selected.get_untracked().as_deref() == Some(&event.terminal)
        {
            self.follow.scroll_to_end();
        }
        if !read_only && self.selected.get_untracked().as_deref() == Some(&event.terminal) {
            if let Some(report) = &event.agent {
                match report["view_mode"].as_str() {
                    Some("terminal" | "chat") => {
                        self.command_line.set(report["view_mode"] == "terminal");
                        self.switching_view.set(false);
                    }
                    Some("switching_chat" | "switching_terminal") => self.switching_view.set(true),
                    _ => {}
                }
                if let Some(error) = report["view_error"].as_str() {
                    self.problem.set(Some(error.to_owned()));
                }
            }
            if event.exit.is_some() {
                self.switching_view.set(false);
            }
        }
    }

    /// The conversation `id` is sent a message: until its turn shows
    /// ([`turn_shows`]), Send takes no press. It stood there as Send again
    /// in between, and a press just as the turn began reached the Stop in
    /// its place: the turn was stopped and the message stayed in the box
    /// (Juanjose, 2026-12-25).
    fn turn_due(&self, wb: &Workbench, id: &str) {
        let at = std::time::Instant::now();
        self.set_due(id, |_| Some(at));
        let (this, id) = (self.clone(), id.to_owned());
        wb.task(async move {
            timer(TURN_DUE).await;
            this.set_due(&id, |due| due.filter(|due| *due != at));
        });
    }

    fn set_due(
        &self,
        id: &str,
        to: impl FnOnce(Option<std::time::Instant>) -> Option<std::time::Instant>,
    ) {
        self.conversations.update(|all| {
            if let Some(c) = all.iter_mut().find(|c| c.info.id == id) {
                c.due = to(c.due);
            }
        });
    }

    /// A message to the agent running in `id`.
    async fn send_to(
        &self,
        wb: &Workbench,
        daemon: &crate::daemon::Daemon,
        kind: &str,
        id: &str,
        text: String,
        refs: Vec<Value>,
    ) -> anyhow::Result<()> {
        if begins_turn(kind, &text) {
            self.turn_due(wb, id);
        }
        let sent = send_existing(daemon, kind, id.to_owned(), text, refs).await;
        if sent.is_err() {
            self.set_due(id, |_| None);
        }
        sent
    }

    fn select(&self, id: Option<String>) {
        let group = id.as_deref().map(|id| self.group_of_id(id));
        batch(|| {
            self.selected.set(id.clone());
            if self.versions.group.get_untracked() != group {
                self.versions.group.set(group);
            }
            self.versions.clear();
            self.menu.set(None);
            self.problem.set(None);
            self.rename.set(None);
            self.confirm_remove.set(false);
            // A question in place belongs to the conversation it was asked in.
            if self
                .take_out
                .get_untracked()
                .is_some_and(|t| t.op.is_none())
            {
                self.take_out.set(None);
            }
            let show_terminal = self.current().is_some_and(|c| {
                !c.read_only()
                    && c.info
                        .agent
                        .as_ref()
                        .is_some_and(|a| a["view_mode"] == "terminal")
            });
            self.command_line.set(show_terminal);
            self.switching_view.set(false);
            self.recall.set(None);
            self.follow.following.set(true);
        });
        if let Some(id) = &id {
            self.note_shown(id);
        }
        self.follow.scroll_to_end();
    }

    /// [`Self::select`] a while after the press that asked for it (a
    /// conversation has begun, a summary is written): Conversations, opened
    /// meanwhile, stays open (Juanjose, 2026-12-25).
    fn select_later(&self, id: Option<String>) {
        let list = self.menu.get_untracked() == Some(Menu::History);
        batch(|| {
            self.select(id);
            if list {
                self.menu.set(Some(Menu::History));
            }
        });
    }

    /// The conversations `ids`, as the notifications read them.
    pub(crate) fn glances(&self, ids: &[String]) -> Vec<notify::Glance> {
        self.conversations.with_untracked(|all| {
            all.iter()
                .filter(|c| !c.read_only() && ids.contains(&c.info.id))
                .map(|c| {
                    let chat = c.chart();
                    let agent = kind_of(&c.info.kind)
                        .map_or_else(|| c.info.kind.clone(), |k| k.name.to_string());
                    let asks = if c.info.running {
                        chat.waiting
                            .iter()
                            .map(|ask| notify::Asked {
                                id: ask.id.clone(),
                                words: history::asks_words(Some(ask), &agent),
                                at_ms: ask.at_ms,
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                    notify::Glance {
                        id: c.info.id.clone(),
                        name: c.name(),
                        agent,
                        asks,
                        turn: chat.last_turn,
                    }
                })
                .collect()
        })
    }

    /// Whether `conversation` is the one open, History closed.
    pub(crate) fn shows(&self, conversation: &str) -> bool {
        self.selected.get_untracked().as_deref() == Some(conversation)
            && self.menu.get_untracked() != Some(Menu::History)
    }

    /// The conversation whose id `rest` (a notification's id, past its
    /// device) starts with.
    pub(crate) fn conversation_in(&self, rest: &str) -> Option<String> {
        self.conversations.with_untracked(|all| {
            all.iter()
                .map(|c| c.info.id.clone())
                .find(|id| rest.starts_with(&format!("{id}:")))
        })
    }

    /// Opens `conversation`, as a click on its History row does.
    pub(crate) fn open_conversation(&self, conversation: &str) {
        self.select(Some(conversation.to_owned()));
    }

    fn current(&self) -> Option<Conversation> {
        let id = self.selected.get()?;
        self.conversations
            .with(|all| all.iter().find(|c| c.info.id == id).cloned())
    }

    /// What `read` finds in the open conversation, told again only when it
    /// changes. [`Self::current`] changes with each word any agent says: a
    /// part that follows that one is made again each time, and a press that
    /// comes just then goes to a button that is gone (Dismiss and Add to
    /// Notes did nothing; Juanjose, 2026-12-25).
    fn of_current<T: PartialEq + 'static>(
        &self,
        read: impl Fn(&Conversation) -> T + 'static,
    ) -> Memo<Option<T>> {
        let (selected, conversations) = (self.selected, self.conversations);
        computed(move || {
            let id = selected.get()?;
            conversations.with(|all| all.iter().find(|c| c.info.id == id).map(&read))
        })
    }

    fn current_read_only(&self) -> bool {
        let Some(id) = self.selected.get() else {
            return false;
        };
        self.conversations
            .with_untracked(|all| all.iter().any(|c| c.info.id == id && c.read_only()))
    }

    pub(crate) fn provider(&self) -> String {
        let _ = self.preferences.get();
        self.current()
            .map_or_else(|| self.kind.get(), |c| c.info.kind)
    }

    fn draft(&self) -> Draft {
        let id = self.selected.get();
        self.drafts
            .with(|all| all.get(&id).cloned().unwrap_or_default())
    }

    fn update_draft(&self, change: impl FnOnce(&mut Draft)) {
        let id = self.selected.get_untracked();
        self.drafts.update(|all| change(all.entry(id).or_default()));
    }

    /// The Guide chip `draft` would send: what Ask AI named, else, in the
    /// guided layout, the step open in the Guide, and none once taken off
    /// or outside a guided analysis with an agent ready. In the full layout
    /// nothing is added by itself, and a switch takes the step's chip off
    /// or brings it back at once; Ask AI's stays (Juanjose, 2026-12-21,
    /// Q1544). Tracked.
    fn guide_chip_of(&self, wb: &Workbench, draft: &Draft) -> Option<Value> {
        match &draft.guide {
            GuideChip::Off => None,
            GuideChip::About(chip) => wb.guide_chip().map(|_| chip.clone()),
            GuideChip::Follow if wb.guide.guided.get() => wb.guide_chip(),
            GuideChip::Follow => None,
        }
    }

    /// The message box's Guide chip, as shown. Tracked.
    pub(crate) fn guide_chip_shown(&self, wb: &Workbench) -> Option<Value> {
        self.guide_chip_of(wb, &self.draft())
    }

    /// The Guide chip's ×: this message goes without it.
    pub(crate) fn guide_chip_off(&self) {
        self.update_draft(|draft| draft.guide = GuideChip::Off);
    }

    /// The Guide's Ask AI: the chip says what was pressed, and `question`
    /// waits in the box, selected, so typing replaces it. Nothing is sent
    /// (Juanjose, 2026-12-13, Q1320).
    pub(crate) fn ask_guide(&self, chip: Value, question: &str) {
        self.problem.set(None);
        self.update_draft(|draft| {
            draft.guide = GuideChip::About(chip);
            draft.text = question.to_owned();
        });
        view::select_box_text(self, question);
    }

    fn options(&self, convo: Option<&Conversation>) -> AgentOptions {
        match convo {
            Some(c) => self
                .choices
                .with(|all| all.get(&c.info.id).cloned())
                .unwrap_or_else(|| composer::live_options(&c.info)),
            None => self.new_options.get(),
        }
    }

    fn available_models(&self, kind: &str, model: Option<&str>) -> Models {
        if let Some(c) = self.current().filter(|c| c.info.kind == kind)
            && c.info
                .agent
                .as_ref()
                .is_some_and(|v| v["models"].as_array().is_some_and(|m| !m.is_empty()))
        {
            return composer::running_models(&c.info, model);
        }
        self.models.with(|all| {
            composer::listed_models(
                kind,
                all.get(kind).map(Vec::as_slice).unwrap_or_default(),
                model,
            )
        })
    }

    fn load_models(&self, wb: &Workbench, kind: &str) {
        if kind == "claude"
            || turned_off(kind)
            || self.models.with_untracked(|all| all.contains_key(kind))
        {
            return;
        }
        let Some(daemon) = wb.daemon() else { return };
        let kind = kind.to_owned();
        self.models.update(|all| {
            all.insert(kind.clone(), Vec::new());
        });
        let generation = self.generation.get_untracked();
        let this = self.clone();
        wb.task(async move {
            let result = daemon
                .call::<Vec<Value>>(Call::AgentModels { kind: kind.clone() })
                .await;
            if this.generation.get_untracked() == generation {
                this.models.update(|all| match result {
                    Ok(list) => {
                        all.insert(kind, list);
                    }
                    Err(_) => {
                        all.remove(&kind);
                    }
                });
            }
        });
    }

    fn set_choice(
        &self,
        wb: &Workbench,
        convo: Option<Conversation>,
        change: impl FnOnce(&mut AgentOptions),
        mut command: Value,
    ) {
        // The model popup closes itself: a model's pick keeps it open with
        // the model's levels, a level's closes it (Juanjose, 2026-11-27).
        if self.menu.get_untracked() != Some(Menu::Models) {
            self.menu.set(None);
        }
        let mut options = self.options(convo.as_ref());
        change(&mut options);
        let Some(c) = convo else {
            self.new_options.set(options);
            return;
        };
        if turned_off(&c.info.kind)
            || c.active()
            || !c.chart().waiting.is_empty()
            || c.screen.as_ref().is_some_and(AgentTerminal::asks_trust)
        {
            return;
        }
        self.choices.update(|all| {
            all.insert(c.info.id.clone(), options.clone());
        });
        if !c.info.running {
            return;
        }
        command["kind"] = json!("set");
        if c.info.kind == "claude"
            && (command.get("model").is_some()
                || command.get("effort").is_some()
                || command.get("permission").is_some())
        {
            self.claude_choice(wb, c, options, command);
            return;
        }
        if command.get("effort").is_some() && command.get("model").is_none() {
            self.queue_effort(wb, c.info.id, command);
        } else {
            self.effort_sequence.update(|n| *n = n.wrapping_add(1));
            self.call(
                wb,
                Call::TellTerminal {
                    terminal: c.info.id,
                    command,
                },
            );
        }
    }

    fn queue_effort(&self, wb: &Workbench, terminal: String, command: Value) {
        let sequence = self.effort_sequence.get_untracked().wrapping_add(1);
        self.effort_sequence.set(sequence);
        let project = self.generation.get_untracked();
        let workbench = wb.clone();
        wb.task(async move {
            timer(std::time::Duration::from_millis(600)).await;
            let a = &workbench.agents;
            if a.effort_sequence.get_untracked() == sequence
                && a.generation.get_untracked() == project
            {
                a.call(&workbench, Call::TellTerminal { terminal, command });
            }
        });
    }

    fn claude_choice(
        &self,
        wb: &Workbench,
        c: Conversation,
        options: AgentOptions,
        command: Value,
    ) {
        if command["permission"] == "full" {
            if composer::can_resume(&c.info) {
                self.restart(wb, c.info.id, options, None);
            } else {
                self.choices.update(|choices| {
                    choices.remove(&c.info.id);
                });
                self.problem.set(Some(
                    "Start a new conversation to use Bypass permissions.".into(),
                ));
            }
            return;
        }
        let Some(screen) = c.screen else { return };
        let daemon = wb.daemon();
        let a = self.clone();
        let sequence = a.effort_sequence.get_untracked().wrapping_add(1);
        self.effort_sequence.set(sequence);
        let generation = a.generation.get_untracked();
        wb.task(async move {
            let result = async {
                if let Some(mode) = command["permission"].as_str() {
                    for _ in 0..6 {
                        if screen.mode() == Some(mode) {
                            if let Some(daemon) = &daemon {
                                let _: Value = daemon.call_in_order(Call::TellTerminal { terminal: c.info.id.clone(), command }).await?;
                            }
                            return Ok(());
                        }
                        screen.send_key("\x1b[Z").await?;
                        timer(std::time::Duration::from_millis(350)).await;
                    }
                    anyhow::bail!("Claude Code did not switch modes. Its command line shows the modes available here.");
                }
                if command.get("model").is_some() {
                    let text = command["model"].as_str().map_or_else(|| "/model".into(), |id| format!("/model {id}"));
                    screen.command(&text).await?;
                    if command["model"].is_null() && a.selected.get_untracked().as_ref() == Some(&c.info.id) {
                        a.menu.set(None);
                        a.command_line.set(true);
                    }
                } else if let Some(level) = command["effort"].as_str() {
                    timer(std::time::Duration::from_millis(600)).await;
                    if a.effort_sequence.get_untracked() == sequence && a.generation.get_untracked() == generation {
                        screen.command(&format!("/effort {level}")).await?;
                    }
                }
                anyhow::Ok(())
            }.await;
            if let Err(err) = result && a.generation.get_untracked() == generation {
                a.choices.update(|choices| { choices.remove(&c.info.id); });
                a.problem.set(Some(format!("{err:#}")));
            }
        });
    }

    fn answer_trust(&self, wb: &Workbench, c: &Conversation, trust: bool) {
        let Some(screen) = c.screen.clone() else {
            return;
        };
        let a = self.clone();
        wb.task(async move {
            let answer = async {
                if !trust {
                    return screen.send_key("\x1b").await;
                }
                for _ in 0..4 {
                    match screen.trust_answer() {
                        None => return Ok(()),
                        Some(true) => return screen.send_key("\r").await,
                        Some(false) => screen.send_key("\x1b[B").await?,
                    }
                    timer(std::time::Duration::from_millis(250)).await;
                }
                anyhow::bail!("Claude Code’s Yes choice did not come into view.");
            }
            .await;
            if let Err(err) = answer {
                a.problem.set(Some(format!("{err:#}")));
            }
        });
    }

    fn call(&self, wb: &Workbench, call: Call) {
        let Some(daemon) = wb.daemon() else { return };
        let done = daemon.call_in_order::<Value>(call);
        let problem = self.problem;
        let generation = self.generation;
        let epoch = generation.get_untracked();
        wb.task(async move {
            if let Err(err) = done.await
                && generation.get_untracked() == epoch
            {
                problem.set(Some(format!("{err:#}")));
            }
        });
    }

    fn send(&self, wb: &Workbench) {
        self.send_with(wb, None, None);
    }

    /// Sends `text` with `refs` in the conversation shown (or a new one),
    /// leaving the message box as it is: Fix and Explain under a cell.
    pub(crate) fn say(&self, wb: &Workbench, text: String, refs: Vec<Value>) {
        self.send_with(wb, Some((text, refs)), None);
    }

    /// "Ask AI about this notebook": a new conversation with the
    /// conversation's agent (else the new one's), its options set for the
    /// action, and the action's message.
    pub(crate) fn start_about_notebook(
        &self,
        wb: &Workbench,
        action: cell_ai::NotebookAction,
        path: String,
    ) {
        let (kind, options) = match self.current().filter(|c| !c.read_only()) {
            Some(c) => (c.info.kind.clone(), self.options(Some(&c))),
            None => (self.kind.get_untracked(), self.new_options.get_untracked()),
        };
        let options = action.options(&kind, options, &path);
        let page = wb.page_path().is_some();
        let refs = options.refs.clone();
        self.select(None);
        self.send_with(
            wb,
            Some((action.prompt(&path, page), refs)),
            Some((kind, options)),
        );
    }

    /// Sends the message box's message, or `message`; `start` starts a new
    /// conversation of that agent with those options.
    fn send_with(
        &self,
        wb: &Workbench,
        message: Option<(String, Vec<Value>)>,
        start: Option<(String, AgentOptions)>,
    ) {
        if !wb.trusted()
            || self.pending.get_untracked()
            || self
                .take_out
                .with_untracked(|t| t.as_ref().is_some_and(|t| t.op.is_some()))
            || self.summary.get_untracked().is_some()
            || self.command_line.get_untracked()
            || self.switching_view.get_untracked()
        {
            return;
        }
        let c = if start.is_some() {
            None
        } else {
            self.current()
        };
        let kind = match &start {
            Some((kind, _)) => kind.clone(),
            None => c
                .as_ref()
                .map_or_else(|| self.kind.get_untracked(), |c| c.info.kind.clone()),
        };
        if turned_off(&kind) {
            self.problem.set(Some(
                "This agent is turned off. Choose an agent on Settings → Agents.".into(),
            ));
            return;
        }
        // The first message of the run asks macOS whether Sandhill may
        // notify (Q1307; never at launch).
        notify::ask_once();
        if c.as_ref().is_some_and(|c| {
            c.active()
                || !c.chart().waiting.is_empty()
                || c.screen.as_ref().is_some_and(AgentTerminal::asks_trust)
        }) {
            self.problem.set(Some(
                "Wait for the agent or answer its question above.".into(),
            ));
            return;
        }
        let Some(daemon) = wb.daemon() else { return };
        let Some(project) = wb.project_path() else {
            return;
        };
        // The user's own message: back to the end, following it.
        self.follow.follow_end();
        let from_box = message.is_none();
        let (options, kind) = match start {
            Some((kind, options)) => (options, kind),
            None => (self.options(c.as_ref()), kind),
        };
        self.chips_follow(wb);
        let draft = self.draft();
        let (mut prompt, mut refs) = match message {
            Some((text, refs)) => (text, refs),
            None => (draft.text.trim().to_string(), draft.refs.clone()),
        };
        if refs.first().is_some_and(composer::is_slash) {
            let slash = refs.remove(0);
            let (text, reference) = composer::slash_message(&kind, &slash, &prompt);
            prompt = text;
            if let Some(reference) = reference {
                refs.insert(0, reference);
            }
        }
        if prompt.is_empty() && refs.is_empty() {
            return;
        }
        refs.iter_mut().for_each(composer::deleted_chunk);
        // The Guide chip goes with the box's message, never by itself.
        if from_box && let Some(chip) = self.guide_chip_of(wb, &draft) {
            refs.push(chip);
        }

        self.pending.set(true);
        self.menu.set(None);
        self.problem.set(None);
        self.recall.set(None);
        let generation = self.generation.get_untracked();
        let key = self.selected.get_untracked();
        // A Claude Code started again owes the turns taken out since the
        // last message: it starts without the message, they are taken out
        // by keys, then the message goes (Q1415 B).
        let owed = c
            .as_ref()
            .filter(|c| key.is_some() && !c.info.running)
            .and_then(Restarted::of);
        let later = owed.as_ref().map(|_| (prompt.clone(), refs.clone()));
        let begins = owed.is_none() && begins_turn(&kind, &prompt);
        let this = self.clone();
        let workbench = wb.clone();
        wb.task(async move {
            let result = if let Some(c) = c.filter(|c| c.info.running) {
                let id = c.info.id.clone();
                this.send_to(&workbench, &daemon, &c.info.kind, &id, prompt, refs)
                    .await
                    .map(|()| None)
            } else {
                let mut options = options;
                options.refs = if owed.is_some() { Vec::new() } else { refs };
                let request = match &key {
                    Some(id) => Call::RestartTerminal {
                        terminal: id.clone(),
                        options: Some(options),
                        cols: Some(SCREEN.0),
                        rows: Some(SCREEN.1),
                        prompt: owed.is_none().then_some(prompt),
                    },
                    None => {
                        let models = this.available_models(&kind, options.model.as_deref());
                        if options.model.is_none() {
                            options.model =
                                models.models.get(models.start).and_then(|m| m.id.clone());
                        }
                        options.effort = models.start_effort(options.effort.as_deref());
                        options.account = options
                            .account
                            .or_else(|| settings::agent_account(&workbench.host, &kind));
                        general_choices(&mut options);
                        Call::StartTerminal {
                            kind,
                            cwd: Some(project.clone()),
                            project: Some(project),
                            cols: Some(SCREEN.0),
                            rows: Some(SCREEN.1),
                            options,
                            prompt: Some(prompt),
                        }
                    }
                };
                daemon.call::<TerminalInfo>(request).await.map(Some)
            };
            if this.generation.get_untracked() != generation {
                return;
            }
            let owed = owed.filter(|_| result.is_ok());
            if owed.is_none() {
                this.pending.set(false);
            }
            match result {
                Ok(info) => {
                    let mut sent = true;
                    if let Some(info) = info {
                        let id = info.id.clone();
                        this.follow(&workbench, info);
                        if begins {
                            this.turn_due(&workbench, &id);
                        }
                        if this.selected.get_untracked() == key {
                            this.select_later(Some(id.clone()));
                        }
                        if let Some(owed) = owed {
                            sent = this.settle_owed(&workbench, &id, owed, later).await;
                            this.pending.set(false);
                            if !sent && this.problem.get_untracked().is_none() {
                                this.problem.set(Some("Your message wasn't sent.".into()));
                            }
                        }
                    }
                    if from_box && sent {
                        this.drafts.update(|all| {
                            if all.get(&key) == Some(&draft) {
                                all.remove(&key);
                            }
                        });
                    }
                    this.follow.scroll_to_end();
                }
                Err(err) => this
                    .problem
                    .set(Some(format!("Could not send the message: {err:#}"))),
            }
        });
    }

    fn stop(&self, wb: &Workbench, c: &Conversation) {
        if c.info.kind == "claude" && !self.stop_claude(wb, c) {
            return;
        }
        let terminal = c.info.id.clone();
        let command = if c.info.kind == "claude" {
            Call::TerminalInput {
                terminal,
                data: "\x1b".into(),
            }
        } else {
            Call::TellTerminal {
                terminal,
                command: json!({"kind": "interrupt"}),
            }
        };
        self.call(wb, command);
    }

    /// Notes a Stop of Claude Code, and whether its Escape goes: not a
    /// second one this soon after the last.
    fn stop_claude(&self, wb: &Workbench, c: &Conversation) -> bool {
        let turn = c.latest_turn();
        let again = self.stopping.with_untracked(|s| {
            s.as_ref().is_some_and(|s| {
                s.conversation == c.info.id && s.turn == turn && s.at.elapsed() < STOP_AGAIN
            })
        });
        if again {
            return false;
        }
        let at = std::time::Instant::now();
        self.stopping.set(Some(Stopping {
            conversation: c.info.id.clone(),
            turn,
            at,
            late: false,
        }));
        let this = self.clone();
        wb.task(async move {
            timer(stop_line_after()).await;
            this.stopping.update(|s| {
                if let Some(s) = s.as_mut().filter(|s| s.at == at) {
                    s.late = true;
                }
            });
        });
        true
    }

    /// The line under the box while a Claude Code turn goes on a while
    /// after Stop.
    pub(crate) fn not_stopped(&self) -> Option<&'static str> {
        let c = self.current()?;
        self.stopping
            .with(|s| {
                s.as_ref().is_some_and(|s| {
                    s.late && s.conversation == c.info.id && s.turn == c.latest_turn()
                })
            })
            .then_some(())
            .filter(|()| c.going())
            .map(|()| NOT_STOPPED)
    }

    pub fn switch_account(&self, wb: &Workbench, account: AgentAccount) {
        let Some(c) = self.current() else {
            return;
        };
        if c.info.kind != account.kind
            || turned_off(&account.kind)
            || !wb.trusted()
            || self.pending.get_untracked()
            || c.active()
        {
            return;
        }
        let mut options = self.options(Some(&c));
        options.account = Some(account.id);
        options.refs.clear();
        self.restart(wb, c.info.id, options, None);
    }

    fn restart(&self, wb: &Workbench, id: String, options: AgentOptions, prompt: Option<String>) {
        let Some(daemon) = wb.daemon() else { return };
        if self.pending.get_untracked() {
            return;
        }
        let owed = self
            .conversations
            .with_untracked(|all| all.iter().find(|c| c.info.id == id).and_then(Restarted::of));
        self.menu.set(None);
        self.pending.set(true);
        let done = daemon.call::<TerminalInfo>(Call::RestartTerminal {
            terminal: id,
            options: Some(options),
            cols: Some(SCREEN.0),
            rows: Some(SCREEN.1),
            prompt,
        });
        let this = self.clone();
        let workbench = wb.clone();
        let generation = self.generation.get_untracked();
        wb.task(async move {
            let result = done.await;
            if this.generation.get_untracked() != generation {
                return;
            }
            if owed.is_none() || result.is_err() {
                this.pending.set(false);
            }
            match result {
                Ok(info) => {
                    this.choices.update(|all| {
                        all.remove(&info.id);
                    });
                    let id = info.id.clone();
                    this.follow(&workbench, info);
                    if let Some(owed) = owed {
                        this.settle_owed(&workbench, &id, owed, None).await;
                        this.pending.set(false);
                    }
                }
                Err(err) => this
                    .problem
                    .set(Some(format!("Could not switch accounts: {err:#}"))),
            }
        });
    }

    /// The screen of the Claude Code Sandhill just started again in `id`:
    /// once its session began (an entry after `after`) and the screen read
    /// its output (the conversation keeps the last one's screen, which had
    /// read up to `before`; the new one may draw the same picture), and its
    /// first drawing settled. `None` after 30 s.
    async fn new_screen(&self, id: &str, after: u64, before: Option<u64>) -> Option<AgentTerminal> {
        for _ in 0..300 {
            let screen = self.conversations.with_untracked(|all| {
                let c = all.iter().find(|c| c.info.id == id)?;
                let started = c
                    .entries
                    .range(after + 1..)
                    .any(|(_, e)| e.event["kind"] == "session" && e.event["source"] != "afresh");
                let screen = c.screen.clone()?;
                let read = screen
                    .offset()
                    .is_some_and(|at| before.is_none_or(|b| at > b));
                (started && read).then_some(screen)
            });
            if screen.is_some() {
                timer(std::time::Duration::from_millis(800)).await;
                return screen;
            }
            timer(std::time::Duration::from_millis(100)).await;
        }
        None
    }

    /// Starts the Claude Code of `c`, which isn't running, again for a
    /// take-out, without a message: the turns it owes are taken out
    /// first, as at any start (Q1415 B). Its screen, or `None` with the
    /// problem said.
    async fn start_for_take_out(&self, wb: &Workbench, c: &Conversation) -> Option<AgentTerminal> {
        let daemon = wb.daemon()?;
        if !composer::can_resume(&c.info) {
            self.problem.set(Some(
                "Claude Code can't continue this conversation, so nothing was taken out.".into(),
            ));
            return None;
        }
        let id = c.info.id.clone();
        let owed = Restarted::of(c);
        let after = c.entries.keys().next_back().copied().unwrap_or(0);
        let before = c.screen.as_ref().and_then(AgentTerminal::offset);
        let mut options = self.options(Some(c));
        options.refs.clear();
        self.pending.set(true);
        let started = daemon
            .call::<TerminalInfo>(Call::RestartTerminal {
                terminal: id.clone(),
                options: Some(options),
                cols: Some(SCREEN.0),
                rows: Some(SCREEN.1),
                prompt: None,
            })
            .await;
        let screen = match started {
            Ok(info) => {
                self.choices.update(|all| {
                    all.remove(&info.id);
                });
                self.follow(wb, info);
                match owed {
                    Some(owed) => self
                        .settle_owed(wb, &id, owed, None)
                        .await
                        .then(|| self.screen_of(&id))
                        .flatten(),
                    None => self.new_screen(&id, after, before).await,
                }
            }
            Err(err) => {
                self.problem.set(Some(format!("{err:#}")));
                None
            }
        };
        self.pending.set(false);
        screen
    }

    fn screen_of(&self, id: &str) -> Option<AgentTerminal> {
        self.conversations.with_untracked(|all| {
            all.iter()
                .find(|c| c.info.id == id)
                .and_then(|c| c.screen.clone())
        })
    }

    /// After Sandhill started Claude Code again: the turns it owes taken
    /// out by keys before anything else, then `message`, if any, sent.
    /// Whether the message went. If the turns can't be taken out, their
    /// take-outs are given up, with why, and nothing is sent.
    async fn settle_owed(
        &self,
        wb: &Workbench,
        id: &str,
        owed: Restarted,
        message: Option<(String, Vec<Value>)>,
    ) -> bool {
        let Some(daemon) = wb.daemon() else {
            return false;
        };
        let screen = self.new_screen(id, owed.after, owed.before).await;
        let outcome = match &screen {
            Some(screen) => rewind::rewind(screen, owed.owed.back, &owed.owed.message).await,
            None => Err(rewind::Why::NotReady),
        };
        let note = |event: Value| {
            daemon.call_in_order::<Value>(Call::TellTerminal {
                terminal: id.to_string(),
                command: json!({"kind": "chat_note", "event": event}),
            })
        };
        match outcome {
            Ok(()) => match message {
                Some((text, refs)) => self
                    .send_to(wb, &daemon, "claude", id, text, refs)
                    .await
                    .is_ok(),
                None => true,
            },
            Err(rewind::Why::Kept) => {
                self.problem.set(Some(rewind::Why::Kept.words().into()));
                false
            }
            Err(_) => {
                let _ = note(json!({"kind": "returned", "ops": owed.owed.ops})).await;
                let _ = note(json!({"kind": "error", "text": rewind::BROUGHT_BACK,
                    "op": owed.owed.ops.first()}))
                .await;
                false
            }
        }
    }

    fn summarize(&self, wb: &Workbench, c: &Conversation) {
        const REQUEST: &str = "Write a summary of this conversation so it can continue in a new one: the goal, the decisions, the current state, the files involved and the next steps. Reply with only the summary.";
        let Some(daemon) = wb.daemon() else { return };
        if self.summary.get_untracked().is_some()
            || !c.info.running
            || c.active()
            || !c.chart().waiting.is_empty()
            || turned_off(&c.info.kind)
        {
            return;
        }
        let id = c.info.id.clone();
        let kind = c.info.kind.clone();
        let title = c.name();
        let after = c.entries.keys().next_back().copied();
        let options = self.options(Some(c));
        let epoch = self.generation.get_untracked();
        self.menu.set(None);
        self.summary.set(Some(id.clone()));
        let wb = wb.clone();
        wb.clone().task(async move {
            let a = &wb.agents;
            let outcome = async {
                send_existing(&daemon, &kind, id.clone(), REQUEST.into(), Vec::new()).await?;
                for _ in 0..850 {
                    timer(std::time::Duration::from_millis(700)).await;
                    if a.generation.get_untracked() != epoch {
                        return Ok(None);
                    }
                    let c = a
                        .conversations
                        .with_untracked(|all| all.iter().find(|c| c.info.id == id).cloned())
                        .ok_or_else(|| anyhow::anyhow!("The conversation was closed."))?;
                    let mut entries = c
                        .entries
                        .iter()
                        .filter(|(seq, _)| after.is_none_or(|last| **seq > last))
                        .map(|(_, entry)| entry)
                        .peekable();
                    let prompt = entries.find_map(|entry| {
                        (entry.event["kind"] == "prompt" && entry.event["text"] == REQUEST)
                            .then(|| entry.event["turn"].clone())
                    });
                    if let Some(turn) = prompt
                        && c.entries.values().any(|entry| {
                            entry.event["turn"] == turn && entry.event["kind"] == "stop"
                        })
                    {
                        let chat = c.chart();
                        let text = chat
                            .items
                            .iter()
                            .rev()
                            .take_while(|item| !matches!(item, chat::Item::User { .. }))
                            .find_map(|item| match item {
                                chat::Item::Reply { text, .. } if !text.trim().is_empty() => {
                                    Some(text.clone())
                                }
                                _ => None,
                            });
                        return text
                            .map(Some)
                            .ok_or_else(|| anyhow::anyhow!("The agent returned no summary."));
                    }
                    anyhow::ensure!(c.info.running, "The agent ended before it wrote a summary.");
                }
                anyhow::bail!("The summary took too long.")
            }
            .await;
            if a.generation.get_untracked() != epoch {
                return;
            }
            a.summary.set(None);
            match outcome {
                Ok(Some(text)) if a.selected.get_untracked().as_ref() == Some(&id) => {
                    a.select_later(None);
                    a.kind.set(kind);
                    a.new_options.set(options);
                    a.attach_summary(&wb, title, text);
                }
                Ok(_) => {}
                Err(err) => a.problem.set(Some(format!(
                    "Could not summarize the conversation: {err:#}"
                ))),
            }
        });
    }

    fn fork(&self, wb: &Workbench, c: &Conversation) {
        let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
            return;
        };
        if self.pending.get_untracked() || c.active() || turned_off(&c.info.kind) || !wb.trusted() {
            return;
        }
        let mut options = self.options(Some(c));
        general_choices(&mut options);
        options.fork = Some(c.info.id.clone());
        self.menu.set(None);
        self.pending.set(true);
        let done = daemon.call::<TerminalInfo>(Call::StartTerminal {
            kind: c.info.kind.clone(),
            cwd: Some(project.clone()),
            project: Some(project),
            cols: Some(SCREEN.0),
            rows: Some(SCREEN.1),
            options,
            prompt: None,
        });
        let wb = wb.clone();
        let epoch = self.generation.get_untracked();
        let selected = c.info.id.clone();
        wb.clone().task(async move {
            let result = done.await;
            let a = &wb.agents;
            if a.generation.get_untracked() != epoch {
                return;
            }
            a.pending.set(false);
            match result {
                Ok(info) => {
                    let id = info.id.clone();
                    a.follow(&wb, info);
                    if a.selected.get_untracked().as_ref() == Some(&selected) {
                        a.select_later(Some(id));
                    }
                }
                Err(err) => a
                    .problem
                    .set(Some(format!("Could not start a new conversation: {err:#}"))),
            }
        });
    }

    fn toggle_view(&self, wb: &Workbench) {
        let Some(c) = self.current() else { return };
        if self.switching_view.get_untracked() || c.read_only() {
            return;
        }
        let terminal = !self.command_line.get_untracked();
        self.menu.set(None);
        if !drives_chat(&c.info.kind) || !c.info.running || turned_off(&c.info.kind) {
            self.command_line.set(terminal);
            return;
        }
        if c.active() || !c.chart().waiting.is_empty() {
            self.problem.set(Some(
                "Wait for the current turn to finish before switching views.".into(),
            ));
            return;
        }
        let Some(daemon) = wb.daemon() else { return };
        self.switching_view.set(true);
        self.problem.set(None);
        let target = if terminal { "terminal" } else { "chat" };
        let id = c.info.id;
        let done = daemon.call::<Value>(Call::TellTerminal {
            terminal: id.clone(),
            command: json!({"kind":"view", "mode": target}),
        });
        let state = self.clone();
        wb.task(async move {
            let result = done.await;
            if state.selected.get_untracked().as_ref() != Some(&id) {
                return;
            }
            if let Err(err) = result {
                state.switching_view.set(false);
                state
                    .problem
                    .set(Some(format!("Could not switch views: {err:#}")));
            } else {
                timer(std::time::Duration::from_secs(45)).await;
                if state.selected.get_untracked().as_ref() == Some(&id)
                    && state.switching_view.get_untracked()
                {
                    state.switching_view.set(false);
                    state
                        .problem
                        .set(Some("The agent did not finish switching views.".into()));
                }
            }
        });
    }

    /// The running conversations about a file (`names`: its path relative
    /// to the project and in full).
    pub fn running_about(&self, names: &[&str]) -> Vec<AboutFile> {
        self.conversations.with_untracked(|all| {
            all.iter()
                .filter(|c| !c.read_only() && c.info.running && mentions(c, names))
                .map(|c| AboutFile {
                    id: c.info.id.clone(),
                    title: c.name(),
                    agent: kind_of(&c.info.kind)
                        .map_or_else(|| c.info.kind.clone(), |k| k.name.to_string()),
                    working: c.active(),
                })
                .collect()
        })
    }

    pub fn can_switch(&self, kind: &str) -> bool {
        self.current()
            .is_some_and(|c| c.info.kind == kind && !c.active())
            && !turned_off(kind)
    }
}

/// Follows what the new conversation page offers ([`Agents::refresh_start`])
/// from the window's start: the Console's session by its id and language
/// alone, so a new list of the same sessions doesn't read it again.
pub(crate) fn watch_start(wb: &Workbench) {
    let window = wb.clone();
    let session = computed(move || window.bottom.console.current_session());
    let wb = wb.clone();
    effect(move || wb.agents.refresh_start(&wb, session.get()));
}

async fn send_existing(
    daemon: &crate::daemon::Daemon,
    kind: &str,
    terminal: String,
    text: String,
    refs: Vec<Value>,
) -> anyhow::Result<()> {
    if kind == "claude" {
        // Claude's prompt hook takes the chips before the paste is sent.
        let _: Value = daemon
            .call_in_order(Call::TellTerminal {
                terminal: terminal.clone(),
                command: json!({"kind":"set", "refs":refs}),
            })
            .await?;
        let text = text.replace('\x1b', "").replace('\n', "\r");
        let _: Value = daemon
            .call_in_order(Call::TerminalInput {
                terminal: terminal.clone(),
                data: format!("\x1b[200~{text}\x1b[201~"),
            })
            .await?;
        crate::daemon::runtime()
            .spawn(async { tokio::time::sleep(std::time::Duration::from_millis(60)).await })
            .await?;
        let _: Value = daemon
            .call_in_order(Call::TerminalInput {
                terminal,
                data: "\r".into(),
            })
            .await?;
    } else {
        let _: Value = daemon
            .call_in_order(Call::TellTerminal {
                terminal,
                command: json!({"kind":"say", "text":text, "refs":refs}),
            })
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{TerminalEvent, begins_turn, turn_shows};
    use serde_json::{Value, json};

    /// Send waits for the turn of the message just sent, and for nothing
    /// that says it has shown or never will.
    #[test]
    fn a_messages_turn_shows_when_the_agent_works_asks_or_fails() {
        let state = |state: &str| TerminalEvent {
            agent: Some(json!({"state": state})),
            ..Default::default()
        };
        let entry = |event: Value| {
            let entry = json!({"terminal": "one", "chat": {"seq": 3, "event": event}});
            serde_json::from_value::<TerminalEvent>(entry).unwrap()
        };
        assert!(turn_shows(&state("busy")) && turn_shows(&state("waiting")));
        assert!(turn_shows(&entry(json!({"kind": "prompt", "text": "Go"}))));
        assert!(turn_shows(&entry(json!({"kind": "error", "text": "No"}))));
        // The end of the turn before, and what tells of no turn.
        assert!(!turn_shows(&state("idle")));
        assert!(!turn_shows(&entry(json!({"kind": "stop"}))));
        assert!(!turn_shows(&TerminalEvent {
            agent: Some(json!({"status": {"context": 12}})),
            ..Default::default()
        }));

        assert!(begins_turn("claude", "What is TP53?"));
        assert!(!begins_turn("claude", "/compact keep the genes"));
        assert!(begins_turn("codex", "/compact"));
    }
}
