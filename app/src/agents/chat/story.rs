//! A turn's work as a short story (Juanjose, 2026-11-26;
//! `docs/design/look-refresh-plan.md`, idea A): each step in plain words,
//! past tense once done ("Read counts.csv and samples.csv", "Edited
//! analysis.qmd +12 −3", "Ran DESeq2 in the Console · 41s"), "-ing" while
//! it runs; reads in a row joined into one line; the lines an edit added
//! and removed counted by comparing lines (`similar`). A step the app can't
//! word keeps its tool's name.
//!
//! What an edit replaced comes from the agent's own account when it gives
//! one (Claude Code's hunks, numbered from the file, and a cell's earlier
//! source), else from file history: the version kept last before the step
//! began ([`Earlier`]). With neither, a new text counts as all added.

use std::borrow::Cow;

use sandhill_daemon::{
    cells::chunks::read_as, mcp::IMAGE_SIZE_META_KEY, outputs::ImageDisplaySize,
};
use serde_json::{Value, json};
use similar::{ChangeTag, TextDiff};

use super::step_details::{base_name, display_name, s, step_view};
use super::{Step, StepStatus, WorkPart, content_text};

/// Runs shorter than this show no duration.
pub const SHOWN_FROM_MS: i64 = 1000;

/// How a line of the story shows its step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Done,
    Running,
    /// Waiting for the user's answer.
    Waiting,
    Failed,
}

/// One line of a turn's story.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    /// A step, or reads in a row joined: their keys and steps.
    Step {
        keys: Vec<String>,
        steps: Vec<Step>,
        mark: Mark,
        text: String,
        /// The lines it changed, file by file ([`total`] adds them up).
        changes: Vec<Change>,
        /// How long it took (or has run), when it is a run of code.
        ms: Option<i64>,
    },
    /// What the agent said between its steps.
    Reply { key: String, text: String },
}

/// The story of a turn's work, `now_ms` the time for steps still running.
pub fn lines(parts: &[WorkPart], now_ms: i64) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    for part in parts {
        match part {
            WorkPart::Reply { key, text } => out.push(Line::Reply {
                key: key.clone(),
                text: text.clone(),
            }),
            WorkPart::Step { key, step } => {
                let mark = mark(step);
                let read = reads(step);
                // A read joins the reads just before it, while all are done.
                if let (Some(names), Mark::Done) = (&read, mark)
                    && let Some(Line::Step {
                        keys,
                        steps,
                        mark: Mark::Done,
                        text,
                        ..
                    }) = out.last_mut()
                    && let Some(mut joined) = steps
                        .iter()
                        .map(reads)
                        .collect::<Option<Vec<Vec<String>>>>()
                        .map(|all| all.concat())
                {
                    joined.extend(names.iter().cloned());
                    keys.push(key.clone());
                    steps.push(step.clone());
                    *text = format!("Read {}", names_list(&joined));
                    continue;
                }
                let text = words(step, mark);
                let changes = changes(step).into_iter().map(|(_, c)| c).collect();
                let ms = runs_code(step)
                    .then(|| match mark {
                        Mark::Running => step.at_ms.map(|at| (now_ms - at).max(0)),
                        _ => step.took_ms(),
                    })
                    .flatten()
                    .filter(|ms| *ms >= SHOWN_FROM_MS);
                out.push(Line::Step {
                    keys: vec![key.clone()],
                    steps: vec![step.clone()],
                    mark,
                    text,
                    changes,
                    ms,
                });
            }
        }
    }
    out
}

fn mark(step: &Step) -> Mark {
    if step.ask.as_ref().is_some_and(|ask| ask.answer.is_none())
        && matches!(step.status, StepStatus::Run | StepStatus::Wait)
    {
        return Mark::Waiting;
    }
    match step.status {
        StepStatus::Run => Mark::Running,
        StepStatus::Wait => Mark::Waiting,
        StepStatus::Done => Mark::Done,
        StepStatus::Fail | StepStatus::Deny | StepStatus::Cancel => Mark::Failed,
    }
}

/// "a", "a and b", "a, b and c", "a, b and 3 other files".
fn names_list(names: &[String]) -> String {
    match names {
        [] => "files".into(),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        [a, b, c] => format!("{a}, {b} and {c}"),
        [a, b, rest @ ..] => format!("{a}, {b} and {} other files", rest.len()),
    }
}

/// The files a step only read: Claude Code's Read, or a command Codex
/// says only reads ("Read app.R, Read data.csv").
fn reads(step: &Step) -> Option<Vec<String>> {
    match step.tool.as_str() {
        "Read" => Some(vec![base_name(step.input["file_path"].as_str()?)]),
        "Bash" => {
            let description = step.input["description"].as_str()?;
            description
                .split(", ")
                .map(|part| part.strip_prefix("Read ").map(base_name))
                .collect()
        }
        _ => None,
    }
}

/// Whether a step runs code (its duration is worth showing).
pub fn runs_code(step: &Step) -> bool {
    matches!(step.tool.as_str(), "Bash")
        || step
            .tool
            .strip_prefix("mcp__sandhill__")
            .is_some_and(|name| {
                matches!(
                    name,
                    "run_code" | "add_cell" | "edit_cell" | "run_cell" | "run_file"
                )
            })
}

/// What kind of work a step did, for its mark and the turn's circles
/// (Juanjose, 2026-12-18, Q1472, Q1478, after KokonutUI): reading, running
/// code, the web, editing, a thought, or anything else (a question, a
/// plan, the to-do list, a tool the app can't word), which keeps the done
/// tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Read,
    Run,
    Web,
    Edit,
    Thought,
    Other,
}

/// The kind of work `step` did.
pub fn kind(step: &Step) -> Kind {
    tool_kind(&step.tool, &step.input)
}

/// The kind of work a call of `tool` with `input` does (a step, or what an
/// approval asks to do).
pub fn tool_kind(tool: &str, input: &Value) -> Kind {
    match tool {
        "reasoning" => Kind::Thought,
        "WebSearch" | "WebFetch" => Kind::Web,
        "apply_patch" | "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => Kind::Edit,
        "Read" | "Grep" | "Glob" | "LS" | "view_image" => Kind::Read,
        "Bash" if looks_up(input) => Kind::Read,
        "Bash" => Kind::Run,
        tool => match tool.strip_prefix("mcp__sandhill__") {
            Some("add_cell" | "edit_cell" | "delete_cell") => Kind::Edit,
            Some("run_code" | "run_cell" | "run_file") => Kind::Run,
            _ => Kind::Other,
        },
    }
}

/// A command that only reads, lists or searches, as its description says
/// (Codex's own actions, "Read app.R, List files in data"; Claude Code's
/// words).
fn looks_up(input: &Value) -> bool {
    input["description"].as_str().is_some_and(|said| {
        !said.is_empty()
            && said.split(", ").all(|part| {
                ["Read ", "List files", "Search"]
                    .iter()
                    .any(|verb| part.starts_with(verb))
            })
    })
}

/// The kinds of work in `parts`, in the order the turn first did each.
pub fn kinds(parts: &[WorkPart]) -> Vec<Kind> {
    let mut seen = Vec::new();
    for part in parts {
        if let WorkPart::Step { step, .. } = part {
            let kind = kind(step);
            if !seen.contains(&kind) {
                seen.push(kind);
            }
        }
    }
    seen
}

/// A failed command's last lines, shown under its line (Juanjose,
/// 2026-12-18, Q1476): each with its number in what the command printed,
/// and how many lines it printed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailedLines {
    pub lines: Vec<(usize, String)>,
    pub total: usize,
}

/// The last `most` lines a failed command printed (its error, or what it
/// printed when it has none), blank lines at its end left out. None for a
/// step that isn't a command, or that printed nothing: Sandhill's own
/// "Failed", "Stopped" and "Exit code 2" aren't what it printed.
pub fn failed_lines(step: &Step, most: usize) -> Option<FailedLines> {
    if kind(step) != Kind::Run || step.status != StepStatus::Fail || most == 0 {
        return None;
    }
    let printed = match &step.error {
        Some(error) => Cow::Borrowed(error.as_str()),
        None => {
            let output = step.output.as_ref()?;
            let parts: Vec<&str> = [&output["stdout"], &output["stderr"]]
                .into_iter()
                .filter_map(|part| part.as_str().filter(|text| !text.is_empty()))
                .collect();
            if parts.is_empty() {
                Cow::Owned(content_text(output))
            } else {
                Cow::Owned(parts.join("\n"))
            }
        }
    };
    let said_by_sandhill = |text: &str| {
        matches!(text, "Failed" | "Stopped")
            || text
                .strip_prefix("Exit code ")
                .is_some_and(|code| code.parse::<i64>().is_ok())
    };
    let printed = printed.trim_end();
    if printed.trim().is_empty() || said_by_sandhill(printed.trim()) {
        return None;
    }
    let all: Vec<&str> = printed.lines().collect();
    let total = all.len();
    let from = total.saturating_sub(most);
    Some(FailedLines {
        lines: all[from..]
            .iter()
            .enumerate()
            .map(|(at, line)| (from + at + 1, (*line).to_owned()))
            .collect(),
        total,
    })
}

