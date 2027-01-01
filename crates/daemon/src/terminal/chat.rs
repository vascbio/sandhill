//! An agent's conversation, as its hooks report it: the user's messages,
//! the agent's replies, each step it takes and its result, and what it asks
//! the user. The terminal host keeps it in `chat.jsonl`, one [`ChatEntry`]
//! per line, so the app can show the conversation as a chat and replay it
//! after reconnecting, while the agent runs unmodified in its terminal.
//!
//! Each entry's `event` has a `kind`, and `at_ms`, when the hook started
//! (hooks run side by side, so entries can arrive a little out of order):
//!
//! - `prompt {turn, text, place?}`: a message from the user, with where
//!   they were in their document.
//! - `text {turn, message, index, text, final}`: part of a reply. The parts
//!   of one message come in `index` order; the last can follow `stop`.
//! - `step {turn, id, tool, input}`, then `step_done {turn, id, output, ms}`
//!   or `step_failed {turn, id, error, interrupted}`.
//! - `ask {turn, id, tool, input, remember?}`: the agent waits for the
//!   user's permission (or answers, for a question) until an `answered {id,
//!   answer}` entry. `answer` is null when the agent stopped waiting.
//!   `remember` lists what allowing it for the chat or the project would
//!   allow from then on (`Bash(npm test:*)`, `files in /data`).
//! - `stop {turn}`: the agent finished its turn.
//! - `session {source, model?}`: the agent's session started, resumed,
//!   was cleared or compacted; `afresh {text}` when it couldn't go on with its
//!   own record and starts anew, with what the user is told (`chats`).

use std::collections::HashSet;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use anyhow::Result;
use sandhill_proto::ChatEntry;
use serde_json::{Map, Value, json};

/// Longer text in a step's input or output is shortened, keeping its start
/// and end. Images are kept up to [`MAX_IMAGE`].
const MAX_TEXT: usize = 32 * 1024;
const MAX_IMAGE: usize = 4 * 1024 * 1024;

pub fn path(dir: &Path) -> PathBuf {
    dir.join("chat.jsonl")
}

/// The conversation file, being written by the terminal host.
pub struct ChatLog {
    file: File,
    next: u64,
}

impl ChatLog {
    pub fn open(dir: &Path) -> Result<ChatLog> {
        let next = read(dir, 0).last().map_or(0, |e| e.seq + 1);
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path(dir))?;
        Ok(ChatLog { file, next })
    }

    /// The `seq` the next entry gets.
    pub fn next(&self) -> u64 {
        self.next
    }

    pub fn append(&mut self, event: Value) -> Result<ChatEntry> {
        let entry = ChatEntry {
            seq: self.next,
            event,
        };
        let mut line = serde_json::to_vec(&entry)?;
        line.push(b'\n');
        self.file.write_all(&line)?;
        self.next += 1;
        Ok(entry)
    }
}

/// The entries from `from` on.
pub fn read(dir: &Path, from: u64) -> Vec<ChatEntry> {
    let Ok(file) = File::open(path(dir)) else {
        return Vec::new();
    };
    BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str::<ChatEntry>(&line).ok())
        .filter(|entry| entry.seq >= from)
        .collect()
}

/// The part of a conversation a version of it starts with
/// (`docs/design/ai-branches-plan.md`): what came before the message of
/// `turn`, which the version changes. An entry of a turn goes with its
/// turn, wherever it was written: an agent's step or stop can be written
/// just before its turn's message. Entries of no turn go by where they
/// are. `None` when no message has that turn.
pub fn before_turn(entries: &[ChatEntry], turn: &str) -> Option<Vec<Value>> {
    let at = entries
        .iter()
        .position(|e| e.event["kind"] == "prompt" && e.event["turn"] == turn)?;
    let earlier: HashSet<&str> = entries[..at]
        .iter()
        .filter(|e| e.event["kind"] == "prompt")
        .filter_map(|e| e.event["turn"].as_str())
        .collect();
    Some(
        entries
            .iter()
            .enumerate()
            .filter(|(i, e)| match e.event["turn"].as_str() {
                Some(t) => earlier.contains(t),
                None => *i < at,
            })
            .map(|(_, e)| e.event.clone())
            .collect(),
    )
}

