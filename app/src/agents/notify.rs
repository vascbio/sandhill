//! A macOS notification when an agent waits for you, or when a turn that
//! ran a minute or more ends, while you can't see its conversation
//! (`docs/design/agent-notifications-plan.md`; Juanjose, 2026-12-13,
//! Q1305–Q1307). Settings → General's switch turns them off.
//!
//! Each project window already follows its conversations
//! (`Agents::event`). A moment after one changes, [`decide`] compares it
//! with what the window knew and says what to show or take off: one
//! function over plain values, tested without a window. A wait notifies
//! only at the moment it begins, and a turn's end only when this run saw
//! the turn going, so the history replayed when a project opens never
//! notifies. A click brings the project, the AI tab and the conversation
//! to the front.
//!
//! Nothing is posted, and macOS is never asked, while the check aid drives
//! the app or a test asked for the recorder ([`record_instead`]): what would
//! have shown is kept instead, for `agent notices` and the tests.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use nsh_core::notifications::Notification;
use nsh_core::prelude::*;

use super::chat::{TurnState, WorkState};
use crate::layout::RightTab;
use crate::workbench::Workbench;

/// A turn notifies when it ran at least this long (Q1305).
pub const LONG_TURN_MS: i64 = 60_000;
/// How long a turn that ended without saying how waits before it is told:
/// Codex says a moment after it goes idle, and Claude Code's stopped turn
/// never says.
pub const GRACE_MS: i64 = 4_000;
/// This Mac's and a server's clocks differ a little.
const SLACK_MS: i64 = 10_000;
/// Changes are gathered for this long before they are read: an agent's
/// reply comes in many small pieces.
const GATHER: Duration = Duration::from_millis(400);

/// One conversation, as the notifications read it.
#[derive(Debug, Clone, PartialEq)]
pub struct Glance {
    /// The conversation's id (its terminal's).
    pub id: String,
    pub name: String,
    /// "Codex".
    pub agent: String,
    /// What it asks and waits for, while its agent runs.
    pub asks: Vec<Asked>,
    /// Its latest turn.
    pub turn: Option<TurnState>,
}

/// A request waiting for an answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub id: String,
    /// History's words: "Asks to run a command".
    pub words: String,
    /// When the agent asked (the daemon's clock).
    pub at_ms: Option<i64>,
}

/// What to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Show {
        id: String,
        /// The conversation a click opens.
        conversation: String,
        title: String,
        body: String,
    },
    /// Take it off Notification Centre: its question was answered.
    Close(String),
}

/// Where a moment of [`decide`] happens.
#[derive(Debug, Clone)]
pub struct Moment<'a> {
    /// When the window began following its conversations (this Mac's
    /// clock): what happened before isn't news.
    pub since_ms: i64,
    pub now_ms: i64,
    /// The start of every id, `agent:{device}:`.
    pub prefix: &'a str,
    /// The project, and its device when it isn't This Mac, under the words.
    pub place: &'a str,
}

/// What was decided so far, in one project window.
#[derive(Debug, Clone, Default)]
pub struct Memory {
    /// Asks decided, and whether their notification still shows.
    asks: HashMap<String, bool>,
    /// Turns seen going in this run.
    going: HashSet<String>,
    /// Turns whose end was decided.
    ended: HashSet<String>,
    /// Turns that ended without saying how, and since when.
    unsaid: HashMap<String, i64>,
}

/// What to show and take off now that `glances` are as they are, and when
/// to look again (a turn waiting to say how it ended). `seen` tells
/// whether a conversation is on screen.
pub fn decide(
    memory: &mut Memory,
    glances: &[Glance],
    seen: &dyn Fn(&str) -> bool,
    m: &Moment,
) -> (Vec<Act>, Option<i64>) {
    let mut acts = Vec::new();
    let mut wake: Option<i64> = None;
    for g in glances {
        let base = format!("{}{}:", m.prefix, g.id);
        // Answered, or no longer asked: its notification goes.
        let waiting: HashSet<String> = g
            .asks
            .iter()
            .map(|ask| format!("{base}ask:{}", ask.id))
            .collect();
        let mut gone: Vec<String> = memory
            .asks
            .iter()
            .filter(|(id, shows)| **shows && id.starts_with(&base) && !waiting.contains(*id))
            .map(|(id, _)| id.clone())
            .collect();
        gone.sort();
        for id in gone {
            memory.asks.insert(id.clone(), false);
            acts.push(Act::Close(id));
        }
        for ask in &g.asks {
            let id = format!("{base}ask:{}", ask.id);
            if memory.asks.contains_key(&id) {
                continue;
            }
            let fresh = ask.at_ms.is_some_and(|at| at >= m.since_ms - SLACK_MS);
            let show = fresh && !seen(&g.id);
            memory.asks.insert(id.clone(), show);
            if show {
                acts.push(Act::Show {
                    id,
                    conversation: g.id.clone(),
                    title: g.name.clone(),
                    body: body(
                        &super::history::asks_sentence(&g.agent, &ask.words),
                        m.place,
                    ),
                });
            }
        }
        let Some(turn) = &g.turn else {
            continue;
        };
        let id = format!("{base}turn:{}", turn.turn);
        if !turn.state.ended() {
            memory.unsaid.remove(&id);
            memory.going.insert(id);
            continue;
        }
        if memory.ended.contains(&id) {
            continue;
        }
        // Never seen going: history read back, not news.
        if !memory.going.contains(&id) {
            memory.ended.insert(id);
            continue;
        }
        if !turn.said {
            let from = *memory.unsaid.entry(id.clone()).or_insert(m.now_ms);
            if m.now_ms - from < GRACE_MS {
                let at = from + GRACE_MS;
                wake = Some(wake.map_or(at, |w| w.min(at)));
                continue;
            }
        }
        memory.unsaid.remove(&id);
        memory.going.remove(&id);
        memory.ended.insert(id.clone());
        let (Some(start), Some(end)) = (turn.start_ms, turn.end_ms) else {
            continue;
        };
        let took = end - start;
        if took < LONG_TURN_MS || end < m.since_ms - SLACK_MS || seen(&g.id) {
            continue;
        }
        acts.push(Act::Show {
            id,
            conversation: g.id.clone(),
            title: g.name.clone(),
            body: body(&ended_words(&g.agent, turn.state, took), m.place),
        });
    }
    (acts, wake)
}