/// A step's words parted after its verb, for their colours (Juanjose,
/// 2026-12-18, Q1472: the verb darker, the rest lighter): "Ran" and
/// " Rscript fit.R"; "Searched the web" and " for “GSE52778”". Together
/// they are the words as they were.
pub fn verb_and_rest(words: &str) -> (&str, &str) {
    const PHRASES: &[&str] = &[
        "Searched the web",
        "Searching the web",
        "Listed files",
        "Listing files",
        "Looked for",
        "Looking for",
    ];
    let at = PHRASES
        .iter()
        .find(|phrase| {
            words
                .strip_prefix(**phrase)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        })
        .map(|phrase| phrase.len())
        .or_else(|| words.find(' '))
        .unwrap_or(words.len());
    words.split_at(at)
}

/// The step's line in words.
fn words(step: &Step, mark: Mark) -> String {
    if mark == Mark::Waiting {
        return "Waiting for you".into();
    }
    let past = mark != Mark::Running;
    let input = &step.input;
    let tense = |sentence: &str| tensed(sentence, past);
    let name = |key: &str| base_name(input[key].as_str().unwrap_or_default());
    let view = step_view(&step.tool, input, step.output.as_ref(), None);
    match step.tool.as_str() {
        "Read" => tense(&format!("Read {}", name("file_path"))),
        "Bash" => match s(&input["description"]).filter(|d| !d.is_empty()) {
            Some(description) => tense(&description),
            None => tense(&command_words(
                input["command"].as_str().unwrap_or_default(),
            )),
        },
        "Edit" | "MultiEdit" => tense(&format!("Edit {}", name("file_path"))),
        "Write" => tense(&format!("Write {}", name("file_path"))),
        "NotebookEdit" => tense(&format!("Edit {}", name("notebook_path"))),
        "apply_patch" => tense(&view.desc),
        "Grep" => tense(&view.desc),
        "Glob" => tense(&format!(
            "Look for {}",
            input["pattern"].as_str().unwrap_or("files")
        )),
        "WebSearch" => tense(&format!(
            "Search the web for “{}”",
            input["query"].as_str().unwrap_or_default()
        )),
        "WebFetch" => tense(&format!(
            "Read {}",
            input["url"].as_str().unwrap_or("a web page")
        )),
        "TodoWrite" => tense("Update the to-do list"),
        "ExitPlanMode" => tense("Share a plan"),
        // One question in its words; several as "Asked 3 questions" (they
        // read "Asked “Ask 3 questions”" until 2026-12-13).
        "AskUserQuestion" if input["questions"].as_array().is_some_and(|q| q.len() > 1) => {
            tense(&view.desc)
        }
        "AskUserQuestion" => tense(&format!("Ask “{}”", view.desc)),
        "view_image" => tense(&format!("Look at {}", name("path"))),
        // Its summary of what it thinks, as it wrote it.
        "reasoning" => view.desc.clone(),
        "Task" | "Agent" if !view.desc.is_empty() => tense(&view.desc),
        tool => match tool.strip_prefix("mcp__sandhill__") {
            Some("run_code") => match s(&input["description"]).filter(|d| !d.is_empty()) {
                Some(description) => tense(&description),
                None => tense(&format!(
                    "Run {} code",
                    language(input).unwrap_or_else(|| "the".into())
                )),
            },
            Some("add_cell") => tense(&format!(
                "Add a cell to {}",
                view.file
                    .as_deref()
                    .map(base_name)
                    .unwrap_or("the document".into())
            )),
            Some("edit_cell") => tense(&format!(
                "Edit {} in {}",
                input["cell"].as_str().unwrap_or("a cell"),
                view.file
                    .as_deref()
                    .map(base_name)
                    .unwrap_or("the document".into())
            )),
            Some("delete_cell") if view.file.is_some() => tense(&format!(
                "Delete {} from {}",
                input["cell"].as_str().unwrap_or("a cell"),
                base_name(view.file.as_deref().unwrap_or_default()),
            )),
            Some(_) if !view.desc.is_empty() => tense(&view.desc),
            // Not one the app can word: the tool's name, and what it says.
            _ => {
                let name = display_name(tool);
                if view.desc.is_empty() {
                    name
                } else {
                    format!("{name}  {}", view.desc)
                }
            }
        },
    }
}

fn language(input: &Value) -> Option<String> {
    input["language"]
        .as_str()
        .map(super::step_details::language_name)
}

/// The most characters of a command a step's line tells; the whole
/// command is in its details (Juanjose, 2026-12-13, Q1298).
pub const COMMAND_WORDS: usize = 48;

/// A command the agent ran without describing it, as an instruction
/// ("Run R code", "Run sed -n 1,20p counts.csv"): code given inline to R or
/// Python is told as that code; any other command by its first line, cut
/// after its first words with "…" when it is long or goes on.
pub fn command_words(command: &str) -> String {
    let mut lines = command
        .trim()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or_default();
    let more = lines.next().is_some();
    let words: Vec<&str> = first.split_whitespace().collect();
    let program = words
        .first()
        .map(|w| w.rsplit('/').next().unwrap_or(w))
        .unwrap_or_default();
    let has = |flag: &str| words.iter().skip(1).any(|w| *w == flag);
    let python = program == "python"
        || program
            .strip_prefix("python3")
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
    if matches!(program, "Rscript" | "R") && has("-e") {
        return "Run R code".into();
    }
    if python && has("-c") {
        return "Run Python code".into();
    }
    let chars = first.chars().count();
    if chars <= COMMAND_WORDS && !more {
        return format!("Run {first}");
    }
    // Cut at the last space that keeps it short, else in the word.
    let head: String = first.chars().take(COMMAND_WORDS).collect();
    let cut = match head.rfind(' ') {
        Some(at) if chars > COMMAND_WORDS && at >= COMMAND_WORDS / 2 => &head[..at],
        _ => head.as_str(),
    };
    format!("Run {} …", cut.trim_end())
}

/// `sentence`, an instruction ("Run the tests"), told as done ("Ran the
/// tests") or as going on ("Running the tests"). A sentence that doesn't
/// start with a verb this knows is left as it is.
pub fn tensed(sentence: &str, past: bool) -> String {
    let (verb, rest) = sentence.split_once(' ').unwrap_or((sentence, ""));
    let Some((done, going)) = VERBS
        .iter()
        .find(|(v, _, _)| v.eq_ignore_ascii_case(verb))
        .map(|(_, done, going)| (*done, *going))
    else {
        return sentence.to_string();
    };
    let word = if past { done } else { going };
    if rest.is_empty() {
        word.to_string()
    } else {
        format!("{word} {rest}")
    }
}

/// Instructions agents start their steps with: the verb, done, going on.
const VERBS: &[(&str, &str, &str)] = &[
    ("Add", "Added", "Adding"),
    ("Analyse", "Analysed", "Analysing"),
    ("Analyze", "Analyzed", "Analyzing"),
    ("Ask", "Asked", "Asking"),
    ("Build", "Built", "Building"),
    ("Calculate", "Calculated", "Calculating"),
    ("Change", "Changed", "Changing"),
    ("Check", "Checked", "Checking"),
    ("Compare", "Compared", "Comparing"),
    ("Compute", "Computed", "Computing"),
    ("Copy", "Copied", "Copying"),
    ("Count", "Counted", "Counting"),
    ("Create", "Created", "Creating"),
    ("Delete", "Deleted", "Deleting"),
    ("Download", "Downloaded", "Downloading"),
    ("Edit", "Edited", "Editing"),
    ("Explore", "Explored", "Exploring"),
    ("Extract", "Extracted", "Extracting"),
    ("Find", "Found", "Finding"),
    ("Fit", "Fitted", "Fitting"),
    ("Get", "Got", "Getting"),
    ("Inspect", "Inspected", "Inspecting"),
    ("Install", "Installed", "Installing"),
    ("List", "Listed", "Listing"),
    ("Load", "Loaded", "Loading"),
    ("Look", "Looked", "Looking"),
    ("Make", "Made", "Making"),
    ("Move", "Moved", "Moving"),
    ("Open", "Opened", "Opening"),
    ("Plot", "Plotted", "Plotting"),
    ("Print", "Printed", "Printing"),
    ("Read", "Read", "Reading"),
    ("Remove", "Removed", "Removing"),
    ("Rename", "Renamed", "Renaming"),
    ("Run", "Ran", "Running"),
    ("Save", "Saved", "Saving"),
    ("Search", "Searched", "Searching"),
    ("See", "Saw", "Seeing"),
    ("Set", "Set", "Setting"),
    ("Share", "Shared", "Sharing"),
    ("Show", "Showed", "Showing"),
    ("Start", "Started", "Starting"),
    ("Stop", "Stopped", "Stopping"),
    ("Suggest", "Suggested", "Suggesting"),
    ("Summarise", "Summarised", "Summarising"),
    ("Summarize", "Summarized", "Summarizing"),
    ("Test", "Tested", "Testing"),
    ("Update", "Updated", "Updating"),
    ("Use", "Used", "Using"),
    ("Verify", "Verified", "Verifying"),
    ("View", "Viewed", "Viewing"),
    ("Write", "Wrote", "Writing"),
];

