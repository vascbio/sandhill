//! Claude Code's rewind menu, driven by keys (Juanjose, 2026-12-16,
//! Q1415 B; `docs/design/agent-stop-edit-plan.md`, sections 13, 15 and 17).
//!
//! Claude Code takes a turn out only through its own menu: `/rewind`, the
//! message chosen with ↑ from "(current)", then "Restore conversation",
//! which puts the message back in its input line. Every key is read back
//! from the screen before the next: the message the menu shows has to be
//! the one Sandhill means, the choice has to be found by its words, and
//! anything else backs out one Escape at a time and says so. Claude Code
//! forgets a rewind when it starts again unless a message was sent after
//! it, so Sandhill takes the same turns out again first whenever it starts
//! Claude Code again (`owed`). The screens it was written against are
//! 2.1.351's, kept in `docs/design/ui/agent-stop-edit/rewind/`.

use std::time::Duration;

use nsh_core::prelude::*;
use serde_json::Value;

use super::{AgentTerminal, chat::Entry};

/// A take-out that found Claude Code's menu other than expected.
pub(crate) const UNEXPECTED: &str =
    "Claude Code's rewind menu wasn't as expected; nothing was taken out.";
/// After Claude Code started again, taking the same turns out failed.
pub(crate) const BROUGHT_BACK: &str =
    "Claude Code brought back the turn you took out; take it out again from its row.";

const UP: &str = "\x1b[A";
const DOWN: &str = "\x1b[B";
const ENTER: &str = "\r";
const ESCAPE: &str = "\x1b";
const CLEAR_ROW: &str = "\x15";
const COMMAND: &str = "/rewind";
/// Deletes the typed `/rewind` again, one key per letter.
const UNTYPE: &str = "\x7f\x7f\x7f\x7f\x7f\x7f\x7f";
const RESTORE: &str = "Restore conversation";

/// Why a rewind stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    /// Claude Code never came to its prompt.
    NotReady,
    /// Its command line already held text, left as it was.
    Typed,
    /// Its menu wasn't as expected; backed out.
    Unexpected,
    /// The turn went, but its message stayed in Claude Code's input line.
    Kept,
    /// Claude Code's terminal is gone.
    Gone,
}

impl Why {
    /// In the chat, for a take-out asked now.
    pub(crate) fn words(self) -> &'static str {
        match self {
            Why::NotReady => "Claude Code wasn't at its prompt, so nothing was taken out.",
            Why::Typed => {
                "Claude Code's command line has text in it, so nothing was taken out. Clear it there, then try again."
            }
            Why::Kept => {
                "Claude Code took the turn out but kept your message in its command line; clear it there before you send."
            }
            Why::Unexpected | Why::Gone => UNEXPECTED,
        }
    }
}

// ---- Reading Claude Code's screen ----

fn lines(screen: &str) -> Vec<&str> {
    screen.lines().map(str::trim_end).collect()
}

fn is_rule(line: &str) -> bool {
    let line = line.trim();
    line.chars().count() >= 20 && line.chars().all(|c| c == '─')
}

/// What Claude Code's input line holds (between its two rules), or `None`
/// when the screen doesn't show it. A grey suggestion reads the same as
/// typed text.
pub(crate) fn input_box(screen: &str) -> Option<String> {
    let lines = lines(screen);
    let rules: Vec<usize> = (0..lines.len()).filter(|&i| is_rule(lines[i])).collect();
    let [.., top, bottom] = rules[..] else {
        return None;
    };
    let inside = &lines[top + 1..bottom];
    let first = inside.first()?.trim_start().strip_prefix('❯')?;
    let text: Vec<&str> = std::iter::once(first)
        .chain(inside[1..].iter().copied())
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect();
    Some(text.join(" "))
}

/// The rewind menu's list of messages.
pub(crate) fn listing(screen: &str) -> bool {
    lines(screen).iter().any(|l| l.trim() == "Rewind") && screen.contains("to navigate")
}

/// The rewind menu's confirmation of one message.
pub(crate) fn confirming(screen: &str) -> bool {
    screen.contains("Restore to the point before you sent this message")
        && screen.contains("enter to confirm")
}

