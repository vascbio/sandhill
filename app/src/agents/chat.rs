//! An agent's conversation as the AI pane shows it, from the entries the
//! daemon keeps of what the agent's hooks report: the user's messages, the
//! parts of each reply, each step with its result, and what the agent asks
//! the user. The same rules as the Tauri app's `app/src/model/chat.ts`.

use std::collections::HashMap;

use serde_json::Value;

pub(crate) mod step_details;
pub(crate) mod story;
use step_details::{base_name, language_name, s, step_view};

/// One entry of the conversation: `{seq, event}`.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub seq: u64,
    pub event: Value,
}

/// A request waiting for the user, or answered. `answer` is `None` while
/// it waits, `Some(Value::Null)` when the agent stopped waiting.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub id: String,
    pub tool: String,
    pub input: Value,
    pub answer: Option<Value>,
    pub remember: Vec<String>,
    /// For how long it can be allowed (`chat`, `project`); both when `None`.
    pub scopes: Option<Vec<String>>,
    /// When the agent asked (the daemon's clock).
    pub at_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepStatus {
    Run,
    Wait,
    Done,
    Fail,
    Deny,
    Cancel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub id: String,
    pub tool: String,
    pub input: Value,
    pub output: Option<Value>,
    pub error: Option<String>,
    pub ms: Option<u64>,
    pub status: StepStatus,
    pub ask: Option<Ask>,
    /// When the step started and ended (the daemon's `at_ms`), for how
    /// long it took when the agent doesn't say.
    pub at_ms: Option<i64>,
    pub done_ms: Option<i64>,
}

impl Step {
    /// How long it took (the agent's own count, else its start to its
    /// end), in milliseconds.
    pub fn took_ms(&self) -> Option<i64> {
        self.ms
            .map(|ms| ms as i64)
            .or_else(|| self.at_ms.zip(self.done_ms).map(|(a, b)| (b - a).max(0)))
    }
}

/// Where a turn stands (Juanjose, 2026-11-26; `docs/design/look-refresh-plan.md`,
/// idea A): its steps fold away once it ends, saying how.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkState {
    Working,
    /// Waiting for the user's answer: it never folds.
    Waiting,
    Done,
    Stopped,
    Failed,
}

impl WorkState {
    pub fn ended(self) -> bool {
        matches!(self, Self::Done | Self::Stopped | Self::Failed)
    }
}

/// What a turn's work holds, in order: its steps, and what the agent said
/// between them (its last words, after the last step, stay outside).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum WorkPart {
    Step { key: String, step: Step },
    Reply { key: String, text: String },
}

/// Steps are most of a chat, so they aren't boxed.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    User {
        key: String,
        text: String,
        place: Value,
    },
    Reply {
        key: String,
        text: String,
    },
    Step {
        key: String,
        step: Step,
    },
    /// A request with no step to show it on.
    Ask {
        key: String,
        ask: Ask,
    },
    Footer {
        key: String,
        at_ms: Option<i64>,
        ms: Option<i64>,
        text: String,
        /// What the agent suggests asking next; only on the latest turn.
        next: Vec<String>,
    },
    Note {
        key: String,
        text: String,
    },
    Account {
        key: String,
        name: String,
    },
    /// Something went wrong: a turn couldn't start, or failed.
    Error {
        key: String,
        text: String,
        /// The message of the turn it ended, while that turn is the
        /// latest: Try again puts it back in the box (Juanjose, 2026-12-13,
        /// Q1301).
        retry: Option<String>,
        /// It ended a turn (else the conversation's own, "Codex couldn't
        /// compact", told in its own words).
        turn: bool,
    },
    Thinking {
        key: String,
    },
    /// A turn's work: "Working for …" over its steps, then "Worked for …"
    /// (or "Stopped after …", "Failed after …"), folded.
    Work {
        key: String,
        turn: String,
        parts: Vec<WorkPart>,
        state: WorkState,
        start_ms: Option<i64>,
        end_ms: Option<i64>,
        /// While it waits for the user: since when ("Waiting for you ·
        /// 7m 05s"; Juanjose, 2026-12-13, Q1299).
        waiting_ms: Option<i64>,
    },
    /// What a finished turn made: its plots as small pictures and each
    /// file it changed, with Review.
    Made {
        key: String,
        plots: Vec<story::MadePlot>,
        files: Vec<story::MadeFile>,
    },
    /// A section the agent suggested for the project notes, from the
    /// `notes_suggest` step `step`'s own call, tidied: a card with Dismiss
    /// and Add to Notes (`docs/design/rho-ideas-plan.md`, Q1438).
    Notes {
        key: String,
        step: String,
        section: sandhill_proto::NotesSection,
    },
    /// Where turns were taken out: what went, and the files put back.
    TakenOut {
        key: String,
        text: String,
    },
    /// Under the latest turn when it was stopped: Edit and Resend and
    /// Remove (Juanjose, 2026-12-16, E1 B;
    /// `docs/design/agent-stop-edit-plan.md`).
    TakeOut {
        key: String,
        turn: String,
    },
}