/// The lines changes added and removed together: nothing while one still
/// waits for file history ([`Change::known`]), or when one can't say.
pub fn total(changes: &[Change]) -> (Option<usize>, Option<usize>) {
    if changes.is_empty() || changes.iter().any(|c| c.earlier.is_some()) {
        return (None, None);
    }
    (
        changes.iter().map(|c| c.added).sum(),
        changes.iter().map(|c| c.removed).sum(),
    )
}

/// The lines added and removed between `old` and `new`.
pub fn line_changes(old: &str, new: &str) -> (usize, usize) {
    let (old, new) = (ended(old), ended(new));
    let diff = TextDiff::from_lines(old.as_ref(), new.as_ref());
    diff.iter_all_changes()
        .fold((0, 0), |(added, removed), change| match change.tag() {
            ChangeTag::Insert => (added + 1, removed),
            ChangeTag::Delete => (added, removed + 1),
            ChangeTag::Equal => (added, removed),
        })
}

/// `text` ending with a line break, so "x = 1" and "x = 1\n" count as the
/// same line: a cell's code is kept with or without one.
fn ended(text: &str) -> Cow<'_, str> {
    if text.is_empty() || text.ends_with('\n') {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(format!("{text}\n"))
    }
}

/// The plots a step made: the images its result carries, each with the
/// run it came from ("Run ID: …" in Sandhill's run tools).
pub fn plots(step: &Step) -> Vec<MadePlot> {
    let Some(output) = &step.output else {
        return Vec::new();
    };
    let items: Vec<&Value> = match output {
        Value::Array(items) => items.iter().collect(),
        Value::Object(map) => map
            .get("content")
            .and_then(Value::as_array)
            .map(|items| items.iter().collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let text = content_text(output);
    let run = text.lines().find_map(|line| {
        line.trim()
            .strip_prefix("Run ID: ")
            .map(|id| id.trim().to_string())
    });
    items
        .into_iter()
        .filter(|item| item["type"] == "image")
        .filter_map(|item| {
            let mime = item["mimeType"].as_str().unwrap_or("image/png");
            Some(MadePlot {
                run: run.clone(),
                data: item["data"].as_str()?.to_string(),
                mime: mime.to_string(),
                display_size: ImageDisplaySize::from_metadata(
                    &item["_meta"][IMAGE_SIZE_META_KEY],
                    mime,
                ),
            })
        })
        .collect()
}

/// A plot a turn made, as its step's result carries it.
#[derive(Debug, Clone, PartialEq)]
pub struct MadePlot {
    /// The run that made it, which the plot window finds it by.
    pub run: Option<String>,
    /// The image, base64.
    pub data: String,
    pub mime: String,
    pub display_size: ImageDisplaySize,
}

/// The lines one step changed in one file: how many it added and removed
/// (when known) and the changes as unified hunks, for Review.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub added: Option<usize>,
    pub removed: Option<usize>,
    /// Its hunks, `@@ … @@` and lines, as `git diff` writes them.
    pub diff: String,
    /// What it replaced, when only file history can say, and the text the
    /// step wrote there. Until [`Change::known`], it shows no counts.
    pub earlier: Option<(Earlier, String)>,
    /// The step made the file (Claude Code's `Write` of a new file, Codex's
    /// added file): taking its turn out sends the file to the Trash
    /// (`agents::take_out`).
    pub made: bool,
    /// A cell Sandhill's `delete_cell` took away. The turn's card and
    /// Review show it; taking the turn back doesn't bring it back
    /// ([`MadeFile::to_put_back`]).
    pub gone: bool,
}

/// What a step replaced, to look up in file history: the file (or one of
/// its cells) as kept last before the step began.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Earlier {
    /// As the agent gave it (absolute, or from the project).
    pub path: String,
    /// When the step began: a version kept from then on may be its own.
    pub before_ms: i64,
    /// The cell, for a cell's edit; else the whole file.
    pub cell: Option<String>,
}

impl Change {
    /// Every line of `text` added (`+`) or removed (`-`).
    fn whole(text: &str, sign: char, cell: Option<&str>) -> Change {
        let lines: Vec<&str> = text.lines().collect();
        let n = lines.len();
        Change {
            added: Some(if sign == '+' { n } else { 0 }),
            removed: Some(if sign == '-' { n } else { 0 }),
            diff: whole(&lines, sign, cell),
            earlier: None,
            made: false,
            gone: false,
        }
    }

    /// `old` replaced by `new`.
    fn between(old: &str, new: &str, cell: Option<&str>) -> Change {
        let (added, removed) = line_changes(old, new);
        Change {
            added: Some(added),
            removed: Some(removed),
            diff: unified(old, new, cell, 3),
            earlier: None,
            made: false,
            gone: false,
        }
    }

    /// Once file history has answered: compared with the text it kept
    /// (`kept`), or as the step alone says when it kept none.
    pub fn known(&self, kept: Option<&str>) -> Change {
        match (&self.earlier, kept) {
            (Some((earlier, new)), Some(old)) => Change {
                gone: self.gone,
                ..Change::between(old, new, earlier.cell.as_deref())
            },
            _ => Change {
                earlier: None,
                ..self.clone()
            },
        }
    }
}

/// A file a turn changed: each step's change to it, in turn.
#[derive(Debug, Clone, PartialEq)]
pub struct MadeFile {
    /// As the agent gave it (absolute, or from the project).
    pub path: String,
    pub changes: Vec<Change>,
    /// The cells Sandhill's `delete_cell` took out of it, once they were
    /// left out of `changes` ([`MadeFile::to_put_back`]).
    pub deleted: usize,
}

impl MadeFile {
    /// What taking the turn back can put back: all but the cells the agent
    /// deleted, which only Undo where they were brings back; none when it
    /// did nothing else to the file.
    pub fn to_put_back(&self) -> Option<MadeFile> {
        let kept = self.changes.iter().filter(|change| !change.gone);
        let changes: Vec<Change> = kept.cloned().collect();
        (!changes.is_empty()).then(|| MadeFile {
            path: self.path.clone(),
            deleted: self.deleted + self.changes.len() - changes.len(),
            changes,
        })
    }

    /// Another turn's changes of it, after these.
    pub fn join(&mut self, later: &MadeFile) {
        self.changes.extend(later.changes.iter().cloned());
        self.deleted += later.deleted;
    }
}

/// What a question about putting files back adds when `deleted` cells
/// stay away.
pub fn but_deleted(deleted: usize) -> String {
    match deleted {
        0 => String::new(),
        1 => ", except the deleted cell".into(),
        n => format!(", except the {n} deleted cells"),
    }
}

/// Files and their changes as a note keeps them (`put_back`'s `carried`):
/// only changes whose lines are known, which can be made again.
pub fn files_json(files: &[MadeFile]) -> Value {
    Value::Array(
        files
            .iter()
            .map(|f| {
                json!({
                    "path": f.path,
                    "changes": f.changes.iter().map(|c| json!({
                        "diff": c.diff,
                        "added": c.added,
                        "removed": c.removed,
                        "made": c.made,
                    })).collect::<Vec<_>>(),
                    "deleted": f.deleted,
                })
            })
            .collect(),
    )
}

/// Files and their changes, read back from [`files_json`].
pub fn files_of(value: &Value) -> Vec<MadeFile> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            Some(MadeFile {
                path: f["path"].as_str()?.to_string(),
                changes: f["changes"]
                    .as_array()?
                    .iter()
                    .filter_map(|c| {
                        Some(Change {
                            diff: c["diff"].as_str()?.to_string(),
                            added: c["added"].as_u64().map(|n| n as usize),
                            removed: c["removed"].as_u64().map(|n| n as usize),
                            earlier: None,
                            made: c["made"].as_bool().unwrap_or_default(),
                            gone: false,
                        })
                    })
                    .collect(),
                deleted: f["deleted"].as_u64().unwrap_or_default() as usize,
            })
        })
        .collect()
}

/// Changes' hunks, one step's after another.
pub fn joined(changes: &[Change]) -> String {
    let mut diff = String::new();
    for change in changes {
        if !diff.is_empty() && !diff.ends_with('\n') {
            diff.push('\n');
        }
        diff.push_str(&change.diff);
    }
    diff
}

/// What a turn's finished steps made: plots, and the files they changed,
/// each file once.
pub fn made(parts: &[WorkPart]) -> (Vec<MadePlot>, Vec<MadeFile>) {
    let mut plots_made = Vec::new();
    let mut files: Vec<MadeFile> = Vec::new();
    for part in parts {
        let WorkPart::Step { step, .. } = part else {
            continue;
        };
        if step.status != StepStatus::Done {
            continue;
        }
        plots_made.extend(plots(step));
        for (path, change) in changes(step) {
            if path.is_empty() {
                continue;
            }
            match files.iter_mut().find(|f| f.path == path) {
                Some(file) => file.changes.push(change),
                None => files.push(MadeFile {
                    path,
                    changes: vec![change],
                    deleted: 0,
                }),
            }
        }
    }
    (plots_made, files)
}

