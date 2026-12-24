//! A Quarto page beside an agent's stand-in
//! (`docs/design/quarto-page-plan.md`, phase 3), on nsh's headless driver:
//! the stand-in calls Sandhill's real tools as a message tells it to, and
//! writes down what each answered.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::left::{self, LONG, Screen};

pub const PAGE: &str = "id:quarto-page";
const RUN: Duration = Duration::from_secs(60);

/// A document with a labelled chunk, others without and twins; the code of
/// its first two.
pub const COUNTS: &str =
    "#| label: counts\ncounts = {\"TP53\": 3, \"EGFR\": 8}\nprint(sum(counts.values()))";
pub const TOP: &str = "print(\"top:\", max(counts))";

pub const REPORT: &str = r##"---
title: "Gene counts"
jupyter: python3
---

# Counts

Counts of two genes, made up.

```{python}
#| label: counts
counts = {"TP53": 3, "EGFR": 8}
print(sum(counts.values()))
```

Between the chunks.

```{python}
print("top:", max(counts))
```

The same line twice.

```{python}
x = 1
```

```{python}
x = 1
```

## The end
"##;

/// A document of 60 chunks: `Text 5`, then `n5 = 5`.
pub fn long(language: &str) -> String {
    let part = |n| format!("Text {n}\n\n```{{{language}}}\nn{n} = {n}\n```\n\n");
    (1..=60).map(part).collect()
}

/// What a tool answered.
#[derive(Debug)]
pub struct Answer {
    pub text: String,
    pub error: bool,
}

pub struct Page {
    pub s: Screen,
    pub project: PathBuf,
    /// Where the stand-in is, with what it writes down.
    pub bin: PathBuf,
    /// How many answers were read.
    read: usize,
    pub serve: Child,
}

/// The app with `documents` in its project, the first one open, and `agent`
/// ("claude" or "codex") to talk to. `kernels` puts the kernels the
/// documents name into the home. `None`, saying why, without what it needs.
pub fn start(
    dir: &crate::common::TempDir,
    agent: &str,
    documents: &[(&str, &str)],
    kernels: impl FnOnce(&Path) -> Option<()>,
) -> Option<Page> {
    let Some(exe) = super::sandhilld() else {
        eprintln!("skipping: build sandhilld first");
        return None;
    };
    let root = dir.path().canonicalize().unwrap();
    let (home, project, bin) = (root.join("home"), root.join("project"), root.join("bin"));
    for folder in [&home, &project, &bin] {
        fs::create_dir_all(folder).unwrap();
    }
    let Some(python) = super::python_kernel(&home) else {
        eprintln!("skipping: no Python with ipykernel (SANDHILL_TEST_PYTHON or tests/.venv)");
        return None;
    };
    kernels(&home)?;
    if agent == "claude" {
        let source = include_str!("../fixtures/fake-claude-guide.py");
        crate::common::write_python_script(&bin.join(agent), &python, source);
    } else {
        super::fake_codex(&bin.join(agent), &python);
    }
    // Signed in, as Sandhill last saw it.
    let accounts = home.join(sandhill_proto::ACCOUNTS_PATH);
    fs::create_dir_all(&accounts).unwrap();
    let signed_in = serde_json::json!({(agent): {"signed_in": true}});
    fs::write(accounts.join("snapshots.json"), signed_in.to_string()).unwrap();
    fs::write(project.join("other.txt"), "nothing here\n").unwrap();
    for (name, text) in documents {
        fs::write(project.join(name), text).unwrap();
    }
    // Only this stand-in is found, never a real agent.
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let own = |name: &str| home.join(name).display().to_string();
    let (codex, claude) = (own("codex"), own("claude"));
    let env = [
        ("PATH", path.as_str()),
        ("CODEX_HOME", &codex),
        ("CLAUDE_CONFIG_DIR", &claude),
    ];
    let (mut s, serve) = left::start_with(dir, &root, &exe, &project, &env);
    s.say(&format!("open {}", documents[0].0));
    s.wait_for(PAGE);
    s.say(&format!("agent kind {agent}"));
    // Its code goes into the document, not the Console.
    s.wait_for("id:agent-code-target >> text:Console");
    s.app.press("id:agent-code-target").unwrap();
    s.wait_for("id:agent-code-target >> text:Code File");
    Some(Page {
        s,
        project,
        bin,
        read: 0,
        serve,
    })
}