fn auto_offer(screen: &str) -> bool {
    screen.contains("Make auto mode your default")
}

/// Claude Code at its prompt, idle, no menu open.
pub(crate) fn ready(screen: &str) -> bool {
    input_box(screen).is_some()
        && !listing(screen)
        && !confirming(screen)
        && !auto_offer(screen)
        && !screen.contains("esc to interrupt")
}

/// The list's row under the cursor.
pub(crate) fn cursor_row(screen: &str) -> Option<String> {
    let lines = lines(screen);
    let header = lines.iter().position(|l| l.trim() == "Rewind")?;
    lines[header + 1..].iter().find_map(|l| {
        l.trim_start()
            .strip_prefix('❯')
            .map(|rest| rest.trim().to_string())
    })
}

/// The message the confirmation quotes (its time line left out).
pub(crate) fn quoted(screen: &str) -> Option<String> {
    let mut quote: Vec<String> = lines(screen)
        .iter()
        .filter_map(|l| l.trim_start().strip_prefix('│'))
        .map(|l| l.trim().to_string())
        .collect();
    if quote.last().is_some_and(|l| {
        l.starts_with('(') && l.ends_with(')') && (l.ends_with("ago)") || l.contains("now"))
    }) {
        quote.pop();
    }
    (!quote.is_empty()).then(|| quote.join(" "))
}

/// The confirmation's choices: whether each is under the cursor, and its
/// words.
pub(crate) fn choices(screen: &str) -> Vec<(bool, String)> {
    lines(screen)
        .iter()
        .filter_map(|l| {
            let l = l.trim_start();
            let (chosen, rest) = match l.strip_prefix('❯') {
                Some(rest) => (true, rest.trim_start()),
                None => (false, l),
            };
            let (number, label) = rest.split_once(". ")?;
            (!number.is_empty() && number.chars().all(|c| c.is_ascii_digit()))
                .then(|| (chosen, label.trim().to_string()))
        })
        .collect()
}

fn squeezed(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Whether `shown` (a row or a quote, perhaps cut short with "…") is the
/// beginning of `message`, spaces and line breaks aside.
pub(crate) fn begins(message: &str, shown: &str) -> bool {
    let shown = squeezed(shown.trim().trim_end_matches('…'));
    !shown.is_empty() && squeezed(message).starts_with(&shown)
}

/// Whether Claude Code's input line still holds `message`'s first words.
pub(crate) fn holds(screen: &str, message: &str) -> bool {
    let start: String = squeezed(message).chars().take(24).collect();
    !start.is_empty() && input_box(screen).is_some_and(|text| squeezed(&text).contains(&start))
}

// ---- The steps ----

/// What to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Key(&'static str),
    Wait,
    Done,
    Fail(Why),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Ready,
    Typed,
    Opening,
    Moving,
    Confirming,
    Choosing,
    Restoring,
    Clearing,
}

/// One rewind: `back` messages up from "(current)", to `message`.
pub(crate) struct Rewind {
    back: usize,
    message: String,
    phase: Phase,
    ups: usize,
    waits: u32,
    /// The screen when the last key that should change it went.
    sent: Option<String>,
    presses: u32,
}

/// How many quarter seconds each phase waits.
fn patience(phase: Phase) -> u32 {
    match phase {
        Phase::Ready => 120,
        Phase::Typed | Phase::Moving | Phase::Choosing | Phase::Clearing => 8,
        Phase::Opening | Phase::Confirming | Phase::Restoring => 20,
    }
}

impl Rewind {
    pub(crate) fn new(back: usize, message: &str) -> Self {
        Self {
            back,
            message: message.to_string(),
            phase: Phase::Ready,
            ups: 0,
            waits: 0,
            sent: None,
            presses: 0,
        }
    }

    fn to(&mut self, phase: Phase, key: &'static str) -> Step {
        self.phase = phase;
        self.waits = 0;
        Step::Key(key)
    }

    fn wait(&mut self, why: Why) -> Step {
        self.waits += 1;
        if self.waits > patience(self.phase) {
            Step::Fail(why)
        } else {
            Step::Wait
        }
    }

