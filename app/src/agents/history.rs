//! The AI pane's History (Juanjose, 2026-11-26; `docs/design/look-refresh-plan.md`,
//! idea C): a search field, then "Waiting for you", "Today" and
//! "Earlier"; each row the conversation's name and when, then the agent's
//! mark, the file it is about (or Console) and one quiet word of state.
//! Everything comes from what the app already holds; nothing is asked of
//! the daemon. Only a running conversation's state is trusted; others read
//! Done, Stopped or Failed from their last turn.

use chrono::{Datelike, Local, TimeZone};
use serde_json::Value;

use super::chat::{self, Chat, Item, WorkState};

/// What a conversation is doing, in one word (or, waiting, what it asks).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Working,
    /// Waiting for the user: "Asks to run a command", "Has a question".
    Waiting(String),
    Done,
    Stopped,
    Failed,
    /// No finished turn yet.
    New,
}

impl State {
    pub fn word(&self) -> String {
        match self {
            Self::Working => "Working".into(),
            Self::Waiting(asks) => asks.clone(),
            Self::Done => "Done".into(),
            Self::Stopped => "Stopped".into(),
            Self::Failed => "Failed".into(),
            Self::New => String::new(),
        }
    }
}

/// The groups, in the order they show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Waiting,
    Today,
    Earlier,
}

impl Group {
    pub fn title(self) -> &'static str {
        match self {
            Self::Waiting => "Waiting for you",
            Self::Today => "Today",
            Self::Earlier => "Earlier",
        }
    }
}

/// What History knows of one conversation.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// "Codex".
    pub agent: String,
    pub last_ms: i64,
    /// Its agent runs (only then is its reported state trusted).
    pub running: bool,
    /// What the agent reports: `busy`, `waiting` or `idle`.
    pub reported: Option<String>,
    pub chat: Chat,
    /// The file it is about, from its options and pins; `None`: Console.
    pub file: Option<String>,
}

/// A row of History.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// "2m", "1h", "Mon", "Nov 3".
    pub when: String,
    /// The file's name, or "Console".
    pub about: String,
    pub state: State,
}