impl Page {
    pub fn text(&mut self) -> String {
        self.s.doc().text
    }

    pub fn on_disk(&self, name: &str) -> String {
        fs::read_to_string(self.project.join(name)).unwrap()
    }

    /// The caret on `line`, `column` units in, by keys.
    pub fn go_to(&mut self, line: &str, column: usize) {
        let text = self.text();
        let row = text.lines().position(|l| l == line);
        let row = row.unwrap_or_else(|| panic!("no line {line:?} in {text}"));
        self.s.app.type_text(PAGE, "").unwrap();
        self.s.keys("mod+up", 1);
        self.s.keys("down", row);
        self.s.keys("right", column);
    }

    pub fn type_text(&mut self, text: &str) {
        self.s.app.type_text(PAGE, text).unwrap();
    }

    pub fn caret_line(&mut self) -> String {
        let doc = self.s.doc();
        doc.text.lines().nth(doc.line as usize).unwrap().to_owned()
    }

    /// `selector` shows within a run's time.
    pub fn ran(&mut self, selector: &str) {
        let found = self.s.app.wait_for_within(selector, RUN);
        found.unwrap_or_else(|err| panic!("{err}\n{:?}", self.s.app.screen().texts()));
    }

    pub fn gone(&mut self, selector: &str) {
        let gone = self.s.app.wait_for_gone(selector, LONG);
        gone.unwrap_or_else(|err| panic!("{err}\n{:?}", self.s.app.screen().texts()));
    }

    /// Waits until the page's text is `wanted`.
    pub fn becomes(&mut self, what: &str, wanted: &str) {
        let end = Instant::now() + LONG;
        loop {
            let text = self.text();
            if text == wanted {
                return;
            }
            assert!(
                Instant::now() < end,
                "{what}:\n{text}\n--- not:\n{wanted}\n{:?}",
                self.s.app.screen().texts()
            );
            self.s.app.wait(Duration::from_millis(100)).unwrap();
        }
    }

    /// Presses `selector` once it is there and stays, as a view made again
    /// a moment later would not hear it.
    pub fn press(&mut self, selector: &str) {
        self.s.wait_for(selector);
        self.s.app.wait(Duration::from_millis(300)).unwrap();
        self.s.app.press(selector).unwrap();
    }

    /// Closes the document `name`, as on disk or not; the card that asks
    /// about its kernel or unsaved text is answered with Close.
    pub fn close(&mut self, name: &str) {
        self.s.say(&format!("close-tab {name}"));
        self.s.app.wait(Duration::from_millis(300)).unwrap();
        self.s.say("close-answer discard");
        self.gone(&format!("id:close-{name}"));
    }

    /// `item` of the page's ⋯.
    pub fn choose(&mut self, item: &str) {
        self.press("id:jump-more");
        self.s.app.choose_menu_item(item).unwrap();
    }

    /// Sends `message` once the agent's last turn ended.
    pub fn say(&mut self, message: &str) {
        // The check aid makes a line break of `\n`: a tool's arguments keep
        // theirs.
        let message = message.replace("\\n", "\\u000a");
        self.s.say(&format!("agent draft {message}"));
        self.send();
    }

    fn send(&mut self) {
        let end = Instant::now() + LONG;
        loop {
            let said =
                super::document::check(&self.s.checks, &mut self.s.sent, "agent status", "agent: ");
            if said.ends_with("busy false") {
                break;
            }
            assert!(Instant::now() < end, "the agent's turn never ended: {said}");
            self.s.app.wait(Duration::from_millis(100)).unwrap();
        }
        self.s.say("agent send");
    }

    /// Has the stand-in call `tool`, and gives what it answered.
    pub fn call(&mut self, tool: &str, arguments: &Value) -> Answer {
        self.calls(&[(tool, arguments.clone())]).remove(0)
    }

    /// The same for several, in one turn, one after the other.
    pub fn calls(&mut self, asked: &[(&str, Value)]) -> Vec<Answer> {
        let calls = asked.iter().map(|(tool, with)| format!("{tool} {with}"));
        let message = calls.collect::<Vec<_>>().join(" | ");
        self.say(&format!("Page tool {message}"));
        let mut answers = Vec::new();
        for n in 0..asked.len() {
            if n > 0 {
                fs::write(self.bin.join("go-on"), "").unwrap();
            }
            answers.push(self.answer());
        }
        answers
    }