/// How a turn ended, as its line says it: "Codex worked for 3m 12s",
/// "Stopped after 1m 40s", "Failed after 2m 05s".
pub fn ended_words(agent: &str, state: WorkState, took_ms: i64) -> String {
    let took = crate::units::duration(took_ms);
    match state {
        WorkState::Stopped => format!("Stopped after {took}"),
        WorkState::Failed => format!("Failed after {took}"),
        _ => format!("{agent} worked for {took}"),
    }
}

/// The words, then the project on a line of its own: nsh's notifications
/// have no subtitle.
fn body(words: &str, place: &str) -> String {
    if place.is_empty() {
        words.to_owned()
    } else {
        format!("{words}\n{place}")
    }
}

/// The project's name, and its device's when it isn't This Mac: "pbmc3k",
/// "atac-lncap on lab-server".
pub fn place(project: &str, host: &str) -> String {
    if host == sandhill_link::LOCAL || project.is_empty() {
        project.to_owned()
    } else {
        format!("{project} on {}", crate::welcome::host_label(host))
    }
}

/// One project window's notifications: what it decided, and the
/// conversations that changed since it last looked.
#[derive(Clone, Default)]
pub struct Follow(Rc<Inner>);

#[derive(Default)]
struct Inner {
    memory: RefCell<Memory>,
    since_ms: Cell<Option<i64>>,
    changed: RefCell<HashSet<String>>,
    looking: Cell<bool>,
}

impl PartialEq for Follow {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Follow {
    /// The window began following its conversations; later reconnections
    /// keep the first time.
    pub fn begin(&self) {
        if self.0.since_ms.get().is_none() {
            self.0.since_ms.set(Some(crate::workbench::now_ms()));
        }
        listen();
    }

    /// Looks at `wb`'s changed conversations after `after`, once.
    fn look_after(&self, wb: &Workbench, after: Duration) {
        if self.0.looking.replace(true) {
            return;
        }
        let this = self.clone();
        let window = wb.clone();
        wb.task(async move {
            timer(after).await;
            this.0.looking.set(false);
            this.look(&window);
        });
    }