/// The turns that were taken out of a conversation (Codex's Undo last
/// exchange, Edit and Resend, Remove, Edit), as the app reads them (`build`
/// in its `agents/chat.rs`): all that a `revert` entry names, unless Claude
/// Code started again with them back.
pub fn taken_out(entries: &[ChatEntry]) -> HashSet<String> {
    let texts = |value: &Value| -> Vec<String> {
        let list = value.as_array().into_iter().flatten();
        list.filter_map(Value::as_str).map(str::to_owned).collect()
    };
    let of = |kind: &'static str| entries.iter().filter(move |e| e.event["kind"] == kind);
    let returned: HashSet<String> = of("returned")
        .flat_map(|e| texts(&e.event["ops"]))
        .collect();
    of("revert")
        .filter(|e| (e.event["op"].as_str()).is_none_or(|op| !returned.contains(op)))
        .flat_map(|e| match e.event["turns"].is_array() {
            true => texts(&e.event["turns"]),
            false => e.event["turn"]
                .as_str()
                .map(str::to_owned)
                .into_iter()
                .collect(),
        })
        .collect()
}

/// What a Claude Code hook's input adds to the conversation, if anything.
/// `place` is where the user was, for a prompt.
pub fn from_claude(input: &Value, at_ms: i64, place: Option<Value>) -> Option<Value> {
    let turn = &input["prompt_id"];
    let mut event = match input["hook_event_name"].as_str()? {
        "UserPromptSubmit" => json!({
            "kind": "prompt",
            "turn": turn,
            "text": input["prompt"],
            "place": place,
        }),
        "MessageDisplay" => json!({
            "kind": "text",
            "turn": turn,
            "message": input["message_id"],
            "index": input["index"],
            "text": input["delta"],
            "final": input["final"],
        }),
        "PreToolUse" => json!({
            "kind": "step",
            "turn": turn,
            "id": input["tool_use_id"],
            "tool": input["tool_name"],
            "input": shorten(&input["tool_input"]),
        }),
        "PostToolUse" => json!({
            "kind": "step_done",
            "turn": turn,
            "id": input["tool_use_id"],
            "tool": input["tool_name"],
            "output": shorten(&input["tool_response"]),
            "ms": input["duration_ms"],
        }),
        "PostToolUseFailure" => json!({
            "kind": "step_failed",
            "turn": turn,
            "id": input["tool_use_id"],
            "tool": input["tool_name"],
            "error": shorten(&input["error"]),
            "interrupted": input["is_interrupt"],
        }),
        "Stop" => json!({"kind": "stop", "turn": turn}),
        "SessionStart" => json!({
            "kind": "session",
            "source": input["source"],
            "model": input["model"],
        }),
        _ => return None,
    };
    let map = event.as_object_mut()?;
    map.retain(|_, v| !v.is_null());
    map.insert("at_ms".into(), json!(at_ms));
    Some(event)
}