/// The files one step changed, each with its change; the path is empty
/// when the step doesn't say which file.
pub fn changes(step: &Step) -> Vec<(String, Change)> {
    let input = &step.input;
    let path = |key: &str| input[key].as_str().unwrap_or_default().to_string();
    match step.tool.as_str() {
        "Edit" | "MultiEdit" => {
            // Claude Code's hunks count every replacement (`replace_all`)
            // and any change the user made to its proposal; the passage it
            // quoted is the fallback, numbered from the passage.
            let change = reported(step).unwrap_or_else(|| {
                let edits: Vec<&Value> = if step.tool == "Edit" {
                    vec![input]
                } else {
                    input["edits"].as_array().into_iter().flatten().collect()
                };
                let mut all = Change {
                    added: Some(0),
                    removed: Some(0),
                    diff: String::new(),
                    earlier: None,
                    made: false,
                    gone: false,
                };
                for edit in edits {
                    let one = Change::between(
                        edit["old_string"].as_str().unwrap_or_default(),
                        edit["new_string"].as_str().unwrap_or_default(),
                        None,
                    );
                    all.added = all.added.zip(one.added).map(|(a, b)| a + b);
                    all.removed = all.removed.zip(one.removed).map(|(a, b)| a + b);
                    all.diff.push_str(&one.diff);
                }
                all
            });
            vec![(path("file_path"), change)]
        }
        "Write" => {
            let file = path("file_path");
            let change = written(step, &file, input["content"].as_str().unwrap_or_default());
            vec![(file, change)]
        }
        "NotebookEdit" => vec![(path("notebook_path"), notebook_edit(step))],
        "apply_patch" => input["changes"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|change| {
                let raw = change["diff"].as_str().unwrap_or_default();
                let lines: Vec<&str> = raw.lines().collect();
                let diff = match change["kind"].as_str() {
                    Some("add") => whole(&lines, '+', None),
                    Some("delete") => whole(&lines, '-', None),
                    _ => raw.to_string(),
                };
                let (added, removed) = diff_counts(&diff);
                (
                    change["path"].as_str().unwrap_or_default().to_string(),
                    Change {
                        added: Some(added),
                        removed: Some(removed),
                        diff,
                        earlier: None,
                        made: change["kind"].as_str() == Some("add"),
                        gone: false,
                    },
                )
            })
            .collect(),
        tool => {
            let file = s(&input["file"])
                .or_else(|| step_view(&step.tool, input, step.output.as_ref(), None).file);
            let code = input["code"].as_str().unwrap_or_default();
            match tool.strip_prefix("mcp__sandhill__") {
                Some("add_cell") => {
                    // A Quarto chunk's as the page takes it.
                    let code = match is_quarto(file.as_deref()) {
                        true => read_as(code),
                        false => code.to_string(),
                    };
                    vec![(file.unwrap_or_default(), Change::whole(&code, '+', None))]
                }
                // Sandhill's tool says only the cell's new code: its earlier
                // code is the cell in the version file history kept last.
                Some("edit_cell") => {
                    let cell = input["cell"].as_str();
                    // Of a Quarto chunk it says the earlier code too.
                    if let (Some(path), Some(cell), Some(old)) =
                        (&file, cell, input["old_code"].as_str())
                        && is_quarto(Some(path))
                    {
                        let change = chunk_change(&read_as(old), &read_as(code), cell);
                        return vec![(path.clone(), change)];
                    }
                    let earlier =
                        file.clone()
                            .zip(cell)
                            .zip(step.at_ms)
                            .map(|((path, cell), at)| {
                                let earlier = Earlier {
                                    path,
                                    before_ms: at,
                                    cell: Some(cell.to_string()),
                                };
                                (earlier, code.to_string())
                            });
                    let change = Change {
                        added: None,
                        removed: None,
                        earlier,
                        ..Change::whole(code, '+', cell)
                    };
                    vec![(file.unwrap_or_default(), change)]
                }
                Some("delete_cell") => {
                    let change = cell_deleted(step, file.as_deref());
                    vec![(file.unwrap_or_default(), change)]
                }
                _ => Vec::new(),
            }
        }
    }
}

/// A cell `delete_cell` took away, all its lines removed: a Quarto chunk's
/// code as the agent named it by, a notebook cell's as the answer gives it.
/// Of an answer without it (a daemon from before 2026-12-24), the cell as
/// file history kept it.
fn cell_deleted(step: &Step, file: Option<&str>) -> Change {
    let cell = step.input["cell"].as_str();
    let held = match is_quarto(file) {
        true => s(&step.input["old_code"]),
        false => (step.output.as_ref()).and_then(super::step_details::deleted_code),
    };
    let change = match held {
        Some(code) if !shortened(&code) => Change::whole(&read_as(&code), '-', cell),
        held => {
            let earlier = file.zip(cell).zip(step.at_ms).map(|((path, cell), at)| {
                let earlier = Earlier {
                    path: path.to_string(),
                    before_ms: at,
                    cell: Some(cell.to_string()),
                };
                (earlier, String::new())
            });
            Change {
                added: None,
                removed: None,
                earlier: earlier.filter(|_| held.is_none()),
                ..Change::whole(&held.unwrap_or_default(), '-', cell)
            }
        }
    };
    Change {
        gone: true,
        ..change
    }
}

/// Claude Code's own account of an edit or a write: the hunks it applied,
/// numbered from the file (`structuredPatch`), and the lines they add and
/// remove.
fn reported(step: &Step) -> Option<Change> {
    let hunks = step.output.as_ref()?.get("structuredPatch")?.as_array()?;
    if hunks.is_empty() {
        return None;
    }
    let (mut diff, mut added, mut removed) = (String::new(), 0, 0);
    for hunk in hunks {
        let n = |key: &str| hunk[key].as_u64().unwrap_or(0);
        diff.push_str(&format!(
            "@@ -{},{} +{},{} @@\n",
            n("oldStart"),
            n("oldLines"),
            n("newStart"),
            n("newLines")
        ));
        for line in hunk["lines"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            match line.chars().next() {
                Some('+') => added += 1,
                Some('-') => removed += 1,
                _ => {}
            }
            diff.push_str(line);
            diff.push('\n');
        }
    }
    Some(Change {
        added: Some(added),
        removed: Some(removed),
        diff,
        earlier: None,
        made: false,
        gone: false,
    })
}

/// A whole file written. Claude Code says what it replaced (its hunks; a
/// new file is all added). Otherwise it is compared with the version file
/// history kept last before the step, or counted as all added when none
/// was kept (the plan's rule).
fn written(step: &Step, file: &str, content: &str) -> Change {
    let output = step.output.as_ref();
    let kind = output.and_then(|o| o["type"].as_str());
    if let Some(change) = reported(step) {
        return Change {
            made: kind == Some("create"),
            ..change
        };
    }
    if kind == Some("create") {
        return Change {
            made: true,
            ..Change::whole(content, '+', None)
        };
    }
    // No hunks, and the same text as before: nothing changed.
    if kind == Some("update") && output.and_then(|o| o["originalFile"].as_str()) == Some(content) {
        return Change {
            added: Some(0),
            removed: Some(0),
            diff: String::new(),
            earlier: None,
            made: false,
            gone: false,
        };
    }
    let all_added = Change::whole(content, '+', None);
    // An existing file too big for Claude Code to compare, or text the log
    // shortened: its lines can't be counted.
    let unknown = kind == Some("update") || shortened(content);
    let fallback = if unknown {
        Change {
            added: None,
            removed: None,
            ..all_added
        }
    } else {
        all_added
    };
    // File history keeps a notebook as its cells, not as the file.
    let earlier = step
        .at_ms
        .filter(|_| !shortened(content) && !is_notebook(file) && !file.is_empty())
        .map(|at| {
            let earlier = Earlier {
                path: file.to_string(),
                before_ms: at,
                cell: None,
            };
            (earlier, content.to_string())
        });
    Change {
        earlier,
        ..fallback
    }
}

/// A notebook cell Claude Code changed, compared with the cell's earlier
/// source, which it reports (`old_source`): a new cell is all added and a
/// deleted one all removed. Its hunks count from the cell, named after the
/// `@@`.
fn notebook_edit(step: &Step) -> Change {
    let input = &step.input;
    let output = step.output.as_ref();
    let new = input["new_source"].as_str().unwrap_or_default();
    let cell = input["cell_id"].as_str();
    let old = output.and_then(|o| o["old_source"].as_str());
    match (input["edit_mode"].as_str().unwrap_or("replace"), old) {
        ("insert", _) => Change::whole(new, '+', output.and_then(|o| o["cell_id"].as_str())),
        ("delete", Some(old)) => Change::whole(old, '-', cell),
        ("delete", None) => Change {
            added: None,
            removed: None,
            diff: String::new(),
            earlier: None,
            made: false,
            gone: false,
        },
        (_, Some(old)) => Change::between(old, new, cell),
        // An older Claude Code: the cell as file history kept it.
        (_, None) => {
            let earlier = cell.zip(step.at_ms).map(|(cell, at)| {
                let earlier = Earlier {
                    path: input["notebook_path"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                    before_ms: at,
                    cell: Some(cell.to_string()),
                };
                (earlier, new.to_string())
            });
            Change {
                added: None,
                removed: None,
                earlier,
                ..Change::whole(new, '+', cell)
            }
        }
    }
}

fn is_notebook(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("ipynb"))
}