    fn look(&self, wb: &Workbench) {
        let ids: Vec<String> = self.0.changed.borrow_mut().drain().collect();
        if ids.is_empty() {
            return;
        }
        let mut glances = wb.agents.glances(&ids);
        if let Some((conversation, ask)) = crate::quick::guided::ai_work::notification(wb)
            && let Some(glance) = glances.iter_mut().find(|glance| glance.id == conversation)
        {
            glance.asks.push(ask);
        }
        let now = crate::workbench::now_ms();
        let prefix = prefix(&wb.host);
        let project = wb
            .project
            .with_untracked(|p| p.as_ref().map(|p| p.name.clone()))
            .unwrap_or_default();
        let place = place(&project, &wb.host);
        let moment = Moment {
            since_ms: self.0.since_ms.get().unwrap_or(now),
            now_ms: now,
            prefix: &prefix,
            place: &place,
        };
        let (acts, wake) = decide(
            &mut self.0.memory.borrow_mut(),
            &glances,
            &|conversation| seen(wb, conversation),
            &moment,
        );
        // The switch is read only when there is something to show.
        let on = !acts.iter().any(|a| matches!(a, Act::Show { .. }))
            || crate::settings::general().agent_notifications;
        for act in acts {
            if on || matches!(act, Act::Close(_)) {
                post(act);
            }
        }
        if let Some(at) = wake {
            self.0.changed.borrow_mut().extend(ids);
            let wait = Duration::from_millis(at.saturating_sub(now).max(0) as u64);
            self.look_after(wb, wait.max(GATHER));
        }
    }
}

fn prefix(host: &str) -> String {
    format!("agent:{host}:")
}

/// A conversation of `wb` changed (its messages, its agent's state, or the
/// agent ended): it is looked at in a moment.
pub fn changed(wb: &Workbench, event: &sandhill_proto::TerminalEvent) {
    if event.chat.is_none() && event.agent.is_none() && event.exit.is_none() {
        return;
    }
    let follow = &wb.agents.notify;
    follow.0.changed.borrow_mut().insert(event.terminal.clone());
    follow.look_after(wb, GATHER);
}

pub(crate) fn guide_changed(wb: &Workbench, conversation: &str) {
    let follow = &wb.agents.notify;
    follow
        .0
        .changed
        .borrow_mut()
        .insert(conversation.to_owned());
    follow.look_after(wb, GATHER);
}

/// Whether `conversation` is on screen: the main window in front and not
/// minimised, its project in front, the AI tab showing and that
/// conversation open (Q1306).
fn seen(wb: &Workbench, conversation: &str) -> bool {
    untracked(|| {
        let window = wb
            .window
            .borrow()
            .as_ref()
            .and_then(|w| w.state())
            .is_none_or(|s| s.focused && !s.minimized);
        let project = crate::shell::Shell::current_shell().is_none_or(|shell| {
            shell
                .id_of(wb)
                .is_none_or(|id| shell.current.get_untracked() == Some(id))
        });
        window && project && wb.layout.showing(RightTab::Ai) && wb.agents.shows(conversation)
    })
}

/// Record instead of posting (the tests), for the whole process.
static RECORDING: AtomicBool = AtomicBool::new(false);
/// What would have been posted while recording.
static RECORDED: Mutex<Vec<Act>> = Mutex::new(Vec::new());
/// macOS was asked (or, recording, would have been) in this run.
static ASKED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// The app listens to the notifications pressed.
    static LISTENING: Cell<bool> = const { Cell::new(false) };
    /// Shown in this run, so the same news shows once.
    static SHOWN: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Records what would be posted instead of posting it, and never asks
/// macOS: for tests, which must not show notifications on the Mac.
pub fn record_instead() {
    RECORDING.store(true, Ordering::SeqCst);
}

fn recording() -> bool {
    RECORDING.load(Ordering::SeqCst) || crate::checks::folder().is_some()
}

/// What was recorded instead of posted, oldest first.
pub fn recorded() -> Vec<Act> {
    RECORDED.lock().map(|r| r.clone()).unwrap_or_default()
}

/// Whether macOS was asked (recording: would have been) in this run.
pub fn asked() -> bool {
    ASKED.load(Ordering::SeqCst)
}

fn post(act: Act) {
    if recording() {
        if let Ok(mut all) = RECORDED.lock() {
            all.push(act);
        }
        return;
    }
    match act {
        Act::Show {
            id, title, body, ..
        } => {
            if SHOWN.with(|s| s.borrow_mut().insert(id.clone())) {
                drop(show_notification(Notification::new(id, title, body)));
            }
        }
        Act::Close(id) => close_notification(id),
    }
}

/// Asks macOS once whether Sandhill may show notifications: the first time
/// a message is sent to an agent, not at launch, and not while the switch
/// is off. macOS shows its question only once; a "no" is never asked again.
pub fn ask_once() {
    if ASKED.load(Ordering::SeqCst) || !crate::settings::general().agent_notifications {
        return;
    }
    ASKED.store(true, Ordering::SeqCst);
    if !recording() {
        drop(request_notification_permission());
    }
}

/// Listens to the notifications pressed, once for the app. Listening
/// shows nothing and asks nothing, so it goes on while recording: a test
/// presses as macOS reports a press.
fn listen() {
    if LISTENING.with(|l| l.replace(true)) {
        return;
    }
    crate::tasks::lasting(async {
        loop {
            let id = next_notification_press().await;
            pressed(&id);
        }
    });
}

/// A notification was pressed: its project comes to the front, with the AI
/// tab and its conversation (the read counting's notifications are not
/// ours). Whether it was one of ours.
pub fn pressed(id: &str) -> bool {
    if !id.starts_with("agent:") {
        return false;
    }
    let Some(shell) = crate::shell::Shell::current_shell() else {
        return false;
    };
    for (project, wb) in shell.projects() {
        if open_from(&wb, id) {
            shell.show(project);
            crate::shell::focus_main();
            return true;
        }
    }
    false
}

/// Opens the AI tab and the conversation notification `id` is about, when
/// it is one of `wb`'s. Whether it was.
pub fn open_from(wb: &Workbench, id: &str) -> bool {
    let Some(rest) = id.strip_prefix(&prefix(&wb.host)) else {
        return false;
    };
    let Some(conversation) = wb.agents.conversation_in(rest) else {
        return false;
    };
    wb.layout.open(RightTab::Ai);
    wb.agents.open_conversation(&conversation);
    true
}

#[cfg(test)]
mod tests;