/// A turn the user's message began, for taking it out
/// (`docs/design/agent-stop-edit-plan.md`): its message and chips, how it
/// stands, and the files its finished steps changed.
#[derive(Debug, Clone, PartialEq)]
pub struct TurnSummary {
    pub id: String,
    pub text: String,
    /// The message's chips as the box had them (`place.chips`; older
    /// messages kept only their names).
    pub chips: Vec<Value>,
    pub state: WorkState,
    /// The agent said it was stopped (Codex's "interrupted", a step cut
    /// short): only then does Edit and Resend show under it.
    pub stop_said: bool,
    /// Without the cells it deleted ([`story::MadeFile::to_put_back`]).
    pub files: Vec<story::MadeFile>,
    /// The files a version kept from the conversation it was made from,
    /// changed by that conversation's turns from the message the version
    /// changed on and not put back then: on its first message of its own
    /// (`super::versions`). Its files followed those changes.
    pub carried: Vec<story::MadeFile>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chat {
    pub items: Vec<Item>,
    /// Requests waiting for the user, oldest first.
    pub waiting: Vec<Ask>,
    /// The first message, as a title.
    pub title: Option<String>,
    /// How the latest turn stands, for the notifications (`notify`).
    pub last_turn: Option<TurnState>,
    /// The turns with a message of the user's, in order.
    pub turns: Vec<TurnSummary>,
}

/// A turn's state, with or without steps to show it on.
#[derive(Debug, Clone, PartialEq)]
pub struct TurnState {
    pub turn: String,
    pub state: WorkState,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    /// The agent said how it ended (its stop entry, or an error), rather
    /// than only going idle: Codex is idle a moment before it says.
    pub said: bool,
}

fn str_of<'a>(event: &'a Value, key: &str) -> Option<&'a str> {
    event[key].as_str()
}

struct Turn {
    id: String,
    prompt: Option<Value>,
    events: Vec<Entry>,
    stop: Option<Value>,
}

enum Part {
    Turn(usize),
    Loose(Entry),
}

