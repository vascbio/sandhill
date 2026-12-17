//! A Claude Code turn stopped by the user (`docs/design/agent-stop-edit-plan.md`,
//! section 16). Claude Code stops on an Escape but runs none of its hooks,
//! so its terminal host watches Claude Code's own record of the
//! conversation (`transcript_path`) for the line Claude Code writes then,
//! and ends the turn only when that line is there.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

/// How long the record is watched after an Escape, and how often it is read.
const WATCH: Duration = Duration::from_secs(10);
const EVERY: Duration = Duration::from_millis(250);
/// The end of the record read each time: far more than the lines one
/// interrupt adds.
const TAIL: u64 = 256 * 1024;

/// The words Claude Code's interrupt line begins with: "[Request
/// interrupted by user for tool use]" during a step, "[Request interrupted
/// by user]" otherwise.
const INTERRUPTED: &str = "[Request interrupted by user";

/// Internal test override, read once: the watch's length in milliseconds.
pub(crate) fn timing() -> (Duration, Duration) {
    let watch = std::env::var("SANDHILL_TEST_INTERRUPT_WATCH_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        .map(Duration::from_millis)
        .unwrap_or(WATCH);
    (watch, EVERY.min(watch))
}

/// Whether typed input stops Claude Code: a lone Escape (Sandhill's Stop,
/// or one typed in its command line) or Ctrl+C. Arrow keys, Shift+Tab and
/// mouse reports begin with an Escape too, but are longer.
pub(crate) fn stops(data: &[u8]) -> bool {
    data == b"\x1b" || data == b"\x03"
}

/// The end of Claude Code's record, from its first whole line.
pub(crate) fn read_tail(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(TAIL);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    if start > 0 {
        let at = bytes.iter().position(|&b| b == b'\n')?;
        bytes.drain(..=at);
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Whether the newest message in Claude Code's record (`tail`, whole JSON
/// lines) is its interrupt line for `turn` (its `promptId`, the turn
/// Sandhill knows from the prompt hook's `prompt_id`). Lines that aren't
/// messages (its settings, snapshots, a half-written last line) are passed
/// over; an ordinary reply or another turn's interrupt is not it.
pub fn interrupted(tail: &str, turn: &str) -> bool {
    let newest = tail.lines().rev().find_map(|line| {
        let entry: Value = serde_json::from_str(line).ok()?;
        matches!(entry["type"].as_str(), Some("user" | "assistant")).then_some(entry)
    });
    let Some(entry) = newest else {
        return false;
    };
    if entry["type"] != "user" || entry["promptId"].as_str() != Some(turn) {
        return false;
    }
    let content = &entry["message"]["content"];
    let says = |text: &str| text.starts_with(INTERRUPTED);
    match content {
        Value::String(text) => says(text),
        Value::Array(blocks) => blocks
            .iter()
            .any(|block| block["type"] == "text" && block["text"].as_str().is_some_and(says)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Claude Code 2.1.351's own lines after Stop during a step (the trial
    /// of 2026-12-16, `docs/design/ui/agent-stop-edit/stuck/trial/`): the
    /// step's result, then the interrupt line.
    const TRIAL: &str =
        include_str!("../../../../docs/design/ui/agent-stop-edit/stuck/trial/interrupt.jsonl");
    const TURN: &str = "d54c6ddf-ceba-4236-a102-34806c8427b8";

    #[test]
    fn the_trials_interrupt_ends_its_own_turn_only() {
        assert!(interrupted(TRIAL, TURN));
        assert!(!interrupted(TRIAL, "another-turn"));
        // Lines that aren't messages after it change nothing.
        let more = format!(
            "{TRIAL}{{\"type\":\"last-prompt\",\"leafUuid\":\"x\"}}\n{{\"type\":\"file-history-snapshot\"}}\n{{\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":\"half"
        );
        assert!(interrupted(&more, TURN));
    }

    #[test]
    fn an_ordinary_reply_or_a_later_message_is_not_an_interrupt() {
        let reply = format!(
            "{TRIAL}{{\"type\":\"assistant\",\"promptId\":\"{TURN}\",\"message\":{{\"role\":\"assistant\",\"content\":[{{\"type\":\"text\",\"text\":\"done\"}}]}}}}\n"
        );
        assert!(!interrupted(&reply, TURN));
        let next = format!(
            "{TRIAL}{{\"type\":\"user\",\"promptId\":\"next\",\"message\":{{\"role\":\"user\",\"content\":\"List every message\"}}}}\n"
        );
        assert!(!interrupted(&next, TURN));
        assert!(!interrupted(&next, "next"));
        assert!(!interrupted("", TURN));
    }

    #[test]
    fn an_interrupt_during_a_reply_is_one_too() {
        let line = format!(
            "{{\"type\":\"user\",\"promptId\":\"{TURN}\",\"message\":{{\"role\":\"user\",\"content\":[{{\"type\":\"text\",\"text\":\"[Request interrupted by user]\"}}]}}}}\n"
        );
        assert!(interrupted(&line, TURN));
    }

    #[test]
    fn only_a_lone_escape_or_ctrl_c_stops() {
        assert!(stops(b"\x1b"));
        assert!(stops(b"\x03"));
        assert!(!stops(b"\x1b[Z"));
        assert!(!stops(b"\x1b[A"));
        assert!(!stops(b"\x1b[<35;10;5M"));
        assert!(!stops(b"\x1b\x1b"));
        assert!(!stops(b"y"));
    }

    #[test]
    fn the_tail_starts_at_a_whole_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        let filler = "x".repeat(200);
        let mut text = String::new();
        while (text.len() as u64) < TAIL + 1000 {
            text.push_str(&format!("{{\"type\":\"system\",\"f\":\"{filler}\"}}\n"));
        }
        text.push_str(TRIAL);
        std::fs::write(&path, &text).unwrap();
        let tail = read_tail(&path).unwrap();
        assert!(tail.starts_with('{'));
        assert!(interrupted(&tail, TURN));
    }
}