/// A permission request (or a question) from Claude Code, as an `ask`.
pub fn claude_ask(input: &Value, id: &str, at_ms: i64) -> Value {
    let mut event = json!({
        "kind": "ask",
        "turn": input["prompt_id"],
        "id": id,
        "tool": input["tool_name"],
        "input": shorten(&input["tool_input"]),
        "at_ms": at_ms,
    });
    let remember: Vec<String> = input["permission_suggestions"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(suggestion_text)
        .collect();
    if !remember.is_empty() {
        event["remember"] = json!(remember);
    }
    if let Some(map) = event.as_object_mut() {
        map.retain(|_, v| !v.is_null());
    }
    event
}

/// What a permission rule Claude Code suggests allows, in words.
fn suggestion_text(suggestion: &Value) -> Vec<String> {
    let list =
        |key: &str| -> Vec<&Value> { suggestion[key].as_array().into_iter().flatten().collect() };
    match suggestion["type"].as_str() {
        Some("addRules") | Some("replaceRules") => list("rules")
            .into_iter()
            .filter_map(|rule| {
                let tool = rule["toolName"].as_str()?;
                Some(match rule["ruleContent"].as_str() {
                    Some(content) => format!("{tool}({content})"),
                    None => tool.to_string(),
                })
            })
            .collect(),
        Some("addDirectories") => list("directories")
            .into_iter()
            .filter_map(|d| d.as_str().map(|d| format!("files in {d}")))
            .collect(),
        Some("setMode") => suggestion["mode"]
            .as_str()
            .map(|m| vec![format!("the {m} mode")])
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Claude Code's answer to its `PermissionRequest` hook, from the user's
/// `answer` (see `AnswerTerminal`). Allowing for the chat or the project
/// takes the rules Claude Code suggested, kept for that long.
pub fn claude_decision(input: &Value, answer: &Value) -> Value {
    let decision = if answer["behavior"] == "allow" {
        let mut decision = json!({"behavior": "allow"});
        // Claude Code takes a plan as approved only with `updatedInput`;
        // otherwise it still asks in the terminal.
        if input["tool_name"] == "ExitPlanMode" {
            decision["updatedInput"] = input["tool_input"].clone();
        }
        if let Some(answers) = answer["answers"].as_object() {
            // A question: its answers go with the tool's input.
            let mut updated = input["tool_input"].clone();
            if let Some(map) = updated.as_object_mut() {
                map.insert("answers".into(), Value::Object(answers.clone()));
            }
            decision["updatedInput"] = updated;
        }
        let destination = match answer["scope"].as_str() {
            Some("chat") => Some("session"),
            Some("project") => Some("localSettings"),
            _ => None,
        };
        if let (Some(destination), Some(suggestions)) =
            (destination, input["permission_suggestions"].as_array())
        {
            let rules: Vec<Value> = suggestions
                .iter()
                .cloned()
                .map(|mut s| {
                    s["destination"] = json!(destination);
                    s
                })
                .collect();
            if !rules.is_empty() {
                decision["updatedPermissions"] = Value::Array(rules);
            }
        }
        decision
    } else {
        json!({"behavior": "deny", "message": denied(answer)})
    };
    json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": decision}})
}

/// What Claude Code is told when the user says no.
pub fn denied(answer: &Value) -> &str {
    answer["message"]
        .as_str()
        .unwrap_or("The user said no in Sandhill. Ask them what to do instead.")
}

/// `value` with long strings shortened. Image data is kept, within reason.
pub(crate) fn shorten(value: &Value) -> Value {
    match value {
        Value::String(text) if text.len() > MAX_TEXT => Value::String(shorten_text(text)),
        Value::Array(items) => Value::Array(items.iter().map(shorten).collect()),
        Value::Object(map) => {
            // MCP's `{type: "image", data}`, or the API's `{type: "image",
            // source: {type: "base64", media_type, data}}` that hooks get.
            let image = match map.get("type").and_then(Value::as_str) {
                Some("image") => true,
                Some("base64") => map
                    .get("media_type")
                    .and_then(Value::as_str)
                    .is_some_and(|t| t.starts_with("image/")),
                _ => false,
            };
            Value::Object(
                map.iter()
                    .map(|(key, value)| {
                        let keep = image
                            && key == "data"
                            && value.as_str().is_some_and(|d| d.len() <= MAX_IMAGE);
                        let value = if keep { value.clone() } else { shorten(value) };
                        (key.clone(), value)
                    })
                    .collect::<Map<_, _>>(),
            )
        }
        other => other.clone(),
    }
}

fn shorten_text(text: &str) -> String {
    let half = MAX_TEXT / 2;
    let mut head = half;
    while !text.is_char_boundary(head) {
        head -= 1;
    }
    let mut tail = text.len() - half;
    while !text.is_char_boundary(tail) {
        tail += 1;
    }
    let left = text[head..tail].lines().count();
    format!(
        "{}\n… {left} more lines …\n{}",
        &text[..head],
        &text[tail..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(seq: u64, event: Value) -> ChatEntry {
        ChatEntry { seq, event }
    }

    /// GSE52778's second message edited, its step written just before it:
    /// the step stays with its turn, out of the version.
    #[test]
    fn a_version_starts_before_the_message_it_changes() {
        let chat = [
            json!({"kind": "session"}),
            json!({"kind": "prompt", "turn": "t1", "text": "How many donors?"}),
            json!({"kind": "text", "turn": "t1", "text": "Four."}),
            json!({"kind": "step", "turn": "t2", "id": "s"}),
            json!({"kind": "prompt", "turn": "t2", "text": "Which design?"}),
            json!({"kind": "stop", "turn": "t1"}),
            json!({"kind": "stop", "turn": "t2"}),
        ];
        let entries: Vec<ChatEntry> = chat
            .iter()
            .enumerate()
            .map(|(i, e)| entry(i as u64, e.clone()))
            .collect();
        assert_eq!(
            before_turn(&entries, "t2").unwrap(),
            [&chat[0], &chat[1], &chat[2], &chat[5]]
                .into_iter()
                .cloned()
                .collect::<Vec<_>>()
        );
        assert_eq!(before_turn(&entries, "t1").unwrap(), [chat[0].clone()]);
        assert_eq!(before_turn(&entries, "t3"), None);
    }

    proptest::proptest! {
        /// Whatever order a conversation's entries were written in, a
        /// version keeps every entry of the turns before the message it
        /// changes and none of that turn or later ones.
        #[test]
        fn a_version_keeps_the_turns_before_its_message(
            turns in 1usize..6,
            per in proptest::collection::vec(0usize..4, 6),
            early in proptest::collection::vec(proptest::bool::ANY, 6),
            edited in 0usize..6,
        ) {
            let edited = edited % turns;
            let mut chat: Vec<Value> = vec![json!({"kind": "session"})];
            for t in 0..turns {
                let id = format!("t{t}");
                let steps: Vec<Value> = (0..per[t])
                    .map(|i| json!({"kind": "step", "turn": id, "id": format!("{id}-{i}")}))
                    .collect();
                let prompt = json!({"kind": "prompt", "turn": id, "text": id});
                // A step can come just before its turn's message.
                if early[t] && !steps.is_empty() {
                    chat.push(steps[0].clone());
                    chat.push(prompt);
                    chat.extend(steps[1..].iter().cloned());
                } else {
                    chat.push(prompt);
                    chat.extend(steps);
                }
                chat.push(json!({"kind": "stop", "turn": id}));
            }
            let entries: Vec<ChatEntry> = chat
                .iter()
                .enumerate()
                .map(|(i, e)| entry(i as u64, e.clone()))
                .collect();
            let kept = before_turn(&entries, &format!("t{edited}")).unwrap();
            let number = |e: &Value| {
                e["turn"].as_str().map(|t| t[1..].parse::<usize>().unwrap())
            };
            for e in &kept {
                proptest::prop_assert!(number(e).is_none_or(|n| n < edited), "{e}");
            }
            let wanted = chat
                .iter()
                .filter(|e| number(e).is_some_and(|n| n < edited))
                .count();
            proptest::prop_assert_eq!(
                kept.iter().filter(|e| number(e).is_some()).count(),
                wanted
            );
            proptest::prop_assert_eq!(&kept[0], &chat[0]);
        }
    }

    /// Hook inputs Claude Code 2.1 sent for one turn: a prompt, a command
    /// that needed permission, and the reply.
    fn recorded() -> Vec<Value> {
        let text = include_str!("../../../../tests/fixtures/claude-hooks.jsonl");
        text.lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    #[test]
    fn a_recorded_turn_becomes_a_conversation() {
        let events: Vec<Value> = recorded()
            .iter()
            .filter_map(|input| from_claude(input, 1, None))
            .collect();
        let kinds: Vec<&str> = events.iter().map(|e| e["kind"].as_str().unwrap()).collect();
        assert_eq!(
            kinds,
            [
                "session",
                "prompt",
                "step",
                "step_done",
                "text",
                "text",
                "text",
                "stop"
            ]
        );
        let turn = &events[1]["turn"];
        assert!(turn.is_string());
        assert!(events[1..].iter().all(|e| &e["turn"] == turn));
        assert!(
            events[1]["text"]
                .as_str()
                .unwrap()
                .starts_with("Run the shell command")
        );
        assert_eq!(events[2]["tool"], "Bash");
        assert_eq!(events[2]["id"], events[3]["id"]);
        assert!(events[2]["input"]["command"].is_string());
        assert!(events[3]["output"]["stdout"].is_string());
        assert_eq!(events[6]["final"], true);
        assert_eq!(events[6]["index"], 2);
        assert!(events.iter().all(|e| e["at_ms"] == 1));
        // Paths and session ids stay out.
        assert!(events.iter().all(|e| e.get("transcript_path").is_none()));
    }

    #[test]
    fn permission_answers_become_claude_decisions() {
        let request = recorded()
            .into_iter()
            .find(|e| e["hook_event_name"] == "PermissionRequest")
            .unwrap();
        let ask = claude_ask(&request, "a1", 5);
        assert_eq!(ask["kind"], "ask");
        assert_eq!(ask["tool"], "Bash");
        assert_eq!(ask["id"], "a1");
        assert_eq!(ask["remember"], json!(["files in /data/pbmc-atlas"]));
        let rules = json!({"permission_suggestions": [{"type": "addRules", "rules": [
            {"toolName": "Bash", "ruleContent": "npm test:*"}, {"toolName": "mcp__sandhill__add_cell"}
        ]}]});
        assert_eq!(
            claude_ask(&rules, "a2", 5)["remember"],
            json!(["Bash(npm test:*)", "mcp__sandhill__add_cell"])
        );

        let decision = |answer: Value| {
            claude_decision(&request, &answer)["hookSpecificOutput"]["decision"].clone()
        };
        assert_eq!(
            decision(json!({"behavior": "allow"})),
            json!({"behavior": "allow"})
        );
        let chat = decision(json!({"behavior": "allow", "scope": "chat"}));
        assert_eq!(chat["updatedPermissions"][0]["destination"], "session");
        let project = decision(json!({"behavior": "allow", "scope": "project"}));
        assert_eq!(
            project["updatedPermissions"][0]["destination"],
            "localSettings"
        );
        let denied = decision(json!({"behavior": "deny"}));
        assert_eq!(denied["behavior"], "deny");
        assert!(denied["message"].as_str().unwrap().contains("Sandhill"));
    }

    #[test]
    fn questions_are_answered_with_the_input() {
        let request = json!({
            "hook_event_name": "PermissionRequest",
            "tool_name": "AskUserQuestion",
            "tool_input": {"questions": [{"question": "Which colour?", "options": [{"label": "Red"}, {"label": "Blue"}]}]},
        });
        let answer = json!({"behavior": "allow", "answers": {"Which colour?": "Blue"}});
        let decision = &claude_decision(&request, &answer)["hookSpecificOutput"]["decision"];
        assert_eq!(decision["updatedInput"]["answers"]["Which colour?"], "Blue");
        assert_eq!(
            decision["updatedInput"]["questions"][0]["question"],
            "Which colour?"
        );
    }

    #[test]
    fn plans_are_approved_with_the_input() {
        let request = json!({
            "hook_event_name": "PermissionRequest",
            "tool_name": "ExitPlanMode",
            "tool_input": {"plan": "1. Add the cell."},
        });
        let allow = json!({"behavior": "allow", "scope": "once"});
        let decision = &claude_decision(&request, &allow)["hookSpecificOutput"]["decision"];
        assert_eq!(decision["updatedInput"]["plan"], "1. Add the cell.");
        // Other tools are allowed as they are.
        let request = json!({"tool_name": "Bash", "tool_input": {"command": "ls"}});
        let decision = &claude_decision(&request, &allow)["hookSpecificOutput"]["decision"];
        assert!(decision.get("updatedInput").is_none());
    }

    #[test]
    fn long_output_is_shortened_but_images_are_kept() {
        let long = "line\n".repeat(20_000);
        let image = "A".repeat(100_000);
        let value = json!({
            "stdout": long,
            "content": [
                {"type": "image", "data": image, "mimeType": "image/png"},
                {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": image}},
            ],
        });
        let short = shorten(&value);
        let stdout = short["stdout"].as_str().unwrap();
        assert!(stdout.len() < MAX_TEXT + 100);
        assert!(stdout.contains("more lines"));
        assert_eq!(short["content"][0]["data"].as_str().unwrap().len(), 100_000);
        let source = &short["content"][1]["source"]["data"];
        assert_eq!(source.as_str().unwrap().len(), 100_000);
    }

    #[test]
    fn the_log_counts_on_after_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = ChatLog::open(dir.path()).unwrap();
        assert_eq!(log.append(json!({"kind": "stop"})).unwrap().seq, 0);
        assert_eq!(log.append(json!({"kind": "stop"})).unwrap().seq, 1);
        drop(log);
        let mut log = ChatLog::open(dir.path()).unwrap();
        assert_eq!(log.next(), 2);
        log.append(json!({"kind": "stop"})).unwrap();
        assert_eq!(read(dir.path(), 1).len(), 2);
    }
}