/// The chat from the conversation's entries. `working` is whether the
/// agent says it is busy: a turn the agent was stopped in has no `stop`.
pub fn build(entries: &[Entry], working: bool) -> Chat {
    let mut answers: HashMap<String, Value> = HashMap::new();
    // Turns taken out (Codex's Undo last exchange, Edit and Resend,
    // Remove, Edit): their entries go. A revert names every turn it took
    // out (`turns`), or only its own (`turn`).
    let mut undone: Vec<&str> = Vec::new();
    // What was put back after each take-out, by its `op`.
    let mut put_back: HashMap<&str, &Value> = HashMap::new();
    // Take-outs given up: Claude Code started again with their turns back
    // and couldn't be made to take them out again (`rewind`).
    let returned: Vec<&str> = entries
        .iter()
        .filter(|e| str_of(&e.event, "kind") == Some("returned"))
        .flat_map(|e| e.event["ops"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    let given_up = |event: &Value| str_of(event, "op").is_some_and(|op| returned.contains(&op));
    for entry in entries {
        match str_of(&entry.event, "kind") {
            Some("answered") => {
                if let Some(id) = str_of(&entry.event, "id") {
                    answers.insert(id.to_string(), entry.event["answer"].clone());
                }
            }
            Some("revert") if given_up(&entry.event) => {}
            Some("revert") => match entry.event["turns"].as_array() {
                Some(turns) => undone.extend(turns.iter().filter_map(Value::as_str)),
                None => undone.extend(str_of(&entry.event, "turn")),
            },
            Some("put_back") => {
                if let Some(op) = str_of(&entry.event, "op") {
                    put_back.insert(op, &entry.event);
                }
            }
            _ => {}
        }
    }
    // What each version carried when it was made, by when it was noted:
    // the last noted before a message goes with it (a version made from
    // a version's first message has its source's note copied too).
    let mut carried: Vec<(i64, Vec<story::MadeFile>)> = entries
        .iter()
        .filter(|e| str_of(&e.event, "kind") == Some("put_back"))
        .filter(|e| e.event.get("carried").is_some())
        .map(|e| {
            (
                e.event["at_ms"].as_i64().unwrap_or_default(),
                story::files_of(&e.event["carried"]),
            )
        })
        .collect();
    carried.sort_by_key(|(at, _)| *at);
    let mut next_carried = 0;
    // Turns in the order they started, with the notes between them.
    let mut order: Vec<Part> = Vec::new();
    let mut turns: Vec<Turn> = Vec::new();
    let mut by_id: HashMap<String, usize> = HashMap::new();
    for entry in entries {
        let event = &entry.event;
        let kind = str_of(event, "kind").unwrap_or_default();
        if kind == "answered" {
            continue;
        }
        if kind == "revert" {
            if !given_up(event) {
                order.push(Part::Loose(entry.clone()));
            }
            continue;
        }
        let Some(turn_id) = str_of(event, "turn") else {
            if matches!(kind, "session" | "error" | "account") {
                order.push(Part::Loose(entry.clone()));
            }
            continue;
        };
        if undone.contains(&turn_id) {
            continue;
        }
        let ix = *by_id.entry(turn_id.to_string()).or_insert_with(|| {
            turns.push(Turn {
                id: turn_id.to_string(),
                prompt: None,
                events: Vec::new(),
                stop: None,
            });
            order.push(Part::Turn(turns.len() - 1));
            turns.len() - 1
        });
        let turn = &mut turns[ix];
        match kind {
            "prompt" => turn.prompt = Some(event.clone()),
            "stop" => turn.stop = Some(event.clone()),
            _ => turn.events.push(entry.clone()),
        }
    }

    let mut chat = Chat::default();
    let last_turn = turns.len().checked_sub(1);
    for part in order {
        let ix = match part {
            Part::Loose(entry) => {
                if str_of(&entry.event, "kind") == Some("error") {
                    chat.items.push(Item::Error {
                        key: format!("e{}", entry.seq),
                        text: str_of(&entry.event, "text").unwrap_or_default().into(),
                        retry: None,
                        turn: false,
                    });
                } else if str_of(&entry.event, "kind") == Some("account") {
                    chat.items.push(Item::Account {
                        key: format!("account{}", entry.seq),
                        name: str_of(&entry.event, "name").unwrap_or("account").into(),
                    });
                } else if str_of(&entry.event, "kind") == Some("revert") {
                    let back = str_of(&entry.event, "op").and_then(|op| put_back.get(op).copied());
                    chat.items.push(Item::TakenOut {
                        key: format!("n{}", entry.seq),
                        text: revert_note(&entry.event, back),
                    });
                } else if let Some(text) = session_note(&entry.event) {
                    // Once for a run with nothing between: a turn taken
                    // out between two starts of Claude Code leaves none.
                    let again = matches!(chat.items.last(),
                        Some(Item::Note { text: last, .. }) if last == text);
                    if !again {
                        chat.items.push(Item::Note {
                            key: format!("n{}", entry.seq),
                            text: text.into(),
                        });
                    }
                }
                continue;
            }
            Part::Turn(ix) => ix,
        };
        let turn = &turns[ix];
        // A turn has ended when the agent said so, another began, or the
        // agent is idle.
        let ended = turn.stop.is_some() || Some(ix) != last_turn || !working;
        if let Some(text) = turn.prompt.as_ref().and_then(|p| str_of(p, "text")) {
            chat.items.push(Item::User {
                key: format!("u{}", turn.id),
                text: text.into(),
                place: turn
                    .prompt
                    .as_ref()
                    .map_or(Value::Null, |p| p["place"].clone()),
            });
            if chat.title.is_none() {
                chat.title = Some(title_of(text));
            }
        }
        // Where each step and reply sits in `chat.items`.
        let mut steps: Vec<(String, usize)> = Vec::new();
        // (reply id, where, its pieces by seq)
        type Replies = Vec<(String, usize, Vec<(u64, String)>)>;
        let mut replies: Replies = Vec::new();
        // Hooks run side by side: put things in the order they happened.
        let mut events = turn.events.clone();
        events.sort_by_key(|e| (e.event["at_ms"].as_i64().unwrap_or(0), e.seq));
        let mut waiting_here = false;
        // When it began waiting for the user: its first unanswered request.
        let mut waiting_from: Option<i64> = None;
        let mut failed = false;
        let mut last_ms = None;
        // Where this turn's items start (after its message).
        let first = chat.items.len();
        for Entry { seq, event } in events {
            let kind = str_of(&event, "kind").unwrap_or_default();
            if let Some(at) = event["at_ms"].as_i64() {
                last_ms = Some(at);
            }
            match kind {
                "step" => {
                    let id = str_of(&event, "id").map_or(format!("s{seq}"), str::to_string);
                    // A repeated step ID updates the existing row.
                    if let Some(&(_, at)) = steps.iter().find(|(s, _)| *s == id)
                        && let Item::Step { step, .. } = &mut chat.items[at]
                    {
                        step.input = object_or_empty(&event["input"]);
                        continue;
                    }
                    steps.push((id.clone(), chat.items.len()));
                    chat.items.push(Item::Step {
                        key: format!("s{id}"),
                        step: Step {
                            id,
                            tool: str_of(&event, "tool").unwrap_or_default().into(),
                            input: object_or_empty(&event["input"]),
                            output: None,
                            error: None,
                            ms: None,
                            status: StepStatus::Run,
                            ask: None,
                            at_ms: event["at_ms"].as_i64(),
                            done_ms: None,
                        },
                    });
                }
                "step_done" | "step_failed" => {
                    let id = str_of(&event, "id").map_or(format!("s{seq}"), str::to_string);
                    let at = match steps.iter().find(|(s, _)| *s == id) {
                        Some((_, at)) => *at,
                        None => {
                            steps.push((id.clone(), chat.items.len()));
                            chat.items.push(Item::Step {
                                key: format!("s{id}"),
                                step: Step {
                                    id,
                                    tool: str_of(&event, "tool").unwrap_or_default().into(),
                                    input: Value::Object(Default::default()),
                                    output: None,
                                    error: None,
                                    ms: None,
                                    status: StepStatus::Run,
                                    ask: None,
                                    at_ms: None,
                                    done_ms: None,
                                },
                            });
                            chat.items.len() - 1
                        }
                    };
                    if let Item::Step { step, .. } = &mut chat.items[at] {
                        if kind == "step_done" {
                            step.output = Some(event["output"].clone());
                        } else {
                            let text = error_text(&event["error"]);
                            step.error = Some(if !text.is_empty() {
                                text
                            } else if event["interrupted"].as_bool() == Some(true) {
                                "Stopped".into()
                            } else {
                                "Failed".into()
                            });
                        }
                        step.ms = event["ms"].as_u64();
                        step.done_ms = event["at_ms"].as_i64();
                    }
                }
                "ask" => {
                    let id = str_of(&event, "id").map_or(format!("a{seq}"), str::to_string);
                    let ask = Ask {
                        answer: answers.get(&id).cloned(),
                        id,
                        tool: str_of(&event, "tool").unwrap_or_default().into(),
                        input: object_or_empty(&event["input"]),
                        remember: strings(&event["remember"]).unwrap_or_default(),
                        scopes: strings(&event["scopes"]),
                        at_ms: event["at_ms"].as_i64(),
                    };
                    if ask.answer.is_none() && !ended {
                        chat.waiting.push(ask.clone());
                        waiting_here = true;
                        if let Some(at) = event["at_ms"].as_i64() {
                            waiting_from = Some(waiting_from.map_or(at, |from| from.min(at)));
                        }
                    }
                    match asked_step(&chat.items, &steps, &ask, str_of(&event, "step")) {
                        Some(at) => {
                            if let Item::Step { step, .. } = &mut chat.items[at] {
                                step.ask = Some(ask);
                            }
                        }
                        None => chat.items.push(Item::Ask {
                            key: format!("a{}", ask.id),
                            ask,
                        }),
                    }
                }
                "error" => {
                    failed = true;
                    chat.items.push(Item::Error {
                        key: format!("e{seq}"),
                        text: str_of(&event, "text").unwrap_or_default().into(),
                        retry: turn
                            .prompt
                            .as_ref()
                            .and_then(|p| str_of(p, "text"))
                            .map(str::to_string),
                        turn: true,
                    })
                }
                "text" => {
                    let id = str_of(&event, "message").map_or(format!("m{seq}"), str::to_string);
                    let at = match replies.iter().position(|(r, _, _)| *r == id) {
                        Some(at) => at,
                        None => {
                            replies.push((id.clone(), chat.items.len(), Vec::new()));
                            chat.items.push(Item::Reply {
                                key: format!("r{id}"),
                                text: String::new(),
                            });
                            replies.len() - 1
                        }
                    };
                    let (_, item, parts) = &mut replies[at];
                    let index = event["index"].as_u64().unwrap_or(parts.len() as u64);
                    let text = str_of(&event, "text").unwrap_or_default().to_string();
                    match parts.iter_mut().find(|(i, _)| *i == index) {
                        Some(part) => part.1 = text,
                        None => parts.push((index, text)),
                    }
                    parts.sort_by_key(|(i, _)| *i);
                    let joined: String = parts.iter().map(|(_, t)| t.as_str()).collect();
                    if let Item::Reply { text, .. } = &mut chat.items[*item] {
                        *text = joined;
                    }
                }
                _ => {}
            }
        }
        // The agent's suggestions for what to ask next, hidden at the end of
        // its reply (Juanjose, 2026-11-16): taken out of the text, kept for the
        // footer.
        let mut next = Vec::new();
        for (_, at, _) in &replies {
            if let Item::Reply { text, .. } = &mut chat.items[*at] {
                let (kept, found) = split_next(text);
                if !found.is_empty() {
                    next = found;
                }
                if kept.len() != text.len() {
                    *text = kept.to_string();
                }
            }
        }
        for (_, at) in &steps {
            if let Item::Step { step, .. } = &mut chat.items[*at] {
                step.status = step_status(step, ended);
            }
        }
        let start = turn.prompt.as_ref().and_then(|p| p["at_ms"].as_i64());
        let end = turn
            .stop
            .as_ref()
            .and_then(|s| s["at_ms"].as_i64())
            .or(if ended { last_ms } else { None });
        let status = turn.stop.as_ref().and_then(|s| str_of(s, "status"));
        let state = if !ended {
            if waiting_here {
                WorkState::Waiting
            } else {
                WorkState::Working
            }
        } else if failed || status == Some("failed") {
            WorkState::Failed
        } else if status == Some("interrupted")
            || turn.stop.is_none()
            || chat.items[first..].iter().any(|item| {
                matches!(item, Item::Step { step, .. }
                    if step.status == StepStatus::Cancel || step.error.as_deref() == Some("Stopped"))
            })
        {
            // Stopped by the user: Codex says so, Claude Code's turn ends
            // without its Stop, and a step cut short says so.
            WorkState::Stopped
        } else {
            WorkState::Done
        };
        let footer_text = ended.then(|| {
            replies
                .iter()
                .filter_map(|(_, at, _)| match &chat.items[*at] {
                    Item::Reply { text, .. } if !text.trim().is_empty() => {
                        Some(text.trim().to_string())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n\n")
        });
        let waiting = (state == WorkState::Waiting)
            .then_some(waiting_from)
            .flatten();
        // Said to have ended badly: an error, or the agent's own "stopped" or
        // "failed". A turn with no steps keeps its line only then, not while
        // its end is merely not here yet (the agent goes idle a moment
        // before its "completed" arrives).
        let said = failed || matches!(status, Some("interrupted" | "failed"));
        // Said to have been stopped: Codex's "interrupted", or a step cut
        // short. A turn whose end is only not here yet offers no Edit and
        // Resend (the agent goes idle a moment before it says).
        let stop_said = state == WorkState::Stopped
            && (status == Some("interrupted")
                || chat.items[first..].iter().any(|item| {
                    matches!(item, Item::Step { step, .. }
                        if step.status == StepStatus::Cancel || step.error.as_deref() == Some("Stopped"))
                }));
        chat.last_turn = Some(TurnState {
            turn: turn.id.clone(),
            state,
            start_ms: start,
            end_ms: end,
            said: failed || turn.stop.is_some(),
        });
        arrange_work(
            &mut chat.items,
            first,
            &turn.id,
            state,
            (start, end),
            waiting,
            said,
        );
        if let Some(prompt) = &turn.prompt
            && let Some(text) = str_of(prompt, "text")
        {
            let files = chat.items[first..]
                .iter()
                .find_map(|item| match item {
                    Item::Made { files, .. } => {
                        Some(files.iter().filter_map(|f| f.to_put_back()).collect())
                    }
                    _ => None,
                })
                .unwrap_or_default();
            let asked_at = prompt["at_ms"].as_i64().unwrap_or(i64::MAX);
            let mut kept = Vec::new();
            while let Some((noted, files)) = carried.get_mut(next_carried)
                && *noted <= asked_at
            {
                kept = std::mem::take(files);
                next_carried += 1;
            }
            chat.turns.push(TurnSummary {
                id: turn.id.clone(),
                stop_said,
                text: text.to_string(),
                chips: prompt["place"]["chips"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default(),
                state,
                files,
                carried: kept,
            });
        }
        if let Some(text) = footer_text {
            chat.items.push(Item::Footer {
                key: format!("f{}", turn.id),
                at_ms: end,
                ms: start.zip(end).map(|(s, e)| e - s),
                text,
                next,
            });
        }
        // A finished turn's suggestions for the project notes come last,
        // after its footer and its suggestions, as drawn (`a-card`, Q1438).
        if state.ended() {
            let notes = chat.items[first..]
                .iter()
                .find_map(|item| match item {
                    Item::Work { parts, .. } => Some(notes_suggested(parts)),
                    _ => None,
                })
                .unwrap_or_default();
            for (step, section) in notes {
                chat.items.push(Item::Notes {
                    key: format!("notes{step}"),
                    step,
                    section,
                });
            }
        }
    }
    // Try again only for the latest turn's failure.
    let latest = chat
        .items
        .iter()
        .rposition(|item| matches!(item, Item::User { .. }))
        .unwrap_or(0);
    for (at, item) in chat.items.iter_mut().enumerate() {
        if let Item::Error { retry, .. } = item
            && at < latest
        {
            *retry = None;
        }
    }
    // Under the latest turn when it was stopped (E1 B): it stays until
    // the user chooses.
    if let Some(latest) = chat.turns.last()
        && latest.stop_said
        && turns.last().is_some_and(|t| t.id == latest.id)
    {
        chat.items.push(Item::TakeOut {
            key: format!("takeout{}", latest.id),
            turn: latest.id.clone(),
        });
    }
    // Suggestions only while their turn is the last thing in the chat, but
    // for its cards for the project notes.
    let last = chat
        .items
        .iter()
        .rposition(|item| !matches!(item, Item::Notes { .. }))
        .unwrap_or(0);
    for (at, item) in chat.items.iter_mut().enumerate() {
        if let Item::Footer { next, .. } = item
            && at != last
        {
            next.clear();
        }
    }
    chat
}

/// Gathers a turn's steps, and what the agent said before its last step,
/// into one [`Item::Work`] at `first` (where the turn's items start). Its
/// last words stay after it, with its errors and the questions that aren't
/// about a step. A turn still going shows its work even before a step, and
/// so does one the agent `said` stopped or failed before it ("Stopped after
/// 0.6s"; Juanjose, 2026-12-13, Q1298: it showed only the time, and History
/// said Done); one that ended well without a step has none.
fn arrange_work(
    items: &mut Vec<Item>,
    first: usize,
    turn: &str,
    state: WorkState,
    (start_ms, end_ms): (Option<i64>, Option<i64>),
    waiting_ms: Option<i64>,
    said: bool,
) {
    let tail: Vec<Item> = items.drain(first..).collect();
    let last_step = tail
        .iter()
        .rposition(|item| matches!(item, Item::Step { .. }));
    let mut parts = Vec::new();
    let mut after = Vec::new();
    for (at, item) in tail.into_iter().enumerate() {
        match item {
            Item::Step { key, step } => parts.push(WorkPart::Step { key, step }),
            Item::Reply { key, text } if last_step.is_some_and(|last| at < last) => {
                if !text.trim().is_empty() {
                    parts.push(WorkPart::Reply { key, text });
                }
            }
            other => after.push(other),
        }
    }
    // A finished turn whose last step came after its answer (a to-do list,
    // its thinking) still shows the answer outside the fold.
    if state.ended()
        && !after.iter().any(|item| matches!(item, Item::Reply { .. }))
        && let Some(at) = parts
            .iter()
            .rposition(|part| matches!(part, WorkPart::Reply { .. }))
        && let WorkPart::Reply { key, text } = parts.remove(at)
    {
        after.insert(0, Item::Reply { key, text });
    }
    // A finished turn that made something ends with one card.
    let made = state
        .ended()
        .then(|| story::made(&parts))
        .filter(|(plots, files)| !plots.is_empty() || !files.is_empty());
    if !parts.is_empty() || !state.ended() || (state != WorkState::Done && said) {
        items.push(Item::Work {
            key: format!("w{turn}"),
            turn: turn.to_string(),
            parts,
            state,
            start_ms,
            end_ms,
            waiting_ms,
        });
    }
    items.extend(after);
    if let Some((plots, files)) = made {
        items.push(Item::Made {
            key: format!("made{turn}"),
            plots,
            files,
        });
    }
}

/// The sections a turn suggested for the project notes: each of Sandhill's
/// `notes_suggest` that went through, the latest for a title.
fn notes_suggested(parts: &[WorkPart]) -> Vec<(String, sandhill_proto::NotesSection)> {
    let mut found: Vec<(String, sandhill_proto::NotesSection)> = Vec::new();
    for part in parts {
        let WorkPart::Step { step, .. } = part else {
            continue;
        };
        if step.tool != "mcp__sandhill__notes_suggest"
            || step.status != StepStatus::Done
            || step.error.is_some()
        {
            continue;
        }
        let Some(section) =
            serde_json::from_value::<sandhill_proto::NotesSection>(step.input.clone())
                .ok()
                .map(|section| section.tidy())
                .filter(|section| !section.title.is_empty() && !section.is_empty())
        else {
            continue;
        };
        found.retain(|(_, kept)| kept.title != section.title);
        found.push((step.id.clone(), section));
    }
    found
}

/// The reply without the suggestions line the agent ends it with,
/// `<!-- next: first | second -->`, and those suggestions (two at most).
/// While the line is still coming in, it is hidden already.
pub fn split_next(text: &str) -> (&str, Vec<String>) {
    const MARK: &str = "next:";
    let Some(at) = text.rfind("<!--") else {
        return (text, Vec::new());
    };
    let inner = text[at + 4..].trim_start();
    let before = text[..at].trim_end();
    match inner.find("-->") {
        // Complete, and the last thing in the reply.
        Some(end) if inner[end + 3..].trim().is_empty() => match inner[..end].strip_prefix(MARK) {
            Some(list) => (
                before,
                list.split('|')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .take(2)
                    .map(str::to_string)
                    .collect(),
            ),
            None => (text, Vec::new()),
        },
        Some(_) => (text, Vec::new()),
        // Still streaming: "<!-- ne", "<!-- next: Plot th".
        None if inner.starts_with(MARK) || MARK.starts_with(inner) => (before, Vec::new()),
        None => (text, Vec::new()),
    }
}

/// Only the latest reply/error turn can offer continuation after a usage limit.
/// What went wrong, in a plain sentence; the agent's own words stay one
/// click away (Juanjose, 2026-12-13, Q1301).
pub fn plain_error(agent: &str, text: &str) -> String {
    let lower = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if usage_limit_text(text) {
        format!("{agent} reached a usage limit and couldn't finish.")
    } else if has(&[
        "stream disconnected",
        "error sending request",
        "connection",
        "network",
        "timed out",
        "timeout",
    ]) {
        format!("{agent} lost its connection and couldn't finish.")
    } else if has(&[
        "context window",
        "context length",
        "too long",
        "maximum context",
    ]) {
        format!(
            "The conversation got too long for {agent} to finish. Compact it or start a new one."
        )
    } else if has(&[
        "not logged in",
        "unauthorized",
        "please log in",
        "sign in again",
    ]) {
        format!("{agent} isn't signed in. Sign in on Settings → Agents.")
    } else {
        format!("{agent} couldn't finish this turn.")
    }
}

pub fn latest_usage_limit(chat: &Chat) -> bool {
    chat.items
        .iter()
        .rev()
        .take_while(|item| !matches!(item, Item::User { .. } | Item::Account { .. }))
        .any(|item| match item {
            Item::Reply { text, .. } | Item::Error { text, .. } => usage_limit_text(text),
            _ => false,
        })
}

fn usage_limit_text(text: &str) -> bool {
    let text = text.to_lowercase();
    [
        "usage limit reached",
        "usage limit exceeded",
        "you've hit your usage limit",
        "you’ve hit your usage limit",
        "you've reached your usage limit",
        "you have reached your usage limit",
        "you have exceeded your usage limit",
        "usage_limit_reached",
        "you've hit your limit",
        "you’ve hit your limit",
        "you've reached your limit",
        "you have reached your limit",
        "rate limit reached",
        "rate limit exceeded",
        "quota exceeded",
        "quota has been exceeded",
        "you have reached the quota limit",
        "quota exhausted",
        "resource_exhausted",
        "exhausted your capacity",
        "out of extra usage",
    ]
    .iter()
    .any(|wording| text.contains(wording))
        || text.trim() == "usage limit"
}

fn object_or_empty(value: &Value) -> Value {
    if value.is_null() {
        Value::Object(Default::default())
    } else {
        value.clone()
    }
}

fn strings(value: &Value) -> Option<Vec<String>> {
    value.as_array().map(|items| {
        items
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect()
    })
}

/// The step a request is about: the one it names (Codex), else the latest
/// of that tool with the same input (Claude Code's hooks don't say).
fn asked_step(
    items: &[Item],
    steps: &[(String, usize)],
    ask: &Ask,
    named: Option<&str>,
) -> Option<usize> {
    if let Some(named) = named
        && let Some((_, at)) = steps.iter().find(|(id, _)| id == named)
    {
        return Some(*at);
    }
    steps.iter().rev().map(|(_, at)| *at).find(|at| {
        matches!(&items[*at], Item::Step { step, .. }
            if step.tool == ask.tool && step.ask.is_none() && step.output.is_none() && step.input == ask.input)
    })
}

fn step_status(step: &Step, ended: bool) -> StepStatus {
    if step.output.is_some() {
        return StepStatus::Done;
    }
    if step.error.is_some() {
        return StepStatus::Fail;
    }
    if let Some(ask) = &step.ask {
        if ask.answer.as_ref().and_then(|a| a["behavior"].as_str()) == Some("deny") {
            return StepStatus::Deny;
        }
        if ended {
            return StepStatus::Cancel;
        }
        if ask.answer.is_none() {
            return StepStatus::Wait;
        }
    }
    if ended {
        StepStatus::Cancel
    } else {
        StepStatus::Run
    }
}

/// The line where turns were taken out: what went and, after Edit and
/// Resend, Remove or Edit, the files put back and those left as they were
/// (`docs/design/agent-stop-edit-plan.md`). Codex's Undo last exchange
/// keeps its own words.
fn revert_note(revert: &Value, back: Option<&Value>) -> String {
    let taken = revert["turns"].as_array().map_or(1, Vec::len).max(1);
    let mut text = match str_of(revert, "what") {
        Some("stopped") => "Took out the stopped turn".to_string(),
        Some("edit") => match taken {
            1 => "Took out your message and its reply".to_string(),
            2 => "Took out your message, its reply and the turn after it".to_string(),
            n => format!(
                "Took out your message, its reply and the {} turns after it",
                n - 1
            ),
        },
        _ => return "The last exchange was undone.".into(),
    };
    let names = |key: &str| -> Vec<String> {
        back.and_then(|b| b[key].as_array())
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(base_name)
            .collect()
    };
    let (put, left, unable) = (names("files"), names("left"), names("unable"));
    match put.len() {
        0 => {}
        1 | 2 => text.push_str(&format!(" and put back {}", put.join(" and "))),
        n => text.push_str(&format!(" and put back {n} files")),
    }
    text.push('.');
    match left.as_slice() {
        [] => {}
        [one] => text.push_str(&format!(
            " {one} had changed since, so it was left as it is."
        )),
        many => text.push_str(&format!(
            " {} files had changed since, so they were left as they are: {}.",
            many.len(),
            many.join(", ")
        )),
    }
    match unable.as_slice() {
        [] => {}
        [one] => text.push_str(&format!(
            " {one} couldn't be put back, so it was left as it is."
        )),
        many => text.push_str(&format!(
            " {} files couldn't be put back, so they were left as they are: {}.",
            many.len(),
            many.join(", ")
        )),
    }
    text
}

fn session_note(event: &Value) -> Option<&str> {
    match str_of(event, "source") {
        // The agent couldn't go on with its own record; the daemon says why
        // and what the agent knows now.
        Some("afresh") => str_of(event, "text"),
        Some("compact") => Some("Conversation compacted"),
        Some("clear") => Some("Conversation cleared"),
        Some("resume") => Some("Conversation resumed"),
        _ => None,
    }
}

/// When the conversation last changed, if it has.
pub fn last_active(entries: &[Entry]) -> Option<i64> {
    entries
        .iter()
        .rev()
        .find_map(|e| e.event["at_ms"].as_i64().filter(|&at| at > 0))
}

/// A title from a first message: its first few words, without file names,
/// @ mentions, "Please" or "Can you", or a trailing "in" or "of".
pub fn title_of(text: &str) -> String {
    let text = text.trim();
    // The first sentence or line.
    let mut end = text.len();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (i, &(at, c)) in chars.iter().enumerate() {
        let next_space = chars.get(i + 1).is_none_or(|&(_, n)| n.is_whitespace());
        if c == '\n' || (matches!(c, '.' | '?' | '!') && next_space) {
            end = at;
            break;
        }
    }
    let first: String = text[..end]
        .split_whitespace()
        .filter(|w| !w.starts_with('@'))
        .collect::<Vec<_>>()
        .join(" ");
    let lower = first.to_lowercase();
    let mut first = first.as_str();
    for lead in ["please ", "can you ", "could you ", "would you "] {
        if lower.starts_with(lead) {
            first = &first[lead.len()..];
            break;
        }
    }
    let mut words: Vec<String> = Vec::new();
    for raw in first.split_whitespace() {
        let w = raw
            .trim_start_matches(['`', '"', '\'', '“', '‘', '('])
            .trim_end_matches(['`', '"', '\'', '”', '’', ')', ',', ':', ';']);
        if w.is_empty() {
            continue;
        }
        // A file name ends the title once it has a few words, else it is
        // left out.
        if w.contains('/') || looks_like_file(w) {
            if words.len() >= 3 {
                break;
            }
            continue;
        }
        words.push(w.to_string());
        // "Explain what this project does: …" ends at the colon, once there
        // are enough words for a title ("Task: …" goes on).
        let ends_clause = raw
            .trim_end_matches(['`', '"', '\'', '”', '’', ')'])
            .ends_with(':');
        if words.len() == 6 || ends_clause && words.len() >= 3 {
            break;
        }
    }
    const SMALL: [&str; 13] = [
        "in", "of", "for", "to", "the", "a", "an", "and", "with", "on", "from", "at", "by",
    ];
    while words.len() > 2
        && words
            .last()
            .is_some_and(|w| SMALL.contains(&w.to_lowercase().as_str()))
    {
        words.pop();
    }
    let title = words.join(" ");
    let mut chars = title.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => "New conversation".into(),
    }
}

/// Ends in `.ext`, the extension starting with a letter.
fn looks_like_file(word: &str) -> bool {
    word.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty()
            && ext.starts_with(|c: char| c.is_ascii_alphabetic())
            && ext.chars().all(|c| c.is_ascii_alphanumeric())
    })
}

fn error_text(error: &Value) -> String {
    match error {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => {
            let text = content_text(other);
            if text.is_empty() {
                other.to_string()
            } else {
                text
            }
        }
    }
}

/// The text of an MCP tool's result: `[{type: "text", text}, …]`.
pub fn content_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(|c| match c["type"].as_str() {
                Some("text") => c["text"].as_str(),
                _ => None,
            })
            // Claude Code adds where it saved each image.
            .filter(|t| !(t.starts_with("[Image: source: ") && t.ends_with(']')))
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Object(map) if map.get("content").is_some_and(Value::is_array) => {
            content_text(&map["content"])
        }
        _ => String::new(),
    }
}

/// How a step's row and card show it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StepView {
    /// In bold code font: `run_code`, `bash`, `read`.
    pub name: String,
    /// A short plain description.
    pub desc: String,
    /// A file the description names.
    pub file: Option<String>,
    /// On the right: "R · 0.5 s", "lines 1–40 of 120", "+7 −0".
    pub detail: Option<String>,
    pub added: Option<usize>,
    pub removed: Option<usize>,
    pub code: Option<String>,
    pub language: Option<String>,
    /// Where the code ran, for the card's header.
    pub place: Option<String>,
    pub output: Option<String>,
    /// A diff: lines with "+", "-" or " " in front.
    pub diff: Option<Vec<String>>,
}