fn is_quarto(path: Option<&str>) -> bool {
    path.and_then(crate::notebook::format_of) == Some(crate::notebook::Format::Quarto)
}

/// Whether the log shortened `text` ("… 120 more lines …").
fn shortened(text: &str) -> bool {
    text.lines()
        .any(|line| line.starts_with("… ") && line.ends_with(" more lines …"))
}

/// Every line of a new (`+`) or removed (`-`) text, as one hunk; a cell's
/// is named after the `@@`.
fn whole(lines: &[&str], sign: char, cell: Option<&str>) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let n = lines.len();
    let mut out = if sign == '+' {
        format!("@@ -0,0 +1,{n} @@")
    } else {
        format!("@@ -1,{n} +0,0 @@")
    };
    if let Some(cell) = cell {
        out.push_str(&format!(" cell {cell}"));
    }
    out.push('\n');
    for line in lines {
        out.push(sign);
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// `old` to `new` as unified hunks, numbered from the start of `old`: a
/// whole file's lines, else the passage's, or the cell's (named after the
/// `@@`).
fn unified(old: &str, new: &str, cell: Option<&str>, around: usize) -> String {
    let (old, new) = (ended(old), ended(new));
    let diff = TextDiff::from_lines(old.as_ref(), new.as_ref())
        .unified_diff()
        .context_radius(around)
        .to_string();
    match cell {
        None => diff,
        Some(cell) => diff
            .lines()
            .map(|line| {
                if line.starts_with("@@") {
                    format!("{line} cell {cell}\n")
                } else {
                    format!("{line}\n")
                }
            })
            .collect(),
    }
}

/// Quarto chunk `id`, `old` replaced by `new`, with every line of both:
/// the chunk is found by its code when the change is taken back
/// (`agents::take_out`), as its id is only its place.
pub fn chunk_change(old: &str, new: &str, id: &str) -> Change {
    let all = old.lines().count().max(new.lines().count());
    Change {
        diff: unified(old, new, Some(id), all),
        ..Change::between(old, new, Some(id))
    }
}

/// The lines a unified diff adds and removes.
fn diff_counts(diff: &str) -> (usize, usize) {
    diff.lines().fold((0, 0), |(a, r), line| {
        if line.starts_with("+++") || line.starts_with("---") {
            (a, r)
        } else if line.starts_with('+') {
            (a + 1, r)
        } else if line.starts_with('-') {
            (a, r + 1)
        } else {
            (a, r)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The lines a step added and removed, when the step alone says: a
    /// one-line fix is +1 −1 however much text the agent quoted around it.
    fn counts(step: &Step) -> Option<(usize, usize)> {
        let changes: Vec<Change> = changes(step).into_iter().map(|(_, c)| c).collect();
        let (added, removed) = total(&changes);
        added.zip(removed)
    }

    fn step(tool: &str, input: Value, status: StepStatus) -> Step {
        Step {
            id: format!("{tool}-id"),
            tool: tool.into(),
            input,
            output: None,
            error: None,
            ms: None,
            status,
            ask: None,
            at_ms: Some(1_000),
            done_ms: Some(42_000),
        }
    }

    fn part(step: Step) -> WorkPart {
        WorkPart::Step {
            key: format!("s{}", step.id),
            step,
        }
    }

    fn texts(lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .map(|line| match line {
                Line::Step { text, .. } => text.clone(),
                Line::Reply { text, .. } => format!("reply: {text}"),
            })
            .collect()
    }

    #[test]
    fn steps_read_as_plain_words() {
        let done = StepStatus::Done;
        let lines = lines(
            &[
                part(step(
                    "Bash",
                    json!({"command": "Rscript a.R", "description": "Run the analysis"}),
                    done,
                )),
                part(step("Bash", json!({"command": "ls -la"}), done)),
                part(step(
                    "Write",
                    json!({"file_path": "/p/new.R", "content": "a\nb\n"}),
                    done,
                )),
                part(step(
                    "mcp__sandhill__get_help",
                    json!({"topic": "DESeq"}),
                    done,
                )),
                part(step(
                    "mcp__sandhill__run_code",
                    json!({"language": "r", "code": "1"}),
                    done,
                )),
                part(step("Glob", json!({"pattern": "*.csv"}), done)),
                part(step("mcp__github__create_issue", json!({}), done)),
            ],
            0,
        );
        assert_eq!(
            texts(&lines),
            [
                "Ran the analysis",
                "Ran ls -la",
                "Wrote new.R",
                "Read the help for DESeq",
                "Ran R code",
                "Looked for *.csv",
                "github · create_issue",
            ]
        );
    }

    #[test]
    fn a_running_step_goes_on_and_shows_how_long_so_far() {
        let running = step(
            "mcp__sandhill__run_code",
            json!({"description": "Run DESeq2 in the Console", "code": "DESeq(dds)"}),
            StepStatus::Run,
        );
        let lines = lines(&[part(running)], 22_000);
        let Line::Step { text, mark, ms, .. } = &lines[0] else {
            panic!()
        };
        assert_eq!(text, "Running DESeq2 in the Console");
        assert_eq!(*mark, Mark::Running);
        assert_eq!(*ms, Some(21_000));
    }

    #[test]
    fn neighbouring_reads_join_into_one_line() {
        let read = |path: &str| {
            part(step(
                "Read",
                json!({"file_path": format!("/p/{path}")}),
                StepStatus::Done,
            ))
        };
        let codex = part(step(
            "Bash",
            json!({"command": "sed -n 1,20p counts.csv", "description": "Read counts.csv"}),
            StepStatus::Done,
        ));
        let lines = lines(
            &[
                read("samples.csv"),
                codex,
                part(step(
                    "Edit",
                    json!({"file_path": "/p/a.qmd"}),
                    StepStatus::Done,
                )),
                read("a.qmd"),
            ],
            0,
        );
        assert_eq!(
            texts(&lines),
            [
                "Read samples.csv and counts.csv",
                "Edited a.qmd",
                "Read a.qmd"
            ]
        );
        let Line::Step { keys, .. } = &lines[0] else {
            panic!()
        };
        assert_eq!(keys.len(), 2);
        let many: Vec<WorkPart> = ["a", "b", "c", "d", "e"].iter().map(|n| read(n)).collect();
        assert_eq!(
            texts(&super::lines(&many, 0)),
            ["Read a, b and 3 other files"]
        );
    }

    #[test]
    fn durations_show_for_runs_of_a_second_or_more() {
        let mut quick = step("Bash", json!({"command": "ls"}), StepStatus::Done);
        quick.done_ms = Some(1_400);
        let slow = step("Bash", json!({"command": "Rscript a.R"}), StepStatus::Done);
        let edit = step("Edit", json!({"file_path": "/p/a.R"}), StepStatus::Done);
        let ms: Vec<Option<i64>> = lines(&[part(quick), part(slow), part(edit)], 0)
            .iter()
            .map(|line| match line {
                Line::Step { ms, .. } => *ms,
                _ => None,
            })
            .collect();
        // 0.4 s is too quick; the agent's own count wins over the times.
        assert_eq!(ms, [None, Some(41_000), None]);
        let mut counted = step("Bash", json!({"command": "x"}), StepStatus::Done);
        counted.ms = Some(5_000);
        assert_eq!(counted.took_ms(), Some(5_000));
    }

    #[test]
    fn line_counts_compare_lines() {
        // Claude Code's Edit quotes the lines around a one-line fix.
        let old = "a <- 1\nb <- 2\nc <- 3\n";
        let new = "a <- 1\nb <- 20\nc <- 3\n";
        let edit = step(
            "Edit",
            json!({"file_path": "/p/a.R", "old_string": old, "new_string": new}),
            StepStatus::Done,
        );
        assert_eq!(counts(&edit), Some((1, 1)));
        let Line::Step { changes: shown, .. } = &lines(&[part(edit)], 0)[0] else {
            panic!()
        };
        assert_eq!(total(shown), (Some(1), Some(1)));
        // A Codex patch counts its own lines; a new file adds them all.
        let patch = step(
            "apply_patch",
            json!({"changes": [{"path": "a.R", "kind": "update",
                "diff": "@@ -1,2 +1,2 @@\n a\n-b\n+B\n+C\n"}]}),
            StepStatus::Done,
        );
        assert_eq!(counts(&patch), Some((2, 1)));
        // A file written by an agent that doesn't say what it replaced
        // waits for file history; with none kept, all its lines are added.
        let write = step(
            "Write",
            json!({"file_path": "/p/n.R", "content": "x\ny\nz"}),
            StepStatus::Done,
        );
        assert_eq!(counts(&write), None);
        let (_, change) = changes(&write).remove(0);
        assert_eq!(total(&[change.known(None)]), (Some(3), Some(0)));
    }

    #[test]
    fn claude_codes_own_hunks_count_and_number_from_the_file() {
        // `replace_all` changed two places, and a removed SQL comment
        // ("-- old") reads "--- old" in its hunk.
        let mut edit = step(
            "Edit",
            json!({"file_path": "/p/a.R", "old_string": "x", "new_string": "y", "replace_all": true}),
            StepStatus::Done,
        );
        edit.output = Some(json!({
            "filePath": "/p/a.R",
            "structuredPatch": [
                {"oldStart": 120, "oldLines": 3, "newStart": 120, "newLines": 3,
                 "lines": [" a <- 1", "-x <- 2", "+y <- 2", " b <- 3"]},
                {"oldStart": 300, "oldLines": 2, "newStart": 300, "newLines": 1,
                 "lines": ["-x <- 4", "--- old", "+y <- 4"]}
            ]
        }));
        assert_eq!(counts(&edit), Some((2, 3)));
        let (path, change) = changes(&edit).remove(0);
        assert_eq!(path, "/p/a.R");
        assert_eq!(
            change.diff,
            "@@ -120,3 +120,3 @@\n a <- 1\n-x <- 2\n+y <- 2\n b <- 3\n\
             @@ -300,2 +300,1 @@\n-x <- 4\n--- old\n+y <- 4\n"
        );
        // Review reads them as the file's lines.
        use crate::panes::git::logic::{diff_lines, hunk_label};
        assert_eq!(
            hunk_label(change.diff.lines().next().unwrap()).0,
            "Lines 120–122"
        );
        let added = diff_lines(&change.diff)
            .into_iter()
            .find(|line| line.text == "y <- 2")
            .unwrap();
        assert_eq!(added.new, Some(121));
        // Without its account (another agent), the quoted passage.
        edit.output = Some(json!({}));
        assert_eq!(counts(&edit), Some((1, 1)));
    }

    #[test]
    fn a_whole_file_written_counts_against_what_it_replaced() {
        let write = |output: Option<Value>| {
            let mut step = step(
                "Write",
                json!({"file_path": "/p/a.R", "content": "a\nB\nc\nd\n"}),
                StepStatus::Done,
            );
            step.output = output;
            step
        };
        // Claude Code's hunks for an existing file.
        let updated = write(Some(json!({"type": "update", "originalFile": "a\nb\nc\n",
            "structuredPatch": [{"oldStart": 1, "oldLines": 3, "newStart": 1, "newLines": 4,
                "lines": [" a", "-b", "+B", " c", "+d"]}]})));
        assert_eq!(counts(&updated), Some((2, 1)));
        // A new file is all added; the same text again, nothing.
        let created = write(Some(
            json!({"type": "create", "originalFile": null, "structuredPatch": []}),
        ));
        assert_eq!(counts(&created), Some((4, 0)));
        let same = write(Some(
            json!({"type": "update", "originalFile": "a\nB\nc\nd\n", "structuredPatch": []}),
        ));
        assert_eq!(counts(&same), Some((0, 0)));
        // Too big for Claude Code to compare: file history, else unknown.
        let big = write(Some(
            json!({"type": "update", "originalFile": null, "structuredPatch": []}),
        ));
        let (_, change) = changes(&big).remove(0);
        assert!(change.earlier.is_some());
        assert_eq!(total(&[change.known(None)]), (None, None));
        // The version file history
        // kept before the step began, compared line by line, numbered from
        // the file.
        let (_, change) = changes(&write(None)).remove(0);
        let (earlier, new) = change.earlier.clone().unwrap();
        assert_eq!(
            earlier,
            Earlier {
                path: "/p/a.R".into(),
                before_ms: 1_000,
                cell: None
            }
        );
        assert_eq!(new, "a\nB\nc\nd\n");
        let known = change.known(Some("a\nb\nc\n"));
        assert_eq!(total(std::slice::from_ref(&known)), (Some(2), Some(1)));
        assert!(
            known.diff.starts_with("@@ -1,3 +1,4 @@\n a\n-b\n+B\n"),
            "{}",
            known.diff
        );
        assert_eq!(total(&[change.known(None)]), (Some(4), Some(0)));
        // File history keeps a notebook as its cells, and a shortened text
        // can't be counted.
        let mut notebook = write(None);
        notebook.input["file_path"] = json!("/p/a.ipynb");
        assert_eq!(changes(&notebook)[0].1.earlier, None);
        let mut cut = write(None);
        cut.input["content"] = json!("a\n… 120 more lines …\nz\n");
        assert_eq!(counts(&cut), None);
        assert_eq!(changes(&cut)[0].1.earlier, None);
    }

    #[test]
    fn notebook_edits_count_from_the_cells_earlier_source() {
        let edit = |mode: &str, output: Value| {
            let mut step = step(
                "NotebookEdit",
                json!({"notebook_path": "/p/a.ipynb", "cell_id": "load",
                    "new_source": "x = 2\ny = x * 3", "edit_mode": mode}),
                StepStatus::Done,
            );
            step.output = Some(output);
            step
        };
        // A cell's source without its last line break is the same line.
        let replaced = edit(
            "replace",
            json!({"old_source": "x = 1\n", "cell_id": "load"}),
        );
        assert_eq!(counts(&replaced), Some((2, 1)));
        let (path, change) = changes(&replaced).remove(0);
        assert_eq!(path, "/p/a.ipynb");
        // Numbered from the cell, which the hunk names.
        assert!(
            change
                .diff
                .starts_with("@@ -1 +1,2 @@ cell load\n-x = 1\n+x = 2\n"),
            "{}",
            change.diff
        );
        assert_eq!(
            counts(&edit("insert", json!({"cell_id": "new"}))),
            Some((2, 0))
        );
        let deleted = edit("delete", json!({"old_source": "a\nb\nc"}));
        assert_eq!(counts(&deleted), Some((0, 3)));
        // An older Claude Code: the cell as file history kept it.
        let older = edit("replace", json!({}));
        assert_eq!(counts(&older), None);
        let (_, change) = changes(&older).remove(0);
        assert_eq!(
            change.earlier.as_ref().unwrap().0.cell.as_deref(),
            Some("load")
        );
        assert_eq!(total(&[change.known(Some("x = 1"))]), (Some(2), Some(1)));
    }

    #[test]
    fn sandhills_edit_cell_waits_for_file_history() {
        let edit = step(
            "mcp__sandhill__edit_cell",
            json!({"file": "analysis.qmd", "cell": "load", "code": "x <- 2\ny <- x * 3\n"}),
            StepStatus::Done,
        );
        let line = &lines(&[part(edit.clone())], 0)[0];
        assert_eq!(
            texts(std::slice::from_ref(line)),
            ["Edited load in analysis.qmd"]
        );
        let Line::Step { changes: found, .. } = line else {
            panic!()
        };
        // Nothing shows until file history answers.
        assert_eq!(total(found), (None, None));
        assert_eq!(
            found[0].earlier.as_ref().unwrap().0,
            Earlier {
                path: "analysis.qmd".into(),
                before_ms: 1_000,
                cell: Some("load".into())
            }
        );
        let known = found[0].known(Some("x <- 1\n"));
        assert_eq!(total(std::slice::from_ref(&known)), (Some(2), Some(1)));
        assert!(
            known.diff.starts_with("@@ -1 +1,2 @@ cell load\n"),
            "{}",
            known.diff
        );
        // None kept: no counts, as before.
        assert_eq!(total(&[found[0].known(None)]), (None, None));
        let (_, files) = made(&[part(edit)]);
        assert_eq!(files[0].path, "analysis.qmd");
    }

    fn delete(file: &str, old_code: Option<&str>, answer: &str) -> Step {
        let mut input = json!({"cell": "load"});
        if !file.is_empty() {
            input["file"] = json!(file);
        }
        if let Some(code) = old_code {
            input["old_code"] = json!(code);
        }
        let mut step = step("mcp__sandhill__delete_cell", input, StepStatus::Done);
        step.output = Some(json!({"content": [{"type": "text", "text": answer}]}));
        step
    }

    #[test]
    fn a_deleted_cell_counts_its_lines() {
        // A Quarto chunk: the code the agent named it by, all of it.
        let left = "Deleted cell load of my report.qmd; the user sees where it was and can bring it back, and saves the document themselves. Cells below it without a label are numbered one lower now.";
        let chunk = delete("my report.qmd", Some("x <- 1\r\n\r\ny <- 2\r\n"), left);
        assert_eq!(counts(&chunk), Some((0, 3)));
        let (path, change) = changes(&chunk).remove(0);
        assert_eq!(path, "my report.qmd");
        assert_eq!(
            change.diff,
            "@@ -1,3 +0,0 @@ cell load\n-x <- 1\n-\n-y <- 2\n"
        );
        assert_eq!(
            texts(&lines(&[part(chunk.clone())], 0)),
            ["Deleted load from my report.qmd"]
        );
        assert_eq!(kind(&chunk), Kind::Edit);
        // The document it was in when the agent named none.
        let (path, _) = changes(&delete("", Some("x <- 1"), left)).remove(0);
        assert_eq!(path, "my report.qmd");

        // A notebook's cell: what the answer says it held, whatever the
        // agent said it was.
        for how in ["", "; the user sees where it was and can bring it back"] {
            let held = format!("Deleted cell load of nb.ipynb{how}. It held:\nx = 1\ny = 2");
            let cell = delete("nb.ipynb", Some("one"), &held);
            assert_eq!(counts(&cell), Some((0, 2)));
            assert_eq!(changes(&delete("", None, &held))[0].0, "nb.ipynb");
            let empty = format!("Deleted cell load of nb.ipynb{how}. It was empty.");
            assert_eq!(
                counts(&delete("nb.ipynb", None, &empty)),
                Some((0, 0)),
                "{empty}"
            );
            assert_eq!(changes(&delete("", None, &empty))[0].0, "nb.ipynb");
        }
        // An answer from before it said so: the cell as file history kept
        // it.
        let older = delete("nb.ipynb", None, "Deleted cell load of nb.ipynb.");
        let (path, change) = changes(&older).remove(0);
        assert_eq!((path.as_str(), counts(&older)), ("nb.ipynb", None));
        assert_eq!(
            change.earlier.as_ref().unwrap().0,
            Earlier {
                path: "nb.ipynb".into(),
                before_ms: 1_000,
                cell: Some("load".into())
            }
        );
        let known = change.known(Some("x = 1\ny = 2"));
        assert_eq!(
            total(std::slice::from_ref(&known)),
            (Some(0), Some(2)),
            "{known:?}"
        );
        assert!(known.gone);
        assert_eq!(total(&[change.known(None)]), (None, None));
        assert_eq!(
            changes(&delete("", None, "Deleted cell load of nb.ipynb."))[0].0,
            "nb.ipynb"
        );
    }

    /// The card shows a deleted cell with the turn's other changes. Taking
    /// the turn back leaves it away, as before the card showed it.
    #[test]
    fn a_deleted_cell_is_not_put_back() {
        let edit = step(
            "mcp__sandhill__edit_cell",
            json!({"file": "a.qmd", "cell": "fit", "old_code": "a", "code": "b\nc"}),
            StepStatus::Done,
        );
        let gone = delete("a.qmd", Some("x\ny\nz"), "Deleted cell load of a.qmd.");
        let mut refused = gone.clone();
        refused.status = StepStatus::Fail;
        let only = delete("b.qmd", Some("x"), "Deleted cell load of b.qmd.");
        let parts = [edit, gone, refused, only].map(part);
        let (_, files) = made(&parts);
        let shown: Vec<_> = (files.iter())
            .map(|f| (f.path.as_str(), total(&f.changes)))
            .collect();
        assert_eq!(
            shown,
            [("a.qmd", (Some(2), Some(4))), ("b.qmd", (Some(0), Some(1)))]
        );
        let back: Vec<MadeFile> = files.iter().filter_map(MadeFile::to_put_back).collect();
        let [a] = back.as_slice() else {
            panic!("{back:?}")
        };
        assert_eq!((a.path.as_str(), a.deleted), ("a.qmd", 1));
        assert_eq!(total(&a.changes), (Some(2), Some(1)));
        // Read back from the note a version keeps, it says the same.
        assert_eq!(files_of(&files_json(&back)), back);
        assert_eq!(a.to_put_back().as_ref(), Some(a));
    }

    proptest::proptest! {
        /// However a turn adds, changes and deletes the chunks of a page,
        /// the card's lines added less those removed are what the page's
        /// chunks grew by, and only what it deleted is left out of what
        /// taking it back puts back.
        #[test]
        fn a_turns_lines_add_up(
            start in proptest::collection::vec("([a-c]{0,2}\n){0,3}[a-c]{0,2}", 0..4),
            asked in proptest::collection::vec(
                (0..3u8, 0..8usize, "([a-c]{0,2}\n){0,3}[a-c]{0,2}"),
                0..8,
            ),
        ) {
            let size = |page: &[String]| -> usize { page.iter().map(|c| c.lines().count()).sum() };
            let mut page: Vec<String> = start.iter().map(|code| read_as(code)).collect();
            let before = size(&page);
            let (mut parts, mut deleted, mut taken) = (Vec::new(), 0, 0);
            for (what, at, code) in asked {
                let at = at % page.len().max(1);
                let (tool, input) = if what == 0 || page.is_empty() {
                    page.insert(at, read_as(&code));
                    ("add_cell", json!({"file": "a.qmd", "code": code}))
                } else if what == 1 {
                    let old = std::mem::replace(&mut page[at], read_as(&code));
                    let input = json!({"file": "a.qmd", "cell": "c", "old_code": old, "code": code});
                    ("edit_cell", input)
                } else {
                    let old = page.remove(at);
                    deleted += 1;
                    taken += old.lines().count();
                    ("delete_cell", json!({"file": "a.qmd", "cell": "c", "old_code": old}))
                };
                let tool = format!("mcp__sandhill__{tool}");
                parts.push(part(step(&tool, input, StepStatus::Done)));
            }
            let (_, files) = made(&parts);
            let Some(file) = files.first() else {
                proptest::prop_assert!(parts.is_empty());
                return Ok(());
            };
            let (Some(added), Some(removed)) = total(&file.changes) else {
                panic!("no counts: {file:?}");
            };
            proptest::prop_assert_eq!(before + added, size(&page) + removed);
            match file.to_put_back() {
                Some(back) => {
                    let lines = (Some(added), Some(removed - taken));
                    proptest::prop_assert_eq!(total(&back.changes), lines);
                    proptest::prop_assert_eq!(back.deleted, deleted);
                }
                None => proptest::prop_assert_eq!(deleted, parts.len()),
            }
        }
    }

    #[test]
    fn waiting_and_failed_steps_say_so() {
        let mut asked = step("Bash", json!({"command": "rm -rf x"}), StepStatus::Wait);
        asked.ask = Some(super::super::Ask {
            id: "a".into(),
            tool: "Bash".into(),
            input: json!({}),
            answer: None,
            remember: vec![],
            scopes: None,
            at_ms: None,
        });
        let failed = step(
            "Bash",
            json!({"command": "false", "description": "Run it"}),
            StepStatus::Fail,
        );
        let lines = lines(&[part(asked), part(failed)], 0);
        assert!(
            matches!(&lines[0], Line::Step { mark: Mark::Waiting, text, .. } if text == "Waiting for you")
        );
        assert!(
            matches!(&lines[1], Line::Step { mark: Mark::Failed, text, .. } if text == "Ran it")
        );
    }

    #[test]
    fn one_format_for_durations() {
        assert_eq!(crate::units::duration(400), "0.4s");
        assert_eq!(crate::units::duration(41_000), "41s");
        assert_eq!(crate::units::duration(116_000), "1m 56s");
        assert_eq!(crate::units::duration(65_000), "1m 05s");
        assert_eq!(crate::units::duration(7_380_000), "2h 03m");
    }
    #[test]
    fn a_runs_plot_is_found_by_its_run_id() {
        let mut run = step(
            "mcp__sandhill__run_code",
            json!({"code": "plot(1)"}),
            StepStatus::Done,
        );
        run.output = Some(json!([
            {"type": "text", "text": "Ran in R session 1a2b · ok · 0.5 s\nRun ID: run-77\n"},
            {"type": "image", "data": "iVBORw0KGgo=", "mimeType": "image/png",
             "_meta": {(IMAGE_SIZE_META_KEY): {"width": 400, "height": 300}}}
        ]));
        assert_eq!(
            plots(&run),
            [MadePlot {
                run: Some("run-77".into()),
                data: "iVBORw0KGgo=".into(),
                mime: "image/png".into(),
                display_size: ImageDisplaySize {
                    width: Some(400.0),
                    height: Some(300.0)
                },
            }]
        );
    }

    #[test]
    fn a_turn_made_one_card_of_plots_and_files() {
        let mut edit = step(
            "Edit",
            json!({"file_path": "/p/a.qmd", "old_string": "x <- 1\ny <- 2\n", "new_string": "x <- 1\ny <- 3\n"}),
            StepStatus::Done,
        );
        edit.id = "e1".into();
        let mut again = step(
            "Edit",
            json!({"file_path": "/p/a.qmd", "old_string": "z\n", "new_string": "z\nw\n"}),
            StepStatus::Done,
        );
        again.id = "e2".into();
        let mut run = step(
            "mcp__sandhill__run_code",
            json!({"code": "plot(1)"}),
            StepStatus::Done,
        );
        run.output = Some(json!([
            {"type": "text", "text": "Ran · ok\nRun ID: r1\n"},
            {"type": "image", "data": "AAAA", "mimeType": "image/png"}
        ]));
        let failed = step(
            "Write",
            json!({"file_path": "/p/no.R", "content": "x"}),
            StepStatus::Fail,
        );
        let patch = step(
            "apply_patch",
            json!({"changes": [{"path": "new.R", "kind": "add", "diff": "a\nb\n"}]}),
            StepStatus::Done,
        );
        let (plots, files) = made(&[
            part(edit),
            part(run),
            part(again),
            part(failed),
            part(patch),
        ]);
        assert_eq!(plots.len(), 1);
        assert_eq!(plots[0].run.as_deref(), Some("r1"));
        // Each file once, its changes added up; a failed step made nothing.
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, "/p/a.qmd");
        assert_eq!(total(&files[0].changes), (Some(2), Some(1)));
        let diff = joined(&files[0].changes);
        assert!(diff.starts_with("@@ "), "{diff}");
        assert!(diff.contains("-y <- 2\n+y <- 3"));
        assert_eq!(total(&files[1].changes), (Some(2), Some(0)));
        assert_eq!(joined(&files[1].changes), "@@ -0,0 +1,2 @@\n+a\n+b\n");
    }

    /// Juanjose, 2026-12-13, Q1298: a command run without a description is
    /// told shortly; the whole command stays in its details.
    #[test]
    fn long_commands_are_told_shortly() {
        let done = StepStatus::Done;
        let told = |command: &str| {
            texts(&lines(
                &[part(step("Bash", json!({"command": command}), done))],
                0,
            ))[0]
                .clone()
        };
        assert_eq!(
            told(
                "Rscript -e 'x <- read.csv(\"data/counts.csv\", row.names = 1); round(colSums(x) / 1e6, 1)' --vanilla"
            ),
            "Ran R code"
        );
        assert_eq!(told("R --vanilla -e 'sessionInfo()'"), "Ran R code");
        assert_eq!(
            told("/usr/bin/python3.12 -c 'import scanpy'"),
            "Ran Python code"
        );
        assert_eq!(told("Rscript fit.R"), "Ran Rscript fit.R");
        assert_eq!(told("ls -la"), "Ran ls -la");
        assert_eq!(
            told(
                "sed -n 1,20p data/counts.csv | awk -F, '{print $1, $2, $3}' | sort -k2 -n | head -40"
            ),
            "Ran sed -n 1,20p data/counts.csv | awk -F, '{print …"
        );
        assert_eq!(told("cd data\nls"), "Ran cd data …");
        let mut running = step(
            "Bash",
            json!({"command": "Rscript -e '1'"}),
            StepStatus::Run,
        );
        running.at_ms = Some(0);
        assert_eq!(texts(&lines(&[part(running)], 0))[0], "Running R code");
    }

    #[test]
    fn several_questions_read_as_a_count() {
        let asked = step(
            "AskUserQuestion",
            json!({"questions": [{"question": "Which chart?"}, {"question": "Colours?"}, {"question": "Title?"}]}),
            StepStatus::Done,
        );
        let one = step(
            "AskUserQuestion",
            json!({"questions": [{"question": "Which chart?"}]}),
            StepStatus::Done,
        );
        assert_eq!(
            texts(&lines(&[part(asked), part(one)], 0)),
            ["Asked 3 questions", "Asked “Which chart?”"]
        );
    }

    #[test]
    fn steps_have_their_kind_of_work() {
        let kind_of = |tool: &str, input: Value| kind(&step(tool, input, StepStatus::Done));
        assert_eq!(kind_of("Read", json!({"file_path": "a.R"})), Kind::Read);
        assert_eq!(
            kind_of(
                "Bash",
                json!({"command": "cat a.R", "description": "Read a.R, List files in data"})
            ),
            Kind::Read
        );
        assert_eq!(
            kind_of(
                "Bash",
                json!({"command": "Rscript fit.R", "description": "Run fit.R"})
            ),
            Kind::Run
        );
        assert_eq!(kind_of("Bash", json!({"command": "ls"})), Kind::Run);
        assert_eq!(
            kind_of("WebSearch", json!({"query": "GSE52778"})),
            Kind::Web
        );
        assert_eq!(kind_of("apply_patch", json!({"changes": {}})), Kind::Edit);
        assert_eq!(kind_of("mcp__sandhill__edit_cell", json!({})), Kind::Edit);
        assert_eq!(kind_of("mcp__sandhill__run_code", json!({})), Kind::Run);
        assert_eq!(
            kind_of("reasoning", json!({"text": "**Plan**"})),
            Kind::Thought
        );
        assert_eq!(kind_of("TodoWrite", json!({"todos": []})), Kind::Other);
        assert_eq!(
            kind_of("mcp__sandhill__guide_state", json!({})),
            Kind::Other
        );
    }

    fn failed_step(input: Value, error: &str) -> Step {
        Step {
            error: Some(error.into()),
            ..step("Bash", input, StepStatus::Fail)
        }
    }

    #[test]
    fn a_failed_command_shows_its_last_lines() {
        let printed = "Loading required package: S4Vectors\n\nusing 'apeglm' for LFC shrinkage\n\
            Error in loadNamespace(x) : there is no package called ‘apeglm’\n\
            Calls: lfcShrink ... loadNamespace\nExecution halted\n\n";
        let step = failed_step(json!({"command": "Rscript shrink.R"}), printed);
        assert_eq!(
            failed_lines(&step, 3),
            Some(FailedLines {
                lines: vec![
                    (
                        4,
                        "Error in loadNamespace(x) : there is no package called ‘apeglm’".into()
                    ),
                    (5, "Calls: lfcShrink ... loadNamespace".into()),
                    (6, "Execution halted".into()),
                ],
                total: 6,
            })
        );
        // Fewer lines than asked for: all of them.
        let short = failed_step(json!({"command": "false"}), "no such file");
        assert_eq!(
            failed_lines(&short, 3).unwrap().lines,
            vec![(1, "no such file".into())]
        );
        // Sandhill's own words, a look-up and a step that didn't fail show
        // nothing.
        for said in ["Failed", "Stopped", "Exit code 2", "  "] {
            assert_eq!(
                failed_lines(&failed_step(json!({"command": "false"}), said), 3),
                None
            );
        }
        let read = failed_step(
            json!({"command": "cat a.csv", "description": "Read a.csv"}),
            "x",
        );
        assert_eq!(failed_lines(&read, 3), None);
        let done = Step {
            status: StepStatus::Done,
            ..failed_step(json!({"command": "false"}), "x")
        };
        assert_eq!(failed_lines(&done, 3), None);
        // A failed command with no error of its own: what it printed.
        let printed = Step {
            error: None,
            output: Some(json!({"stdout": "one", "stderr": "two"})),
            ..failed_step(json!({"command": "false"}), "")
        };
        assert_eq!(failed_lines(&printed, 3).unwrap().total, 2);
    }

    #[test]
    fn a_steps_verb_parts_from_its_words() {
        assert_eq!(
            verb_and_rest("Ran Rscript fit.R"),
            ("Ran", " Rscript fit.R")
        );
        assert_eq!(
            verb_and_rest("Searched the web for “GSE52778 airway”"),
            ("Searched the web", " for “GSE52778 airway”")
        );
        assert_eq!(verb_and_rest("Read samples.csv"), ("Read", " samples.csv"));
        assert_eq!(verb_and_rest("Thinking"), ("Thinking", ""));
        assert_eq!(verb_and_rest(""), ("", ""));
        // A phrase only as whole words.
        assert_eq!(
            verb_and_rest("Searched the webpage"),
            ("Searched", " the webpage")
        );
    }

    proptest::proptest! {
        /// Whatever the agent runs, its line is one short line: no new
        /// line, at most the command's first words and "…" (the long ones
        /// ran off the column until 2026-12-13, Q1298).
        #[test]
        fn a_commands_words_stay_one_short_line(command in "(?s).{0,400}") {
            let words = command_words(&command);
            proptest::prop_assert!(!words.contains('\n'), "{words:?}");
            proptest::prop_assert!(words.starts_with("Run "), "{words:?}");
            proptest::prop_assert!(
                words.chars().count() <= "Run ".len() + COMMAND_WORDS + " …".len(),
                "{} chars: {words:?}", words.chars().count()
            );
        }

        /// A failed command's lines shown under it (Q1476) are its last
        /// ones, numbered in order up to the count of what it printed,
        /// never more than asked for, and each one of its lines.
        #[test]
        fn a_failed_commands_last_lines_are_its_own(
            printed in "(?s).{0,300}",
            most in 1usize..6,
        ) {
            let step = failed_step(json!({"command": "Rscript shrink.R"}), &printed);
            if let Some(shown) = failed_lines(&step, most) {
                proptest::prop_assert!(!shown.lines.is_empty());
                proptest::prop_assert!(shown.lines.len() <= most);
                proptest::prop_assert_eq!(shown.lines.last().map(|(n, _)| *n), Some(shown.total));
                for pair in shown.lines.windows(2) {
                    proptest::prop_assert_eq!(pair[0].0 + 1, pair[1].0);
                }
                let all: Vec<&str> = printed.trim_end().lines().collect();
                proptest::prop_assert_eq!(all.len(), shown.total);
                for (number, line) in &shown.lines {
                    proptest::prop_assert_eq!(all[number - 1], line.as_str());
                }
            }
        }

        /// A step's words part after the verb for their colours (Q1472)
        /// and stay the step's words: the two parts are the words, the
        /// rest empty or starting at a space (it never panics inside a
        /// letter of any script).
        #[test]
        fn a_steps_words_stay_whole_when_parted(words in "(?s).{0,80}") {
            let (verb, rest) = verb_and_rest(&words);
            proptest::prop_assert_eq!(format!("{verb}{rest}"), words.clone());
            proptest::prop_assert!(rest.is_empty() || rest.starts_with(' '), "{rest:?}");
        }
    }
}
