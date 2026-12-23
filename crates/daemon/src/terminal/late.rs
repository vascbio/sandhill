//! What came of an agent's Guide run after the agent stopped waiting for it
//! (`docs/decisions/agents.md`, Juanjose, 2026-12-13): kept in the
//! terminal's folder, so in its own conversation, whatever the window does
//! meanwhile, and told with the next message there, once.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result};
use sandhill_proto::ChatEntry;
use serde_json::Value;

const FOLDER: &str = "guide-results";

/// Keeps `result` for the next message in the terminal in `dir`.
pub fn keep(dir: &Path, result: &Value) -> Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    // Oldest first by name, also within a millisecond.
    let at = crate::journal::now_ms();
    let name = format!("{at:014}-{:08}", NEXT.fetch_add(1, Ordering::Relaxed));
    keep_as(dir, &name, result)
}

/// The same under a name of its own, which starts with the time: kept
/// again, it is there once.
pub fn keep_as(dir: &Path, name: &str, result: &Value) -> Result<()> {
    let folder = dir.join(FOLDER);
    // Never makes the folder of a conversation that is gone.
    if !folder.is_dir() {
        std::fs::create_dir(&folder).context("The conversation is gone.")?;
    }
    let written = folder.join(format!("{name}.part"));
    std::fs::write(&written, result.to_string())?;
    std::fs::rename(&written, folder.join(format!("{name}.json")))?;
    Ok(())
}

/// The results kept in `dir`, oldest first, each with its file, which goes
/// once the message has gone ([`told`]).
pub fn kept(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join(FOLDER))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "json"))
        .collect();
    files.sort();
    files
        .into_iter()
        .filter_map(|file| Some((file.clone(), std::fs::read_to_string(&file).ok()?)))
        .collect()
}

/// The message with these results went: they are not told again.
pub fn told(files: &[PathBuf]) {
    for file in files {
        if let Err(err) = std::fs::remove_file(file) {
            tracing::warn!("a Guide result that was told is still kept: {err}");
        }
    }
}

/// Whether the turn that asked is over, from the conversation's `entries`;
/// `asked` is the `seq` its next entry had then. An agent stopped in its
/// turn may leave the call open, with nobody waiting for the answer.
pub fn turn_over(entries: &[ChatEntry], asked: u64) -> bool {
    let kind = |entry: &ChatEntry, kind: &str| entry.event["kind"] == kind;
    let turn = |entry: &ChatEntry| entry.event["turn"].as_str().map(str::to_owned);
    let ended = |id: &Option<String>, before: u64| {
        entries
            .iter()
            .any(|entry| entry.seq < before && kind(entry, "stop") && turn(entry) == *id)
    };
    let mut prompts = entries.iter().filter(|entry| kind(entry, "prompt"));
    // Codex's message is written once its turn has started, which can be
    // just after the turn's first call.
    let asking = prompts
        .clone()
        .rfind(|entry| entry.seq < asked)
        .map(turn)
        .filter(|id| !ended(id, asked))
        .or_else(|| prompts.find(|entry| entry.seq >= asked).map(turn));
    asking.is_some_and(|id| id.is_some() && ended(&id, u64::MAX))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn results_wait_in_their_own_conversation_until_told() {
        let root = tempfile::tempdir().unwrap();
        let (one, other) = (root.path().join("one"), root.path().join("other"));
        std::fs::create_dir(&one).unwrap();
        std::fs::create_dir(&other).unwrap();
        for n in 0..12 {
            keep(&one, &json!({"n": n})).unwrap();
        }
        assert!(kept(&other).is_empty());
        let (files, results): (Vec<_>, Vec<_>) = kept(&one).into_iter().unzip();
        let expected: Vec<String> = (0..12).map(|n| json!({"n": n}).to_string()).collect();
        assert_eq!(results, expected);
        // One that comes while the message goes waits for the next, and is
        // there once, though it is kept twice.
        for _ in 0..2 {
            keep_as(&one, "00000000000001-card-0", &json!({"n": 12})).unwrap();
        }
        told(&files);
        let left: Vec<String> = kept(&one).into_iter().map(|(_, text)| text).collect();
        assert_eq!(left, [json!({"n": 12}).to_string()]);
        // A conversation that was deleted gets none, and no folder.
        let gone = root.path().join("gone");
        assert!(keep(&gone, &json!({})).is_err());
        assert!(!gone.exists());
    }

    #[test]
    fn a_turn_is_over_once_it_says_so_and_no_sooner() {
        let chat = |events: &[(&str, &str)]| -> Vec<ChatEntry> {
            let entry = |(seq, (kind, turn)): (usize, &(&str, &str))| ChatEntry {
                seq: seq as u64,
                event: json!({"kind": kind, "turn": turn}),
            };
            events.iter().enumerate().map(entry).collect()
        };
        let asked = [
            ("prompt", "a"),
            ("stop", "a"),
            ("prompt", "b"),
            ("step", "b"),
        ];
        assert!(!turn_over(&chat(&asked), 4), "the turn goes on");
        // The stop of the turn before can be written late.
        let late = [
            ("prompt", "a"),
            ("prompt", "b"),
            ("step", "b"),
            ("stop", "a"),
        ];
        assert!(!turn_over(&chat(&late), 3));
        let stopped = [
            ("prompt", "b"),
            ("step", "b"),
            ("stop", "b"),
            ("prompt", "c"),
        ];
        assert!(turn_over(&chat(&stopped), 2));
        // Codex's message, written after its turn's first call.
        let early = [("prompt", "a"), ("stop", "a"), ("prompt", "b")];
        assert!(!turn_over(&chat(&early), 2));
        assert!(turn_over(
            &chat(&[early.as_slice(), &[("stop", "b")]].concat()),
            2
        ));
        assert!(!turn_over(&[], 0));
    }
}