/// How a request is put to the user.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AskView {
    pub title: String,
    /// Under the title: where it goes.
    pub detail: Option<String>,
    pub file: Option<String>,
    pub view: StepView,
    pub questions: Vec<Question>,
    /// A plan to approve (Claude's plan mode).
    pub plan: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Question {
    pub question: String,
    pub header: Option<String>,
    pub multi_select: bool,
    pub options: Vec<(String, Option<String>)>,
}

/// What the agent asks, in a sentence (Juanjose, 2026-11-26;
/// `docs/design/look-refresh-plan.md`, idea A): "Codex wants to run a
/// command". `agent` is its name ("Codex").
pub fn ask_view(ask: &Ask, linked: Option<&str>, agent: &str) -> AskView {
    let view = step_view(&ask.tool, &ask.input, None, linked);
    let input = &ask.input;
    let plain = |title: String, detail: Option<String>, view: StepView| AskView {
        title,
        detail,
        file: view.file.clone(),
        view,
        ..Default::default()
    };
    // "{agent} wants to …", from an instruction ("Edit a.R").
    let wants = |what: &str| {
        let mut chars = what.chars();
        let what = chars
            .next()
            .map(|c| c.to_lowercase().chain(chars).collect::<String>())
            .unwrap_or_default();
        format!("{agent} wants to {what}")
    };
    if ask.tool == "AskUserQuestion" {
        let questions = input["questions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|q| Question {
                question: s(&q["question"]).unwrap_or_default(),
                header: s(&q["header"]),
                multi_select: q["multiSelect"].as_bool().unwrap_or(false),
                options: q["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|o| (s(&o["label"]).unwrap_or_default(), s(&o["description"])))
                    .collect(),
            })
            .collect();
        return AskView {
            title: format!("{agent} has a question"),
            view,
            questions,
            ..Default::default()
        };
    }
    if ask.tool == "ExitPlanMode" {
        return AskView {
            title: wants("carry out this plan"),
            plan: Some(s(&input["plan"]).unwrap_or_default()),
            view,
            ..Default::default()
        };
    }
    if let Some(rest) = ask.tool.strip_prefix("mcp__")
        && !rest.contains("__")
    {
        // A server asking for something other than a tool call (Codex).
        let title = s(&input["message"])
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| format!("{} asks for your answer", view.name));
        let mut view = view;
        view.output = None;
        return plain(title, s(&input["url"]), view);
    }
    let file_name = || base_name(view.file.as_deref().unwrap_or_default());
    match view.name.as_str() {
        // Claude Code's notebook edit, in a sentence like the others (it
        // read "wants to use edit_notebook"; Juanjose, 2026-12-13, Q1298).
        "edit_notebook" => {
            let name = file_name();
            let name = if name.is_empty() {
                "a notebook".into()
            } else {
                name
            };
            let verb = match input["edit_mode"].as_str() {
                Some("insert") => "add a cell to",
                Some("delete") => "delete a cell in",
                _ => "edit a cell in",
            };
            plain(wants(&format!("{verb} {name}")), None, view)
        }
        "add_cell" => {
            let mut detail = match input["after"].as_str() {
                Some(after) => format!("Below {after}"),
                None => "Below your active cell".into(),
            };
            if input["run"].as_bool() != Some(false) {
                detail.push_str(", then run it");
            }
            let title = wants(&format!(
                "add a cell to {}",
                view.file.as_deref().unwrap_or("the document")
            ));
            plain(title, Some(detail), view)
        }
        "edit_cell" => {
            let title = wants(&format!(
                "change {} in {}",
                input["cell"].as_str().unwrap_or("a cell"),
                view.file.as_deref().unwrap_or("the document")
            ));
            let detail = (input["run"].as_bool() != Some(false)).then(|| "Then run it".into());
            plain(title, detail, view)
        }
        "run_code" => {
            let language = view
                .language
                .as_deref()
                .map(|l| format!("{} ", language_name(l)))
                .unwrap_or_default();
            plain(
                wants(&format!("run {language}code in your session")),
                None,
                view,
            )
        }
        "bash" => plain(wants("run a command"), s(&input["description"]), view),
        "edit" => {
            if ask.tool == "apply_patch" {
                let title = wants(&view.desc);
                plain(title, s(&input["reason"]), view)
            } else {
                plain(wants(&format!("edit {}", file_name())), None, view)
            }
        }
        "write" => plain(wants(&format!("write {}", file_name())), None, view),
        "permissions" => {
            let mut view = view;
            view.desc = String::new();
            plain(
                format!("{agent} wants more access"),
                s(&input["reason"]),
                view,
            )
        }
        "web_fetch" => plain(
            wants(&format!(
                "open {}",
                input["url"].as_str().unwrap_or("a web page")
            )),
            None,
            view,
        ),
        "web_search" => plain(wants("search the web"), s(&input["query"]), view),
        "read" => {
            let name = file_name();
            let name = if name.is_empty() {
                "a file".into()
            } else {
                name
            };
            plain(wants(&format!("read {name}")), None, view)
        }
        "grep" | "glob" | "list_variables" | "list_sessions" | "get_focus" | "read_cells"
        | "get_outputs" | "list_jobs" | "read_job_log" | "get_console" | "get_plots"
        | "view_table" | "get_help" | "list_packages" | "guide_state" | "guide_suggest"
        | "quick_state" | "quick_suggest" | "quick_make" | "notes_read" | "notes_suggest" => {
            let title = if view.desc.is_empty() {
                wants(&format!("use {}", view.name))
            } else {
                wants(&view.desc)
            };
            plain(title, None, view)
        }
        _ => {
            let detail = (!view.desc.is_empty()).then(|| view.desc.clone());
            plain(wants(&format!("use {}", view.name)), detail, view)
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod account_tests {
    use super::{Chat, Entry, Item, build, latest_usage_limit};
    use serde_json::{Value, json};

    fn conversation(events: Vec<Value>) -> Chat {
        build(
            &events
                .into_iter()
                .enumerate()
                .map(|(seq, event)| Entry {
                    seq: seq as u64,
                    event,
                })
                .collect::<Vec<_>>(),
            false,
        )
    }

    #[test]
    fn account_divider_preserves_order_and_ends_old_limit_offer() {
        let chat = conversation(vec![
            json!({"kind":"prompt","turn":"one","text":"Hello"}),
            json!({"kind":"error","turn":"one","text":"Usage limit reached"}),
            json!({"kind":"stop","turn":"one"}),
            json!({"kind":"account","account":"claude:work","name":"Work"}),
        ]);
        assert!(matches!(chat.items.last(), Some(Item::Account { name, .. }) if name == "Work"));
        assert!(!latest_usage_limit(&chat));
    }

    #[test]
    fn latest_turn_only_matches_agents_limit_messages() {
        for text in [
            "You've hit your limit · resets 5pm",
            "You've reached your usage limit",
            "You have exhausted your capacity on this model",
            "RESOURCE_EXHAUSTED: quota exceeded",
        ] {
            let mut events = vec![
                json!({"kind":"prompt","turn":"one","text":"Hello"}),
                json!({"kind":"text","turn":"one","text":text}),
                json!({"kind":"stop","turn":"one"}),
            ];
            assert!(latest_usage_limit(&conversation(events.clone())), "{text}");
            events.extend([
                json!({"kind":"prompt","turn":"two","text":"Try again"}),
                json!({"kind":"text","turn":"two","text":"Done"}),
                json!({"kind":"stop","turn":"two"}),
            ]);
            assert!(!latest_usage_limit(&conversation(events)));
        }
        assert!(!latest_usage_limit(&conversation(vec![
            json!({"kind":"error","text":"Connection refused"}),
        ])));
    }
}
