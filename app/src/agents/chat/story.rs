//! A turn's work as a short story (Juanjose, 2026-11-26;
//! `docs/design/look-refresh-plan.md`, idea A): each step in plain words,
//! past tense once done ("Read counts.csv and samples.csv", "Edited
//! analysis.qmd +12 −3", "Ran DESeq2 in the Console · 41s"), "-ing" while
//! it runs; reads in a row joined into one line; the lines an edit added
//! and removed counted by comparing lines (`similar`). A step the app can't
//! word keeps its tool's name.

use serde_json::Value;
use similar::{ChangeTag, TextDiff};

use super::step_details::{base_name, display_name, s, step_view};
use super::{Step, StepStatus, WorkPart};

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
        added: Option<usize>,
        removed: Option<usize>,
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
                let (text, added, removed) = words(step, mark);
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
                    added,
                    removed,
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
fn runs_code(step: &Step) -> bool {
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

/// The step's line: its words, and the lines it added and removed.
fn words(step: &Step, mark: Mark) -> (String, Option<usize>, Option<usize>) {
    if mark == Mark::Waiting {
        return ("Waiting for you".into(), None, None);
    }
    let past = mark != Mark::Running;
    let input = &step.input;
    let tense = |sentence: &str| tensed(sentence, past);
    let name = |key: &str| base_name(input[key].as_str().unwrap_or_default());
    let view = step_view(&step.tool, input, step.output.as_ref(), None);
    let (added, removed) = counts(step).unzip();
    let text = match step.tool.as_str() {
        "Read" => tense(&format!("Read {}", name("file_path"))),
        "Bash" => match s(&input["description"]).filter(|d| !d.is_empty()) {
            Some(description) => tense(&description),
            None => tense(&format!(
                "Run {}",
                first_line(input["command"].as_str().unwrap_or_default())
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
    };
    (text, added, removed)
}

fn language(input: &Value) -> Option<String> {
    input["language"]
        .as_str()
        .map(super::step_details::language_name)
}

fn first_line(text: &str) -> String {
    text.trim().lines().next().unwrap_or_default().to_string()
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
    ("Summarise", "Summarised", "Summarising"),
    ("Summarize", "Summarized", "Summarizing"),
    ("Test", "Tested", "Testing"),
    ("Update", "Updated", "Updating"),
    ("Use", "Used", "Using"),
    ("Verify", "Verified", "Verifying"),
    ("View", "Viewed", "Viewing"),
    ("Write", "Wrote", "Writing"),
];

/// The lines a step added and removed, when it changes a file's text:
/// counted by comparing lines, so a one-line fix is +1 −1 however much
/// text the agent quoted around it.
pub fn counts(step: &Step) -> Option<(usize, usize)> {
    let input = &step.input;
    match step.tool.as_str() {
        "Edit" => Some(line_changes(
            input["old_string"].as_str().unwrap_or_default(),
            input["new_string"].as_str().unwrap_or_default(),
        )),
        "MultiEdit" => Some(
            input["edits"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|e| {
                    line_changes(
                        e["old_string"].as_str().unwrap_or_default(),
                        e["new_string"].as_str().unwrap_or_default(),
                    )
                })
                .fold((0, 0), |(a, r), (a2, r2)| (a + a2, r + r2)),
        ),
        // A whole file written: every line added (its earlier version, if
        // any, isn't known here).
        "Write" => Some((lines_of(input["content"].as_str().unwrap_or_default()), 0)),
        "apply_patch" => {
            let view = step_view(&step.tool, input, None, None);
            view.added.zip(view.removed)
        }
        "mcp__sandhill__add_cell" => {
            Some((lines_of(input["code"].as_str().unwrap_or_default()), 0))
        }
        _ => None,
    }
}

/// The lines added and removed between `old` and `new`.
pub fn line_changes(old: &str, new: &str) -> (usize, usize) {
    let diff = TextDiff::from_lines(old, new);
    diff.iter_all_changes()
        .fold((0, 0), |(added, removed), change| match change.tag() {
            ChangeTag::Insert => (added + 1, removed),
            ChangeTag::Delete => (added, removed + 1),
            ChangeTag::Equal => (added, removed),
        })
}

fn lines_of(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.lines().count()
    }
}

/// "0.4s", "41s", "1m 56s", "2h 03m": how long a step or a turn took.
pub fn duration(ms: i64) -> String {
    let ms = ms.max(0);
    if ms < 1000 {
        return format!("{:.1}s", ms as f64 / 1000.0);
    }
    let seconds = ms / 1000;
    match seconds {
        s if s < 60 => format!("{s}s"),
        s if s < 3600 => format!("{}m {:02}s", s / 60, s % 60),
        s => format!("{}h {:02}m", s / 3600, (s % 3600) / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
        let (_, added, removed) = words(&edit, Mark::Done);
        assert_eq!((added, removed), (Some(1), Some(1)));
        // A Codex patch counts its own lines; a new file adds them all.
        let patch = step(
            "apply_patch",
            json!({"changes": [{"path": "a.R", "kind": "update",
                "diff": "@@ -1,2 +1,2 @@\n a\n-b\n+B\n+C\n"}]}),
            StepStatus::Done,
        );
        assert_eq!(counts(&patch), Some((2, 1)));
        let write = step(
            "Write",
            json!({"file_path": "/p/n.R", "content": "x\ny\nz"}),
            StepStatus::Done,
        );
        assert_eq!(counts(&write), Some((3, 0)));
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
            options: None,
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
        assert_eq!(duration(400), "0.4s");
        assert_eq!(duration(41_000), "41s");
        assert_eq!(duration(116_000), "1m 56s");
        assert_eq!(duration(65_000), "1m 05s");
        assert_eq!(duration(7_380_000), "2h 03m");
    }
}
