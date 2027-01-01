//! The shown document's editor as the check aid (`app/src/checks.rs`) reports
//! it, for a test that sets `SANDHILL_CHECKS`: its caret, its scroll, whether
//! it can undo, whether it is unsaved, and its text.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

/// Sends the check aid a command and returns its answer: the `n`th line
/// containing `answer` for the `n`th time `command` is sent.
pub fn check(checks: &Path, sent: &mut String, command: &str, answer: &str) -> String {
    sent.push_str(command);
    sent.push('\n');
    fs::write(checks.join("commands"), sent.as_bytes()).unwrap();
    let asked = sent.lines().filter(|l| *l == command).count();
    let log = checks.join("log");
    for _ in 0..600 {
        let text = fs::read_to_string(&log).unwrap_or_default();
        let answers: Vec<&str> = text.lines().filter(|l| l.contains(answer)).collect();
        if answers.len() >= asked {
            return answers[asked - 1].to_string();
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!(
        "the check aid never said {answer:?}: {}",
        fs::read_to_string(&log).unwrap_or_default()
    );
}

/// The shown script's editor as the check aid reports it.
pub struct Doc {
    pub line: u32,
    pub column: u32,
    pub scroll: f32,
    pub undo: bool,
    pub dirty: bool,
    /// It has the keyboard.
    pub keyboard: bool,
    pub text: String,
}

pub fn field<'a>(said: &'a str, name: &str) -> &'a str {
    let start = said.find(&format!(" {name}=")).unwrap() + name.len() + 2;
    let rest = &said[start..];
    rest.split(' ').next().unwrap()
}

pub fn document(checks: &Path, sent: &mut String) -> Doc {
    let said = check(checks, sent, "document", "document:");
    let (line, column) = field(&said, "caret").split_once(':').unwrap();
    let quoted = &said[said.find(" text=").unwrap() + 6..];
    Doc {
        line: line.parse().unwrap(),
        column: column.parse().unwrap(),
        scroll: field(&said, "scroll").parse().unwrap(),
        undo: field(&said, "undo") == "true",
        dirty: field(&said, "dirty") == "true",
        keyboard: field(&said, "keyboard") == "true",
        text: serde_json::from_str(quoted).unwrap(),
    }
}

/// Asks the check aid until the editor holds `wanted`, for at most 10
/// seconds (the check runs once a second).
pub fn document_until(
    checks: &Path,
    sent: &mut String,
    what: &str,
    wanted: impl Fn(&Doc) -> bool,
) -> Doc {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let doc = document(checks, sent);
        if wanted(&doc) {
            return doc;
        }
        assert!(
            Instant::now() < end,
            "{what}: the editor holds {:?}",
            doc.text
        );
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Writes `text` to `path` modified later than any write before, so a
/// write in the same millisecond as the last still reads as a change.
pub fn write_later(path: &Path, text: &str, at: &mut SystemTime) {
    fs::write(path, text).unwrap();
    *at += Duration::from_secs(5);
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(*at)
        .unwrap();
}

/// Whether the file's tab is marked unsaved.
pub fn unsaved(checks: &Path, sent: &mut String, rel: &str) -> bool {
    check(checks, sent, "file-tabs", "file-tabs:").contains(&format!("{rel} (unsaved)"))
}