/// The groups with their rows, newest first in each; only conversations
/// whose name or messages hold `search` (any case) when it isn't empty.
pub fn groups(all: &[Summary], search: &str, now_ms: i64) -> Vec<(Group, Vec<Row>)> {
    let search = search.trim().to_lowercase();
    let mut rows: Vec<(Group, i64, Row)> = all
        .iter()
        .filter(|c| search.is_empty() || matches(c, &search))
        .map(|c| {
            let state = state(c);
            let group = if matches!(state, State::Waiting(_)) {
                Group::Waiting
            } else if same_day(c.last_ms, now_ms) {
                Group::Today
            } else {
                Group::Earlier
            };
            let about = c
                .file
                .as_deref()
                .map(|f| f.rsplit('/').next().unwrap_or(f).to_string())
                .unwrap_or_else(|| "Console".into());
            (
                group,
                c.last_ms,
                Row {
                    id: c.id.clone(),
                    name: c.name.clone(),
                    kind: c.kind.clone(),
                    when: when(c.last_ms, now_ms),
                    about,
                    state,
                },
            )
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    let mut out: Vec<(Group, Vec<Row>)> = Vec::new();
    for (group, _, row) in rows {
        match out.last_mut() {
            Some((last, list)) if *last == group => list.push(row),
            _ => out.push((group, vec![row])),
        }
    }
    out
}

/// Its state: a running agent's own report, else how its last turn ended.
fn state(c: &Summary) -> State {
    if c.running {
        if c.reported.as_deref() == Some("waiting") || !c.chat.waiting.is_empty() {
            return State::Waiting(asks(c));
        }
        if c.reported.as_deref() == Some("busy") {
            return State::Working;
        }
    }
    // The last turn's work says how it ended; a turn without steps that
    // ended has only its footer.
    let last_turn = c
        .chat
        .items
        .iter()
        .rposition(|item| matches!(item, Item::User { .. }))
        .unwrap_or(0);
    let turn = &c.chat.items[last_turn..];
    if turn.iter().any(|item| matches!(item, Item::Error { .. })) {
        return State::Failed;
    }
    let work = turn.iter().rev().find_map(|item| match item {
        Item::Work { state, .. } => Some(*state),
        _ => None,
    });
    match work {
        Some(WorkState::Failed) => State::Failed,
        Some(WorkState::Stopped) => State::Stopped,
        Some(_) => State::Done,
        None if turn.iter().any(|i| matches!(i, Item::Footer { .. })) => State::Done,
        None => State::New,
    }
}

/// What a waiting conversation asks, short: "Asks to run a command".
fn asks(c: &Summary) -> String {
    asks_words(c.chat.waiting.first(), &c.agent)
}

/// What `ask` asks, short, as History says it: "Asks to run a command",
/// "Has a question", "Asks for more access", else "Waiting".
pub(crate) fn asks_words(ask: Option<&chat::Ask>, agent: &str) -> String {
    let Some(ask) = ask else {
        return "Waiting".into();
    };
    let title = chat::ask_view(ask, None, agent).title;
    let wants = format!("{agent} wants to ");
    if let Some(what) = title.strip_prefix(&wants) {
        format!("Asks to {what}")
    } else if title == format!("{agent} has a question") {
        "Has a question".into()
    } else if title == format!("{agent} wants more access") {
        "Asks for more access".into()
    } else {
        "Waiting".into()
    }
}

/// History's short words as a sentence about `agent`: "Codex asks to run
/// a command", "Claude Code has a question", "Codex is waiting for you".
pub(crate) fn asks_sentence(agent: &str, words: &str) -> String {
    if let Some(rest) = words.strip_prefix("Asks ") {
        format!("{agent} asks {rest}")
    } else if let Some(rest) = words.strip_prefix("Has ") {
        format!("{agent} has {rest}")
    } else {
        format!("{agent} is waiting for you")
    }
}

/// Whether its name or any message holds `search` (lowercase).
fn matches(c: &Summary, search: &str) -> bool {
    c.name.to_lowercase().contains(search)
        || c.chat.items.iter().any(|item| match item {
            Item::User { text, .. } | Item::Reply { text, .. } => {
                text.to_lowercase().contains(search)
            }
            Item::Work { parts, .. } => parts.iter().any(|part| match part {
                chat::WorkPart::Reply { text, .. } => text.to_lowercase().contains(search),
                _ => false,
            }),
            _ => false,
        })
}

fn same_day(a_ms: i64, b_ms: i64) -> bool {
    let day = |ms: i64| {
        Local
            .timestamp_millis_opt(ms)
            .single()
            .map(|d| d.date_naive())
    };
    day(a_ms).is_some() && day(a_ms) == day(b_ms)
}

/// "now", "2m", "1h" within a day, the weekday within a week, else the
/// date.
pub fn when(ms: i64, now_ms: i64) -> String {
    let ago = (now_ms - ms).max(0) / 1000;
    if ago < 60 {
        return "now".into();
    }
    if ago < 3600 {
        return format!("{}m", ago / 60);
    }
    if ago < 86_400 {
        return format!("{}h", ago / 3600);
    }
    let Some(at) = Local.timestamp_millis_opt(ms).single() else {
        return String::new();
    };
    if ago < 7 * 86_400 {
        at.format("%a").to_string()
    } else if Local
        .timestamp_millis_opt(now_ms)
        .single()
        .is_some_and(|now| now.year() == at.year())
    {
        at.format("%b %-d").to_string()
    } else {
        at.format("%b %-d, %Y").to_string()
    }
}

/// The file a conversation is about: pinned to it, else the document its
/// agent works in, else the first file it was given.
pub fn file_of(options: &sandhill_proto::AgentOptions, agent: Option<&Value>) -> Option<String> {
    options
        .pin
        .clone()
        .or_else(|| agent.and_then(|a| a["pin"].as_str()).map(str::to_string))
        .or_else(|| {
            agent
                .and_then(|a| a["document"].as_str())
                .map(str::to_string)
        })
        .or_else(|| {
            options
                .refs
                .iter()
                .find(|r| r["kind"] == "file")
                .and_then(|r| r["path"].as_str())
                .map(str::to_string)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HOUR: i64 = 3_600_000;

    fn summary(
        id: &str,
        last_ms: i64,
        running: bool,
        reported: Option<&str>,
        events: Vec<Value>,
    ) -> Summary {
        let entries: Vec<chat::Entry> = events
            .into_iter()
            .enumerate()
            .map(|(seq, event)| chat::Entry {
                seq: seq as u64,
                event,
            })
            .collect();
        let going = running && matches!(reported, Some("busy" | "waiting"));
        Summary {
            id: id.into(),
            name: format!("Conversation {id}"),
            kind: "codex".into(),
            agent: "Codex".into(),
            last_ms,
            running,
            reported: reported.map(str::to_string),
            chat: chat::build(&entries, going),
            file: (id == "a").then(|| "/p/analysis.qmd".into()),
        }
    }

    fn turn(stop: Option<Value>) -> Vec<Value> {
        let mut events = vec![
            json!({"turn": "t", "kind": "prompt", "text": "Plot the volcano", "at_ms": 1}),
            json!({"turn": "t", "kind": "step", "id": "s", "tool": "Bash", "input": {"command": "ls"}, "at_ms": 2}),
            json!({"turn": "t", "kind": "step_done", "id": "s", "output": {}, "at_ms": 3}),
            json!({"turn": "t", "kind": "text", "message": "m", "text": "Made the volcano plot.", "at_ms": 4}),
        ];
        events.extend(stop);
        events
    }

    #[test]
    fn waiting_conversations_come_first_then_today_then_earlier() {
        let now = Local
            .with_ymd_and_hms(2026, 11, 26, 15, 0, 0)
            .unwrap()
            .timestamp_millis();
        let asks = vec![
            json!({"turn": "t", "kind": "prompt", "text": "Install it", "at_ms": 1}),
            json!({"turn": "t", "kind": "step", "id": "s", "tool": "Bash", "input": {"command": "x"}, "at_ms": 2}),
            json!({"turn": "t", "kind": "ask", "id": "q", "step": "s", "tool": "Bash", "input": {"command": "x"}, "at_ms": 3}),
        ];
        let all = vec![
            summary("a", now - 60_000 * 14, true, Some("busy"), turn(None)),
            summary(
                "b",
                now - 8 * 24 * HOUR,
                false,
                None,
                turn(Some(json!({"turn": "t", "kind": "stop", "at_ms": 5}))),
            ),
            summary("c", now - 120_000, true, Some("waiting"), asks),
            summary("d", now - 30 * HOUR, false, None, turn(None)),
        ];
        let groups = groups(&all, "", now);
        let titles: Vec<&str> = groups.iter().map(|(g, _)| g.title()).collect();
        assert_eq!(titles, ["Waiting for you", "Today", "Earlier"]);
        let words: Vec<Vec<(String, String)>> = groups
            .iter()
            .map(|(_, rows)| {
                rows.iter()
                    .map(|r| (r.id.clone(), r.state.word()))
                    .collect()
            })
            .collect();
        assert_eq!(
            words[0],
            [("c".to_string(), "Asks to run a command".to_string())]
        );
        assert_eq!(words[1], [("a".to_string(), "Working".to_string())]);
        // Ended conversations read their last turn: one finished, one stopped
        // (its turn ended without a stop).
        assert_eq!(
            words[2],
            [
                ("d".to_string(), "Stopped".to_string()),
                ("b".to_string(), "Done".to_string())
            ]
        );
        assert_eq!(groups[1].1[0].about, "analysis.qmd");
        assert_eq!(groups[2].1[1].about, "Console");
    }

    #[test]
    fn a_recent_conversation_moves_to_earlier_at_midnight() {
        let after_midnight = Local
            .with_ymd_and_hms(2026, 11, 26, 0, 5, 0)
            .unwrap()
            .timestamp_millis();
        let before_midnight = after_midnight - 10 * 60_000;
        let all = [summary(
            "a",
            after_midnight - 14 * 60_000,
            false,
            None,
            vec![],
        )];

        assert_eq!(groups(&all, "", before_midnight)[0].0, Group::Today);
        assert_eq!(groups(&all, "", after_midnight)[0].0, Group::Earlier);
    }

    #[test]
    fn a_turn_that_failed_without_steps_reads_failed() {
        let now = Local::now().timestamp_millis();
        let failed = summary(
            "f",
            now - HOUR,
            false,
            None,
            vec![
                json!({"turn": "t", "kind": "prompt", "text": "hi", "at_ms": 1}),
                json!({"turn": "t", "kind": "error", "text": "Usage limit", "at_ms": 2}),
                json!({"turn": "t", "kind": "stop", "at_ms": 3}),
            ],
        );
        assert_eq!(groups(&[failed], "", now)[0].1[0].state, State::Failed);
    }

    #[test]
    fn a_stale_report_of_an_ended_conversation_isnt_trusted() {
        let now = Local::now().timestamp_millis();
        // Its agent has ended, though it last said it was busy.
        let ended = summary(
            "e",
            now - HOUR,
            false,
            Some("busy"),
            turn(Some(json!({"turn": "t", "kind": "stop", "at_ms": 5}))),
        );
        assert_eq!(groups(&[ended], "", now)[0].1[0].state, State::Done);
    }

    #[test]
    fn search_finds_names_and_messages() {
        let now = Local::now().timestamp_millis();
        let all = vec![
            summary("a", now - HOUR, false, None, turn(None)),
            summary("b", now - HOUR, false, None, vec![]),
        ];
        let ids = |search: &str| -> Vec<String> {
            groups(&all, search, now)
                .into_iter()
                .flat_map(|(_, rows)| rows.into_iter().map(|r| r.id))
                .collect()
        };
        assert_eq!(ids("VOLCANO"), ["a"]);
        assert_eq!(ids("conversation b"), ["b"]);
        assert_eq!(ids("nothing like it").len(), 0);
        assert_eq!(ids("  ").len(), 2);
    }

    #[test]
    fn when_is_short() {
        let now = Local
            .with_ymd_and_hms(2026, 11, 26, 15, 0, 0)
            .unwrap()
            .timestamp_millis();
        assert_eq!(when(now - 20_000, now), "now");
        assert_eq!(when(now - 2 * 60_000, now), "2m");
        assert_eq!(when(now - HOUR - 60_000, now), "1h");
        // Monday 23rd, three days before.
        assert_eq!(when(now - 3 * 24 * HOUR, now), "Mon");
        assert_eq!(when(now - 30 * 24 * HOUR, now), "Oct 27");
    }

    /// Juanjose, 2026-12-13, Q1298: stopped before its first step, it reads
    /// Stopped (it said Done: the turn had no work line to say how it ended).
    #[test]
    fn a_turn_stopped_before_a_step_reads_stopped() {
        let stopped = summary(
            "s",
            1,
            false,
            None,
            vec![
                json!({"turn": "t", "kind": "prompt", "text": "Stream reports", "at_ms": 1}),
                json!({"turn": "t", "kind": "stop", "status": "interrupted", "at_ms": 600}),
            ],
        );
        assert!(matches!(state(&stopped), State::Stopped));
    }
}
