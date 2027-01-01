//! The files Codex keeps of its threads.
//!
//! A thread is one file or several:
//! `sessions/<year>/<month>/<day>/rollout-<time>-<thread>.jsonl`, and after
//! each turn taken out (`thread/revert`) a new
//! `rollout-<time>-<thread>_<part>.jsonl`. Each new part says in its first
//! line which file it goes on from and how far (`history_base`), and holds
//! only what came after. A version made with `thread/fork` goes on from a file
//! of the conversation it comes from in the same way. So no file can stand in
//! for another, and Codex can open a thread only while every file that its
//! newest one goes on from is there, and as it was: with the newest put over
//! the first, it said "cycle detected" (2027-01-01). (Looked at with Codex
//! 0.180.0.)

use std::collections::HashSet;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;

/// Codex packs the files of older threads.
const PACKED: &str = ".zst";

/// The files of every thread in a Codex home.
pub struct CodexFiles(Vec<PathBuf>);

/// Whether Codex can open a thread from a file and those it goes on from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Whole {
    Yes,
    /// They can't be: one of them goes on from itself, is gone or too short.
    No,
    /// Sandhill can't tell, so Codex is asked.
    Unknown,
}

impl CodexFiles {
    pub fn of(codex: &Path) -> CodexFiles {
        let mut folders = vec![codex.join("sessions")];
        for _ in 0..3 {
            folders = folders.iter().flat_map(|f| entries(f)).collect();
            folders.retain(|path| path.is_dir());
        }
        // The threads of removed conversations.
        folders.push(codex.join("archived_sessions"));
        CodexFiles(folders.iter().flat_map(|f| entries(f)).collect())
    }

    /// The file of this name, packed or not.
    pub fn named(&self, name: &str) -> Option<&Path> {
        (self.0.iter())
            .find(|path| unpacked(&super::file_name(path)) == unpacked(name))
            .map(PathBuf::as_path)
    }

    /// The thread's newest file: the one that Codex goes on with.
    pub fn newest(&self, thread: &str) -> Option<&Path> {
        (self.0.iter())
            .filter_map(|path| Some((part(&super::file_name(path), thread)?, path)))
            .max_by(|(a, _), (b, _)| a.cmp(b))
            .map(|(_, path)| path.as_path())
    }

    /// Whether `file`, a file of `thread`, and all that it goes on from are
    /// there.
    pub fn whole(&self, file: &Path, thread: &str) -> Whole {
        let mut seen = HashSet::new();
        let mut file = file.to_path_buf();
        loop {
            if !seen.insert(file.clone()) {
                return Whole::No;
            }
            let Some(base) = base(&file) else {
                return Whole::Unknown;
            };
            let Some((id, length)) = base else {
                return Whole::Yes;
            };
            let Some(before) = self.by_id(&id) else {
                // A version's conversation may be archived in an account's
                // own folder; a thread's own first file lies with the others.
                return match id == thread {
                    true => Whole::No,
                    false => Whole::Unknown,
                };
            };
            if !is_packed(before) && super::len(before) < length {
                return Whole::No;
            }
            file = before.to_path_buf();
        }
    }

    /// The file that goes by `id`: a part's own, or its thread's for the first.
    fn by_id(&self, id: &str) -> Option<&Path> {
        (self.0.iter())
            .find(|path| {
                unpacked(&super::file_name(path))
                    .strip_suffix(".jsonl")
                    .and_then(|name| name.strip_suffix(id))
                    .is_some_and(|rest| rest.ends_with(['-', '_']))
            })
            .map(PathBuf::as_path)
    }
}

/// The part of `thread` that the file called `name` holds, if it is one of
/// its files: nothing for the first, else the part's id, which starts with
/// the time it was made, so that a later one is greater.
pub fn part(name: &str, thread: &str) -> Option<Option<String>> {
    let name = unpacked(name).strip_suffix(".jsonl")?;
    let of_thread = |name: &str| {
        (name.strip_suffix(thread)).is_some_and(|rest| rest.is_empty() || rest.ends_with('-'))
    };
    if of_thread(name) {
        return Some(None);
    }
    let (name, part) = name.rsplit_once('_')?;
    of_thread(name).then(|| Some(part.to_string()))
}