    /// The next step for this screen.
    pub(crate) fn next(&mut self, screen: &str) -> Step {
        if self.back == 0 {
            return Step::Fail(Why::Unexpected);
        }
        match self.phase {
            Phase::Ready => {
                if auto_offer(screen) {
                    // "Make auto mode your default permission mode?": no,
                    // once; then waited for.
                    if self.sent.is_some() {
                        return self.wait(Why::NotReady);
                    }
                    self.sent = Some(String::new());
                    return Step::Key(ESCAPE);
                }
                self.sent = None;
                if listing(screen) || confirming(screen) {
                    return Step::Fail(Why::Unexpected);
                }
                if ready(screen) {
                    return self.to(Phase::Typed, COMMAND);
                }
                self.wait(Why::NotReady)
            }
            Phase::Typed => match input_box(screen) {
                Some(text) if text == COMMAND => self.to(Phase::Opening, ENTER),
                _ => self.wait(Why::Typed),
            },
            Phase::Opening => {
                if listing(screen) {
                    self.phase = Phase::Moving;
                    self.waits = 0;
                    return self.next(screen);
                }
                self.wait(Why::Unexpected)
            }
            Phase::Moving => {
                if !listing(screen) {
                    return Step::Fail(Why::Unexpected);
                }
                if self.ups < self.back {
                    self.ups += 1;
                    return Step::Key(UP);
                }
                match cursor_row(screen) {
                    Some(row) if begins(&self.message, &row) => self.to(Phase::Confirming, ENTER),
                    _ => self.wait(Why::Unexpected),
                }
            }
            Phase::Confirming => {
                if confirming(screen) {
                    return match quoted(screen) {
                        Some(quote) if begins(&self.message, &quote) => {
                            self.phase = Phase::Choosing;
                            self.waits = 0;
                            self.next(screen)
                        }
                        _ => Step::Fail(Why::Unexpected),
                    };
                }
                self.wait(Why::Unexpected)
            }
            Phase::Choosing => {
                if !confirming(screen) {
                    return Step::Fail(Why::Unexpected);
                }
                let all = choices(screen);
                let want = all.iter().position(|(_, label)| label == RESTORE);
                let at = all.iter().position(|(chosen, _)| *chosen);
                let (Some(want), Some(at)) = (want, at) else {
                    return Step::Fail(Why::Unexpected);
                };
                if want == at {
                    self.sent = None;
                    return self.to(Phase::Restoring, ENTER);
                }
                // Each move read back before the next.
                let shown = format!("{all:?}");
                if self.sent.as_deref() == Some(shown.as_str()) {
                    return self.wait(Why::Unexpected);
                }
                self.presses += 1;
                if self.presses > 8 {
                    return Step::Fail(Why::Unexpected);
                }
                self.sent = Some(shown);
                self.waits = 0;
                Step::Key(if want > at { DOWN } else { UP })
            }
            Phase::Restoring => {
                if !listing(screen) && !confirming(screen) && input_box(screen).is_some() {
                    self.phase = Phase::Clearing;
                    self.waits = 0;
                    self.presses = 0;
                    self.sent = None;
                    return self.next(screen);
                }
                self.wait(Why::Unexpected)
            }
            Phase::Clearing => {
                // Ctrl+U clears one row at a time, and leaves a grey
                // suggestion (which reads like typed text): cleared once
                // the line is empty, or once a press changes nothing and
                // the message's words are gone.
                let Some(text) = input_box(screen) else {
                    return self.wait(Why::Kept);
                };
                if text.is_empty() {
                    return Step::Done;
                }
                if self.sent.as_deref() == Some(text.as_str()) {
                    self.waits += 1;
                    let left = holds(screen, &self.message) || text.contains("[Pasted text");
                    if self.waits >= 3 && !left {
                        return Step::Done;
                    }
                    return if self.waits > patience(self.phase) {
                        Step::Fail(Why::Kept)
                    } else {
                        Step::Wait
                    };
                }
                self.presses += 1;
                if self.presses > 60 {
                    return Step::Fail(Why::Kept);
                }
                self.sent = Some(text);
                self.waits = 0;
                Step::Key(CLEAR_ROW)
            }
        }
    }