    /// `tool` changes nothing in report.qmd, and says why.
    pub fn refuses(&mut self, tool: &str, with: &Value, says: &[&str]) {
        let (text, disk) = (self.text(), self.on_disk("report.qmd"));
        let answer = self.call(tool, with);
        assert!(answer.error, "{tool} {with}: {}", answer.text);
        for part in says {
            assert!(answer.text.contains(part), "{part:?} in {}", answer.text);
        }
        assert_eq!(self.text(), text, "{tool} {with}");
        assert_eq!(self.on_disk("report.qmd"), disk);
    }

    /// Saves, and waits until `name` on disk is `wanted`.
    pub fn saves(&mut self, name: &str, wanted: &str) {
        self.s.keys("mod+s", 1);
        let end = Instant::now() + LONG;
        while self.on_disk(name) != wanted {
            assert!(Instant::now() < end, "never saved: {}", self.on_disk(name));
            self.s.app.wait(Duration::from_millis(100)).unwrap();
        }
    }

    /// The next answer a tool gave.
    pub fn answer(&mut self) -> Answer {
        let end = Instant::now() + RUN;
        loop {
            let all = fs::read_to_string(self.bin.join("answers.jsonl")).unwrap_or_default();
            // A line still being written has no end yet.
            let whole = all.rfind('\n').map_or("", |end| &all[..end]);
            if let Some(line) = whole.lines().nth(self.read) {
                self.read += 1;
                let said: Value = serde_json::from_str(line).unwrap();
                return Answer {
                    text: said["text"].as_str().unwrap().to_owned(),
                    error: said["error"] == true,
                };
            }
            assert!(Instant::now() < end, "no answer: {}", self.story());
            self.s.app.wait(Duration::from_millis(100)).unwrap();
        }
    }

    /// The conversations and the check aid's last lines, for a failure.
    fn story(&mut self) -> String {
        let (checks, sent) = (&self.s.checks, &mut self.s.sent);
        super::document::check(checks, sent, "agent state", "agent-state:");
        super::document::check(checks, sent, "agent status", "agent: ");
        super::document::check(checks, sent, "agent screen", "agent screen");
        let folders = fs::read_dir(self.project.with_file_name("state").join("terminals"));
        let files =
            folders.into_iter().flatten().flatten().flat_map(|folder| {
                ["chat.jsonl", "events.jsonl"].map(|name| folder.path().join(name))
            });
        let mut story: String = files
            .filter_map(|file| fs::read_to_string(file).ok())
            .collect();
        let log = fs::read_to_string(self.s.checks.join("log")).unwrap_or_default();
        let lines = log.lines().filter(|line| !line.starts_with("document:"));
        let lines: Vec<&str> = lines.collect();
        for line in &lines[lines.len().saturating_sub(40)..] {
            story += line;
            story.push('\n');
        }
        format!("{story}{:?}", self.s.app.screen().texts())
    }

    /// The messages the stand-in was sent, each as one JSON text.
    pub fn messages(&self) -> Vec<String> {
        let read = |name| fs::read_to_string(self.bin.join(name)).unwrap_or_default();
        let all = read("claude-guide-messages.jsonl") + &read("messages.jsonl");
        all.lines().map(str::to_owned).collect()
    }

    /// Waits for a message the stand-in was sent that holds all of `parts`.
    pub fn message(&mut self, parts: &[&str]) -> String {
        let end = Instant::now() + LONG;
        loop {
            let all = self.messages();
            let holds = |message: &&String| parts.iter().all(|part| message.contains(part));
            if let Some(message) = all.iter().find(holds) {
                return message.clone();
            }
            assert!(Instant::now() < end, "no message with {parts:?}: {all:#?}");
            self.s.app.wait(Duration::from_millis(100)).unwrap();
        }
    }

    /// What the agent changed, as the window keeps it.
    pub fn changes(&mut self) -> String {
        super::document::check(
            &self.s.checks,
            &mut self.s.sent,
            "agent cells state",
            " changes [",
        )
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = self.serve.kill();
        let _ = self.serve.wait();
    }
}