/// What `file` goes on from, by its first line: the id of the file before it
/// and how many of its bytes count. `None` when that can't be read.
fn base(file: &Path) -> Option<Option<(String, u64)>> {
    if is_packed(file) {
        return None;
    }
    let mut line = String::new();
    (BufReader::new(std::fs::File::open(file).ok()?).read_line(&mut line)).ok()?;
    let first: Value = serde_json::from_str(&line).ok()?;
    let base = &first["payload"]["history_base"];
    if base.is_null() {
        return Some(None);
    }
    let id = base["thread_id"].as_str()?.to_string();
    Some(Some((id, base["end_byte_offset"].as_u64().unwrap_or(0))))
}

pub fn is_packed(file: &Path) -> bool {
    super::file_name(file).ends_with(PACKED)
}

fn unpacked(name: &str) -> &str {
    name.strip_suffix(PACKED).unwrap_or(name)
}

fn entries(folder: &Path) -> Vec<PathBuf> {
    (std::fs::read_dir(folder).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const THREAD: &str = "01a289d4-db74-7700-a751-2742392e190b";

    fn name(part: &str) -> String {
        format!("rollout-2026-12-18T09-15-33-{THREAD}{part}.jsonl")
    }

    #[test]
    fn a_thread_has_a_first_file_and_parts() {
        assert_eq!(part(&name(""), THREAD), Some(None));
        assert_eq!(part(&name("_01b"), THREAD), Some(Some("01b".into())));
        assert_eq!(part(&format!("{}.zst", name("")), THREAD), Some(None));
        assert_eq!(part(&format!("{THREAD}.jsonl"), THREAD), Some(None));
        for other in [
            "rollout-1.jsonl",
            "",
            "_.jsonl",
            &name("0"),
            &name("")[..40],
        ] {
            assert_eq!(part(other, THREAD), None, "{other}");
        }
    }

    #[test]
    fn a_thread_opens_while_every_file_before_its_newest_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let day = dir.path().join("sessions/2026/12/18");
        let archived = dir.path().join("archived_sessions");
        for folder in [&day, &archived] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let first_line = |base: Value| {
            json!({"type": "session_meta", "payload": {"history_base": base}}).to_string() + "\n"
        };
        let from = |id: &str, bytes: u64| {
            first_line(
                json!({"thread_id": id, "end_ordinal_exclusive": 1, "end_byte_offset": bytes}),
            )
        };
        let first = first_line(Value::Null);
        let all = first.len() as u64;
        let of = |thread: &str| {
            let files = CodexFiles::of(dir.path());
            let newest = files.newest(thread).map(Path::to_path_buf);
            newest.map(|file| (super::super::file_name(&file), files.whole(&file, thread)))
        };
        assert_eq!(of(THREAD), None);
        std::fs::write(day.join(name("")), &first).unwrap();
        assert_eq!(of(THREAD), Some((name(""), Whole::Yes)));
        std::fs::write(day.join(name("_01b")), from(THREAD, all)).unwrap();
        std::fs::write(day.join(name("_01c")), from("01b", 1)).unwrap();
        assert_eq!(of(THREAD), Some((name("_01c"), Whole::Yes)));

        // A version goes on from a file of another thread, archived or not.
        let version = "rollout-2026-12-19T09-15-33-01d.jsonl";
        std::fs::write(day.join(version), from("01b", 1)).unwrap();
        assert_eq!(of("01d"), Some((version.into(), Whole::Yes)));
        for part in ["", "_01b", "_01c"] {
            std::fs::rename(day.join(name(part)), archived.join(name(part))).unwrap();
        }
        assert_eq!(of("01d"), Some((version.into(), Whole::Yes)));
        assert_eq!(of(THREAD), Some((name("_01c"), Whole::Yes)));

        // One that is too short, or that goes on from itself as Juanjose's
        // did, is no use, and nor is a thread without its first file.
        std::fs::write(archived.join(name("")), &first[..first.len() - 1]).unwrap();
        assert_eq!(of(THREAD).unwrap().1, Whole::No);
        std::fs::write(archived.join(name("")), from(THREAD, 1)).unwrap();
        assert_eq!(of(THREAD).unwrap().1, Whole::No);
        std::fs::remove_file(archived.join(name(""))).unwrap();
        assert_eq!(of(THREAD).unwrap().1, Whole::No);
        // Codex reads what Sandhill can't: packed files, and a version's
        // conversation kept elsewhere.
        std::fs::write(archived.join(name("") + ".zst"), "packed").unwrap();
        assert_eq!(of(THREAD).unwrap().1, Whole::Unknown);
        std::fs::remove_file(archived.join(name("_01b"))).unwrap();
        assert_eq!(of("01d").unwrap().1, Whole::Unknown);
    }
}