    /// After a failure: the next key that backs out of what this rewind
    /// opened or typed, read back each time; `None` once nothing is left.
    pub(crate) fn back_out(&mut self, screen: &str) -> Option<&'static str> {
        if listing(screen) || confirming(screen) {
            // One Escape at a time, only while a menu shows: two at an
            // empty prompt would open the menu again.
            return Some(ESCAPE);
        }
        if self.phase == Phase::Typed && input_box(screen).is_some_and(|t| t.ends_with(COMMAND)) {
            self.phase = Phase::Ready;
            return Some(UNTYPE);
        }
        None
    }
}

/// Claude Code's screen and keys, for the steps.
pub(crate) trait Keys {
    fn screen(&self) -> String;
    async fn key(&self, key: &str) -> anyhow::Result<()>;
    async fn pause(&self, ms: u64);
}

impl Keys for AgentTerminal {
    fn screen(&self) -> String {
        self.screen_text()
    }
    async fn key(&self, key: &str) -> anyhow::Result<()> {
        self.send_key(key).await
    }
    async fn pause(&self, ms: u64) {
        timer(Duration::from_millis(ms)).await;
    }
}

/// Takes `message` and the turns after it out of Claude Code's
/// conversation: `back` messages up from "(current)".
pub(crate) async fn rewind(keys: &impl Keys, back: usize, message: &str) -> Result<(), Why> {
    let mut steps = Rewind::new(back, message);
    for _ in 0..600 {
        match steps.next(&keys.screen()) {
            Step::Key(key) => {
                if keys.key(key).await.is_err() {
                    return Err(Why::Gone);
                }
                keys.pause(120).await;
            }
            Step::Wait => keys.pause(250).await,
            Step::Done => return Ok(()),
            Step::Fail(why) => {
                for _ in 0..6 {
                    let Some(key) = steps.back_out(&keys.screen()) else {
                        break;
                    };
                    if keys.key(key).await.is_err() {
                        break;
                    }
                    keys.pause(400).await;
                }
                return Err(why);
            }
        }
    }
    Err(Why::Unexpected)
}

// ---- What Claude Code owes after it starts again ----

/// Turns Sandhill took out of Claude Code with nothing sent since: Claude
/// Code has them back once it starts again.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Owed {
    /// The earliest of them, its message, and how many messages up from
    /// "(current)" it is once they are all back.
    pub turn: String,
    pub message: String,
    pub back: usize,
    /// The take-outs it undoes, by `op`, for a note if it fails.
    pub ops: Vec<String>,
}

/// The take-outs after the last message sent, together (Remove of the
/// last turn, then Edit of an earlier one, are both owed), unless one was
/// given up (`returned`).
pub(crate) fn owed(entries: &[Entry]) -> Option<Owed> {
    let last_prompt = entries.iter().rposition(|e| e.event["kind"] == "prompt")?;
    let returned: Vec<&str> = entries
        .iter()
        .filter(|e| e.event["kind"] == "returned")
        .flat_map(|e| e.event["ops"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    let mut turns: Vec<&str> = Vec::new();
    let mut ops = Vec::new();
    for entry in &entries[last_prompt + 1..] {
        let event = &entry.event;
        if event["kind"] != "revert" {
            continue;
        }
        if let Some(op) = event["op"].as_str() {
            if returned.contains(&op) {
                continue;
            }
            ops.push(op.to_string());
        }
        let named = match event["turns"].as_array() {
            Some(all) => all.iter().filter_map(Value::as_str).collect(),
            None => event["turn"].as_str().into_iter().collect::<Vec<_>>(),
        };
        for turn in named {
            if !turns.contains(&turn) {
                turns.push(turn);
            }
        }
    }
    // The first of them in the order they were sent.
    let first = entries.iter().find(|e| {
        e.event["kind"] == "prompt" && e.event["turn"].as_str().is_some_and(|t| turns.contains(&t))
    })?;
    Some(Owed {
        turn: first.event["turn"].as_str()?.to_string(),
        message: first.event["text"].as_str().unwrap_or_default().to_string(),
        back: turns.len(),
        ops,
    })
}

#[cfg(test)]
mod tests;
