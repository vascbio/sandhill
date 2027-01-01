use super::step_details::display_name;
use super::*;
use serde_json::json;

fn entries(events: Vec<Value>) -> Vec<Entry> {
    events
        .into_iter()
        .enumerate()
        .map(|(seq, event)| Entry {
            seq: seq as u64,
            event,
        })
        .collect()
}

fn recorded() -> Vec<Entry> {
    let all: Vec<Value> = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/chat.recorded.json"
    ))
    .unwrap();
    all.into_iter()
        .map(|e| Entry {
            seq: e["seq"].as_u64().unwrap(),
            event: e["event"].clone(),
        })
        .collect()
}

fn kinds(chat: &Chat) -> Vec<&'static str> {
    chat.items
        .iter()
        .map(|i| match i {
            Item::User { .. } => "user",
            Item::Reply { .. } => "reply",
            Item::Step { .. } => "step",
            Item::Ask { .. } => "ask",
            Item::Footer { .. } => "footer",
            Item::Note { .. } => "note",
            Item::Account { .. } => "account",
            Item::Error { .. } => "error",
            Item::Thinking { .. } => "thinking",
            Item::Work { .. } => "work",
            Item::Made { .. } => "made",
            Item::Notes { .. } => "notes",
            Item::TakenOut { .. } => "taken-out",
            Item::TakeOut { .. } => "take-out",
        })
        .collect()
}

/// Every step, inside its turn's work or on its own.
fn steps(chat: &Chat) -> Vec<&Step> {
    chat.items
        .iter()
        .flat_map(|i| match i {
            Item::Step { step, .. } => vec![step],
            Item::Work { parts, .. } => parts
                .iter()
                .filter_map(|part| match part {
                    WorkPart::Step { step, .. } => Some(step),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        })
        .collect()
}

#[test]
fn a_streamed_step_repeated_with_more_text_stays_one_row() {
    let chat = build(
        &entries(vec![
            json!({"turn": "t", "kind": "prompt", "text": "hi", "at_ms": 1}),
            json!({"turn": "t", "kind": "step", "id": "r", "tool": "reasoning", "input": {"text": "The"}, "at_ms": 2}),
            json!({"turn": "t", "kind": "step", "id": "r", "tool": "reasoning", "input": {"text": "The user"}, "at_ms": 3}),
            json!({"turn": "t", "kind": "step_done", "id": "r", "tool": "reasoning", "output": {"text": "The user asks"}, "at_ms": 4}),
            json!({"turn": "t", "kind": "stop", "at_ms": 5}),
        ]),
        false,
    );
    let steps = steps(&chat);
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].input["text"], "The user");
    assert!(steps[0].output.is_some() && steps[0].error.is_none());
}

#[test]
fn shows_a_recorded_conversation() {
    let chat = build(&recorded(), false);
    // The steps fold into the turn's work; the reply stays outside, then
    // the card of the cell it added.
    assert_eq!(kinds(&chat), ["user", "work", "reply", "made", "footer"]);
    assert!(matches!(
        &chat.items[1],
        Item::Work {
            state: WorkState::Done,
            ..
        }
    ));
    assert!(
        chat.title
            .as_deref()
            .unwrap()
            .starts_with("Use add_cell to add a cell")
    );
    assert!(chat.waiting.is_empty());
    let steps = steps(&chat);
    assert_eq!(
        steps
            .iter()
            .map(|s| display_name(&s.tool))
            .collect::<Vec<_>>(),
        ["get_focus", "list_sessions", "bash", "add_cell"]
    );
    assert!(steps.iter().all(|s| s.status == StepStatus::Done));
    assert_eq!(
        steps[3].ask.as_ref().unwrap().answer,
        Some(json!({"behavior": "allow"}))
    );
    assert!(steps[2].ask.is_none());
    let Item::Footer { text, ms, .. } = &chat.items[4] else {
        panic!()
    };
    assert!(text.starts_with("I added an R cell"));
    assert!(ms.unwrap() > 0);
}

#[test]
fn waits_for_an_answer_while_the_turn_goes_on() {
    let unanswered: Vec<Entry> = recorded()
        .into_iter()
        .filter(|e| e.event["kind"] != "stop" && e.event["kind"] != "text" && e.seq < 14)
        .collect();
    let chat = build(&unanswered, true);
    assert_eq!(chat.waiting.len(), 1);
    assert_eq!(display_name(&chat.waiting[0].tool), "add_cell");
    let add = steps(&chat)
        .into_iter()
        .find(|s| s.tool.ends_with("add_cell"))
        .unwrap();
    assert_eq!(add.status, StepStatus::Wait);
    // A turn that waits never folds.
    assert!(matches!(
        chat.items.last(),
        Some(Item::Work {
            state: WorkState::Waiting,
            ..
        })
    ));
}

#[test]
fn suggestions_leave_the_reply_for_the_latest_footer() {
    let turn = |t: &str, at: i64, reply: &str| {
        vec![
            json!({"turn": t, "kind": "prompt", "text": "go", "at_ms": at}),
            json!({"turn": t, "kind": "text", "message": t, "text": reply, "at_ms": at + 1}),
            json!({"turn": t, "kind": "stop", "at_ms": at + 2}),
        ]
    };
    let mut events = turn("t1", 1, "Done.\n<!-- next: Plot it | Save it -->");
    events.extend(turn(
        "t2",
        10,
        "Plotted.\n\n<!-- next: Save the plot as PDF |  | Colour by sample | A third -->\n",
    ));
    let chat = build(&entries(events), false);
    let replies: Vec<&str> = chat
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Reply { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(replies, vec!["Done.", "Plotted."]);
    let nexts: Vec<&Vec<String>> = chat
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Footer { next, .. } => Some(next),
            _ => None,
        })
        .collect();
    assert!(nexts[0].is_empty(), "an older turn keeps none");
    assert_eq!(*nexts[1], vec!["Save the plot as PDF", "Colour by sample"]);
    // While it streams in, the line never shows.
    assert_eq!(split_next("Done.\n<!-- ne").0, "Done.");
    assert_eq!(split_next("Done.\n<!-- next: Plot th").0, "Done.");
    // Other comments, and a line that isn't last, stay.
    let html = "Use <!-- this --> carefully";
    assert_eq!(split_next(html), (html, vec![]));
    let middle = "<!-- next: a -->\nmore text";
    assert_eq!(split_next(middle), (middle, vec![]));
}

#[test]
fn puts_parts_together_and_marks_stopped_and_denied_steps() {
    let chat = build(
        &entries(vec![
            json!({"turn": "t1", "kind": "prompt", "text": "hi", "at_ms": 1}),
            json!({"turn": "t1", "kind": "text", "message": "m", "index": 1, "text": "world", "at_ms": 3}),
            json!({"turn": "t1", "kind": "text", "message": "m", "index": 0, "text": "Hello ", "at_ms": 2}),
            json!({"turn": "t1", "kind": "stop", "at_ms": 4}),
        ]),
        false,
    );
    assert_eq!(
        chat.items[2],
        Item::Footer {
            key: "ft1".into(),
            at_ms: Some(4),
            ms: Some(3),
            text: "Hello world".into(),
            next: vec![],
        }
    );
    let chat = build(
        &entries(vec![
            json!({"turn": "t1", "kind": "prompt", "text": "one", "at_ms": 1}),
            json!({"turn": "t1", "kind": "step", "id": "a", "tool": "Bash", "input": {"command": "rm x"}, "at_ms": 2}),
            json!({"turn": "t1", "kind": "ask", "id": "q1", "tool": "Bash", "input": {"command": "rm x"}, "at_ms": 3}),
            json!({"kind": "answered", "id": "q1", "answer": {"behavior": "deny"}, "at_ms": 4}),
            json!({"turn": "t2", "kind": "prompt", "text": "two", "at_ms": 5}),
            json!({"turn": "t2", "kind": "step", "id": "b", "tool": "Bash", "input": {"command": "sleep 100"}, "at_ms": 6}),
        ]),
        false,
    );
    assert_eq!(
        steps(&chat).iter().map(|s| s.status).collect::<Vec<_>>(),
        [StepStatus::Deny, StepStatus::Cancel]
    );
    assert!(chat.waiting.is_empty());
}

#[test]
fn an_undone_exchange_leaves_the_chat() {
    let chat = build(
        &entries(vec![
            json!({"turn": "t1", "kind": "prompt", "text": "one", "at_ms": 1}),
            json!({"turn": "t1", "kind": "stop", "at_ms": 2}),
            json!({"turn": "t2", "kind": "prompt", "text": "two", "at_ms": 3}),
            json!({"turn": "t2", "kind": "step", "id": "b", "tool": "Bash", "input": {"command": "ls"}, "at_ms": 4}),
            json!({"turn": "t2", "kind": "stop", "at_ms": 5}),
            json!({"kind": "revert", "turn": "t2", "at_ms": 6}),
        ]),
        false,
    );
    let users: Vec<_> = chat
        .items
        .iter()
        .filter_map(|i| match i {
            Item::User { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(users, ["one"]);
    assert!(steps(&chat).is_empty());
    assert_eq!(kinds(&chat).last(), Some(&"taken-out"));
    assert!(chat.items.iter().any(|i| matches!(i,
        Item::TakenOut { text, .. } if text == "The last exchange was undone.")));
}

/// After Stop (Juanjose, 2026-12-16, E1 B): the stopped turn stays, with
/// its message and chips kept for Edit and Resend, and the row under it.
#[test]
fn a_stopped_turn_offers_edit_and_resend_under_it() {
    let chip = json!({"kind": "file", "name": "notes.txt", "path": "notes.txt"});
    let chat = build(
        &entries(vec![
            json!({"turn": "t1", "kind": "prompt", "text": "one", "at_ms": 1}),
            json!({"turn": "t1", "kind": "stop", "at_ms": 2}),
            json!({"turn": "t2", "kind": "prompt", "text": "two", "at_ms": 3,
                "place": {"refs": ["notes.txt"], "chips": [chip]}}),
            json!({"turn": "t2", "kind": "step", "id": "e", "tool": "apply_patch", "at_ms": 4,
                "input": {"changes": [{"path": "notes.txt", "kind": "update",
                    "diff": "@@ -1 +1,2 @@\n a\n+b"}]}}),
            json!({"turn": "t2", "kind": "step_done", "id": "e", "at_ms": 5}),
            json!({"turn": "t2", "kind": "stop", "status": "interrupted", "at_ms": 6}),
        ]),
        false,
    );
    assert_eq!(kinds(&chat).last(), Some(&"take-out"));
    assert_eq!(chat.turns.len(), 2);
    let stopped = &chat.turns[1];
    assert_eq!(stopped.state, WorkState::Stopped);
    assert_eq!(stopped.text, "two");
    assert_eq!(stopped.chips, [chip]);
    assert_eq!(stopped.files.len(), 1);
    assert_eq!(stopped.files[0].path, "notes.txt");
    // A turn that ended well has no row; nor does a stopped one with a
    // turn after it.
    assert!(
        !kinds(&build(
            &entries(vec![
                json!({"turn": "t1", "kind": "prompt", "text": "one", "at_ms": 1}),
                json!({"turn": "t1", "kind": "stop", "at_ms": 2}),
            ]),
            false
        ))
        .contains(&"take-out")
    );
}

/// Edit on an earlier message (E2 A): the revert names every turn it took
/// out, and the line says what went and what was put back.
#[test]
fn a_take_out_removes_its_turns_and_says_what_was_put_back() {
    let chat = build(
        &entries(vec![
            json!({"turn": "t1", "kind": "prompt", "text": "one", "at_ms": 1}),
            json!({"turn": "t1", "kind": "stop", "at_ms": 2}),
            json!({"turn": "t2", "kind": "prompt", "text": "two", "at_ms": 3}),
            json!({"turn": "t2", "kind": "stop", "at_ms": 4}),
            json!({"turn": "t3", "kind": "prompt", "text": "three", "at_ms": 5}),
            json!({"turn": "t3", "kind": "stop", "at_ms": 6}),
            json!({"kind": "revert", "turn": "t2", "turns": ["t2", "t3"], "op": "o1",
                "what": "edit", "at_ms": 7}),
            json!({"kind": "put_back", "op": "o1", "files": ["/p/analysis.qmd"],
                "left": ["/p/notes.txt"], "at_ms": 8}),
        ]),
        false,
    );
    let users: Vec<_> = chat
        .items
        .iter()
        .filter_map(|i| match i {
            Item::User { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(users, ["one"]);
    assert_eq!(chat.turns.len(), 1);
    let said: Vec<_> = chat
        .items
        .iter()
        .filter_map(|i| match i {
            Item::TakenOut { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        said,
        [
            "Took out your message, its reply and the turn after it and put back analysis.qmd. notes.txt had changed since, so it was left as it is."
        ]
    );
    let stopped = build(
        &entries(vec![
            json!({"turn": "t1", "kind": "prompt", "text": "one", "at_ms": 1}),
            json!({"turn": "t1", "kind": "stop", "status": "interrupted", "at_ms": 2}),
            json!({"kind": "revert", "turn": "t1", "turns": ["t1"], "op": "o2",
                "what": "stopped", "at_ms": 3}),
            json!({"kind": "put_back", "op": "o2", "files": ["analysis.qmd"], "left": [], "at_ms": 4}),
        ]),
        false,
    );
    assert_eq!(kinds(&stopped), ["taken-out"]);
    assert!(stopped.items.iter().any(|i| matches!(i,
        Item::TakenOut { text, .. } if text == "Took out the stopped turn and put back analysis.qmd.")));
}

/// Claude Code started again with a taken-out turn back, and Sandhill
/// couldn't take it out again: the turn shows again, with the row under it
/// and why (Q1415 B).
#[test]
fn a_take_out_given_up_brings_its_turn_back() {
    let chat = build(
        &entries(vec![
            json!({"turn": "t1", "kind": "prompt", "text": "one", "at_ms": 1}),
            json!({"turn": "t1", "kind": "stop", "status": "interrupted", "at_ms": 2}),
            json!({"kind": "revert", "turn": "t1", "turns": ["t1"], "op": "o1",
                "what": "stopped", "at_ms": 3}),
            json!({"kind": "returned", "ops": ["o1"], "at_ms": 4}),
            json!({"kind": "error", "op": "o1", "at_ms": 5,
                "text": "Claude Code brought back the turn you took out; take it out again from its row."}),
        ]),
        false,
    );
    assert_eq!(chat.turns.len(), 1);
    assert!(!kinds(&chat).contains(&"taken-out"));
    assert!(kinds(&chat).contains(&"take-out"));
    assert!(chat.items.iter().any(|i| matches!(i,
        Item::Error { text, .. } if text.starts_with("Claude Code brought back"))));
}

#[test]
fn resumed_once_when_the_turns_between_were_taken_out() {
    let chat = build(
        &entries(vec![
            json!({"turn": "t1", "kind": "prompt", "text": "one", "at_ms": 1}),
            json!({"kind": "session", "source": "resume", "at_ms": 2}),
            json!({"turn": "t2", "kind": "prompt", "text": "two", "at_ms": 3}),
            json!({"kind": "session", "source": "resume", "at_ms": 4}),
            json!({"kind": "revert", "turn": "t2", "turns": ["t2"], "op": "o1",
                "what": "edit", "at_ms": 5}),
            json!({"kind": "session", "source": "resume", "at_ms": 6}),
            json!({"turn": "t3", "kind": "prompt", "text": "three", "at_ms": 7}),
        ]),
        false,
    );
    let notes: Vec<&str> = chat
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Note { text, .. } => Some(text.as_str()),
            Item::TakenOut { .. } => Some("taken out"),
            _ => None,
        })
        .collect();
    // The first stays (its turn was taken out after it); the two after
    // the take-out are one.
    assert_eq!(
        notes,
        ["Conversation resumed", "taken out", "Conversation resumed"]
    );
}

/// The daemon says what the agent knows when it couldn't go on with its own
/// record (`sandhill_daemon::chats`).
#[test]
fn an_agent_that_starts_afresh_says_so_where_it_does() {
    let said = "Codex's own record of this conversation couldn't be opened.";
    let chat = build(
        &entries(vec![
            json!({"turn": "t1", "kind": "prompt", "text": "one", "at_ms": 1}),
            json!({"kind": "session", "source": "afresh", "text": said, "at_ms": 2}),
            json!({"kind": "session", "source": "startup", "at_ms": 3}),
            json!({"turn": "t2", "kind": "prompt", "text": "two", "at_ms": 4}),
        ]),
        false,
    );
    assert_eq!(kinds(&chat), ["user", "footer", "note", "user", "footer"]);
    assert!(matches!(&chat.items[2], Item::Note { text, .. } if text == said));
}

#[test]
fn shows_questions_codex_requests_and_errors() {
    let chat = build(
        &entries(vec![
            json!({"turn": "t1", "kind": "prompt", "text": "plan it", "at_ms": 1}),
            json!({"turn": "t1", "kind": "ask", "id": "q", "tool": "AskUserQuestion", "input": {"questions": [{"question": "Which?", "options": [{"label": "A"}]}]}, "at_ms": 2}),
        ]),
        true,
    );
    assert_eq!(kinds(&chat), ["user", "work", "ask"]);
    let view = ask_view(&chat.waiting[0], None, "Claude");
    assert_eq!(view.questions[0].question, "Which?");

    let chat = build(
        &entries(vec![
            json!({"turn": "t1", "kind": "prompt", "text": "make a file", "at_ms": 1}),
            json!({"turn": "t1", "kind": "step", "id": "call_1", "tool": "Bash", "input": {"command": "echo hi"}, "at_ms": 2}),
            json!({"turn": "t1", "kind": "ask", "id": "q1", "step": "call_1", "tool": "Bash", "input": {"command": "echo hi", "description": "Say hi"}, "scopes": ["chat"], "at_ms": 3}),
        ]),
        true,
    );
    assert_eq!(kinds(&chat), ["user", "work"]);
    assert_eq!(steps(&chat)[0].status, StepStatus::Wait);
    // The approval says in a sentence what the agent wants.
    assert_eq!(
        ask_view(&chat.waiting[0], None, "Codex").title,
        "Codex wants to run a command"
    );

    let chat = build(
        &entries(vec![
            json!({"kind": "session", "source": "startup"}),
            json!({"kind": "error", "text": "Codex couldn't compact"}),
            json!({"turn": "t1", "kind": "prompt", "text": "hi", "at_ms": 1}),
            json!({"turn": "t1", "kind": "error", "text": "Usage limit", "at_ms": 2}),
            json!({"turn": "t1", "kind": "stop", "at_ms": 3}),
            json!({"kind": "session", "source": "compact"}),
        ]),
        false,
    );
    // A turn that failed before a step keeps its line, "Failed after …"
    // (Juanjose, 2026-12-13, Q1298).
    assert_eq!(
        kinds(&chat),
        ["error", "user", "work", "error", "footer", "note"]
    );
}

#[test]
fn describes_steps() {
    let edit = step_view(
        "Edit",
        &json!({"file_path": "/p/a.R", "old_string": "x <- 1", "new_string": "x <- 2\ny <- 3"}),
        None,
        None,
    );
    assert_eq!(edit.desc, "Edit a.R");
    assert_eq!(edit.detail.as_deref(), Some("+2 −1"));
    let run = step_view(
        "mcp__sandhill__run_code",
        &json!({"code": "dim(seu)"}),
        Some(
            &json!([{"type": "text", "text": "Ran in R session 1a2b (R 4.4.1) · idle · ok · 0.5 s\n[1] 10 20"}]),
        ),
        None,
    );
    assert_eq!(run.desc, "dim(seu)");
    assert_eq!(run.detail.as_deref(), Some("R · 0.5 s"));
    assert_eq!(run.output.as_deref(), Some("[1] 10 20"));
    let patch = step_view(
        "apply_patch",
        &json!({"changes": [{"path": "/p/x.py", "kind": "update", "diff": "@@ -1 +1 @@\n-a\n+b\n@@ -9 +9 @@\n c"}]}),
        None,
        None,
    );
    assert_eq!(patch.desc, "Edit x.py");
    assert_eq!(patch.diff.unwrap(), ["-a", "+b", " ⋯", " c"]);
    assert_eq!(
        display_name("mcp__github__create_issue"),
        "github · create_issue"
    );
}

#[test]
fn titles_from_the_first_message() {
    assert_eq!(
        title_of(
            "The `markers` chunk is stale. Re-run it and tell me which cell type each cluster is."
        ),
        "The markers chunk is stale"
    );
    assert_eq!(
        title_of("Please check the QC thresholds in 01_qc.R against this dataset"),
        "Check the QC thresholds"
    );
    assert_eq!(
        title_of("can you plot @analysis.qmd the UMAP of"),
        "Plot the UMAP"
    );
    assert_eq!(
        title_of("Write results/cd14_stim_vs_ctrl.csv from the DE notebook"),
        "Write from the DE notebook"
    );
    assert_eq!(title_of("data.csv"), "New conversation");
    // A colon ends the title (2026-11-17: "… does its" came from "… does:
    // its …"), unless too few words come before it.
    assert_eq!(
        title_of("Explain what this project does: its inputs, steps and outputs"),
        "Explain what this project does"
    );
    assert_eq!(
        title_of("Task: normalise the counts and plot PCA"),
        "Task normalise the counts and plot"
    );
}

/// One turn: its prompt at 1 s, then `events`, all in turn `t`.
fn turn(events: Vec<Value>) -> Vec<Entry> {
    let mut all = vec![json!({"turn": "t", "kind": "prompt", "text": "go", "at_ms": 1_000})];
    all.extend(events.into_iter().map(|mut e| {
        e["turn"] = json!("t");
        e
    }));
    entries(all)
}

fn work_of(chat: &Chat) -> (&Vec<WorkPart>, WorkState, Option<i64>, Option<i64>) {
    chat.items
        .iter()
        .find_map(|item| match item {
            Item::Work {
                parts,
                state,
                start_ms,
                end_ms,
                ..
            } => Some((parts, *state, *start_ms, *end_ms)),
            _ => None,
        })
        .expect("the turn's work")
}

#[test]
fn a_turns_work_keeps_its_times_and_folds_its_words_between_steps() {
    let chat = build(
        &turn(vec![
            json!({"kind": "text", "message": "m1", "text": "Reading the files.", "at_ms": 2_000}),
            json!({"kind": "step", "id": "s1", "tool": "Read", "input": {"file_path": "/p/a.csv"}, "at_ms": 3_000}),
            json!({"kind": "step_done", "id": "s1", "output": {}, "at_ms": 3_500}),
            json!({"kind": "step", "id": "s2", "tool": "Bash", "input": {"command": "Rscript a.R"}, "at_ms": 4_000}),
            json!({"kind": "step_done", "id": "s2", "output": {}, "at_ms": 45_000}),
            json!({"kind": "text", "message": "m2", "text": "All done.", "at_ms": 116_000}),
            json!({"kind": "stop", "at_ms": 117_000}),
        ]),
        false,
    );
    assert_eq!(kinds(&chat), ["user", "work", "reply", "footer"]);
    let (parts, state, start, end) = work_of(&chat);
    assert_eq!(state, WorkState::Done);
    assert_eq!((start, end), (Some(1_000), Some(117_000)));
    // What it said before its last step is inside the fold.
    assert!(matches!(&parts[0], WorkPart::Reply { text, .. } if text == "Reading the files."));
    assert_eq!(steps(&chat)[1].took_ms(), Some(41_000));
    let Item::Reply { text, .. } = &chat.items[2] else {
        panic!()
    };
    assert_eq!(text, "All done.");
}

#[test]
fn a_stopped_or_failed_turn_says_so() {
    let step = json!({"kind": "step", "id": "s1", "tool": "Bash", "input": {"command": "sleep 99"}, "at_ms": 2_000});
    // Claude Code: stopped, the turn ends without its Stop.
    let claude = build(&turn(vec![step.clone()]), false);
    assert_eq!(work_of(&claude).1, WorkState::Stopped);
    // Codex says how its turn ended.
    let codex = build(
        &turn(vec![
            step.clone(),
            json!({"kind": "stop", "status": "interrupted", "at_ms": 41_000}),
        ]),
        false,
    );
    let (_, state, start, end) = work_of(&codex);
    assert_eq!(state, WorkState::Stopped);
    assert_eq!(end.zip(start).map(|(e, s)| e - s), Some(40_000));
    // A step cut short.
    let cut = build(
        &turn(vec![
            step.clone(),
            json!({"kind": "step_failed", "id": "s1", "error": "", "interrupted": true, "at_ms": 3_000}),
            json!({"kind": "stop", "at_ms": 4_000}),
        ]),
        false,
    );
    assert_eq!(work_of(&cut).1, WorkState::Stopped);
    // An error fails the turn.
    let failed = build(
        &turn(vec![
            step,
            json!({"kind": "error", "text": "Usage limit", "at_ms": 12_000}),
            json!({"kind": "stop", "status": "failed", "at_ms": 13_000}),
        ]),
        false,
    );
    assert_eq!(work_of(&failed).1, WorkState::Failed);
    // Still going: working, open.
    let working = build(
        &turn(vec![
            json!({"kind": "step", "id": "s1", "tool": "Bash", "input": {}, "at_ms": 2_000}),
        ]),
        true,
    );
    let (_, state, _, end) = work_of(&working);
    assert_eq!((state, end), (WorkState::Working, None));
}

#[test]
fn a_suggestion_for_the_notes_comes_after_the_footer_which_keeps_its_suggestions() {
    let section = json!({
        "title": "Dexamethasone against untreated",
        "found": ["1,163 genes change within each donor's cells"],
        "still_open": ["Run pathways on the genes that go up"],
    });
    let suggest = |id: &str, title: &str, done: bool| {
        let mut input = section.clone();
        input["title"] = json!(title);
        let mut events = vec![
            json!({"kind": "step", "id": id, "tool": "mcp__sandhill__notes_suggest", "input": input, "at_ms": 2_000}),
        ];
        if done {
            events.push(json!({"kind": "step_done", "id": id, "output": {"text": "Sandhill shows this section as a card"}, "at_ms": 3_000}));
        }
        events
    };
    let mut events = suggest("s1", "Dexamethasone against untreated", true);
    // The latest for a title; another server's tool of the same name and
    // an empty title are not Sandhill's suggestions.
    events.extend(suggest("s2", "Dexamethasone against untreated", true));
    events.extend(suggest("s3", "", true));
    events.push(json!({"kind": "step", "id": "s4", "tool": "mcp__other__notes_suggest", "input": section.clone(), "at_ms": 2_500}));
    events.push(json!({"kind": "step_done", "id": "s4", "output": {}, "at_ms": 2_600}));
    events.push(json!({"kind": "text", "message": "m", "text": "Noted.\n<!-- next: Run pathways -->", "at_ms": 4_000}));
    let ended = events.clone();
    events.push(json!({"kind": "stop", "at_ms": 5_000}));
    let chat = build(&turn(events), false);
    assert_eq!(kinds(&chat), ["user", "work", "reply", "footer", "notes"]);
    let Item::Footer { next, .. } = &chat.items[3] else {
        panic!()
    };
    assert_eq!(*next, vec!["Run pathways"]);
    let Item::Notes { step, section, .. } = &chat.items[4] else {
        panic!()
    };
    assert_eq!(step, "s2");
    assert_eq!(
        section.still_open,
        vec!["Run pathways on the genes that go up"]
    );
    // Not while the turn goes on.
    let going = build(&turn(ended), true);
    assert!(!kinds(&going).contains(&"notes"));
}

#[test]
fn a_turn_that_changed_a_file_ends_with_its_card() {
    let chat = build(
        &turn(vec![
            json!({"kind": "step", "id": "s1", "tool": "Edit", "input": {"file_path": "/p/a.R", "old_string": "a\n", "new_string": "b\n"}, "at_ms": 2_000}),
            json!({"kind": "step_done", "id": "s1", "output": {}, "at_ms": 3_000}),
            json!({"kind": "text", "message": "m", "text": "Changed a.R.", "at_ms": 4_000}),
            json!({"kind": "stop", "at_ms": 5_000}),
        ]),
        false,
    );
    assert_eq!(kinds(&chat), ["user", "work", "reply", "made", "footer"]);
    let Item::Made { files, plots, .. } = &chat.items[3] else {
        panic!()
    };
    assert!(plots.is_empty());
    assert_eq!(super::story::total(&files[0].changes), (Some(1), Some(1)));
}

#[test]
fn an_answer_before_a_last_step_still_shows_outside_the_fold() {
    let chat = build(
        &turn(vec![
            json!({"kind": "step", "id": "s1", "tool": "Read", "input": {"file_path": "/p/a.csv"}, "at_ms": 2_000}),
            json!({"kind": "step_done", "id": "s1", "output": {}, "at_ms": 2_500}),
            json!({"kind": "text", "message": "m", "text": "Here is the answer.", "at_ms": 3_000}),
            json!({"kind": "step", "id": "s2", "tool": "TodoWrite", "input": {"todos": []}, "at_ms": 4_000}),
            json!({"kind": "step_done", "id": "s2", "output": {}, "at_ms": 4_100}),
            json!({"kind": "stop", "at_ms": 5_000}),
        ]),
        false,
    );
    assert_eq!(kinds(&chat), ["user", "work", "reply", "footer"]);
    let Item::Reply { text, .. } = &chat.items[2] else {
        panic!()
    };
    assert_eq!(text, "Here is the answer.");
    // While the turn goes on, what it said stays where it came.
    let going = build(
        &turn(vec![
            json!({"kind": "text", "message": "m", "text": "Reading first.", "at_ms": 3_000}),
            json!({"kind": "step", "id": "s2", "tool": "Read", "input": {"file_path": "/p/b"}, "at_ms": 4_000}),
        ]),
        true,
    );
    assert_eq!(kinds(&going), ["user", "work"]);
}

mod titles {
    use super::title_of;
    use proptest::prelude::*;

    const SMALL: [&str; 13] = [
        "in", "of", "for", "to", "the", "a", "an", "and", "with", "on", "from", "at", "by",
    ];

    /// A first message of plain words, some ending in a colon.
    fn words() -> impl Strategy<Value = Vec<String>> {
        let word = ("[a-zA-Z]{1,8}", any::<bool>(), 0..5u8).prop_map(|(w, upper, colon)| {
            let w = if upper { w.to_uppercase() } else { w };
            if colon == 0 { format!("{w}:") } else { w }
        });
        prop::collection::vec(word, 1..14)
    }

    proptest! {
        /// Whatever the first message says, its title is never empty and
        /// has at most six words (52587e2f).
        #[test]
        fn a_title_is_never_empty_and_has_at_most_six_words(text in any::<String>()) {
            let title = title_of(&text);
            prop_assert!(!title.trim().is_empty());
            prop_assert!(title.split_whitespace().count() <= 6, "{title:?}");
        }

        /// A title stops at a colon once it has three words (52587e2f:
        /// "Explain what this project does: its inputs …" ran past it), and
        /// is otherwise the message's first words, small words left off its
        /// end.
        #[test]
        fn a_title_stops_at_a_colon_once_it_has_three_words(words in words()) {
            let text = words.join(" ");
            let lower = text.to_lowercase();
            prop_assume!(
                !["please ", "can you ", "could you ", "would you "]
                    .iter()
                    .any(|lead| lower.starts_with(lead))
            );
            let plain: Vec<String> = words
                .iter()
                .map(|w| w.trim_end_matches(':').to_lowercase())
                .collect();
            // Where it stops: six words, or a colon from the third word on.
            let colon = words
                .iter()
                .enumerate()
                .position(|(i, w)| i >= 2 && w.ends_with(':'))
                .map(|i| i + 1);
            let kept = plain.len().min(6).min(colon.unwrap_or(usize::MAX));
            let title: Vec<String> = title_of(&text)
                .split_whitespace()
                .map(str::to_lowercase)
                .collect();
            prop_assert!(title.len() <= kept, "{title:?} from {text:?}");
            prop_assert_eq!(&title[..], &plain[..title.len()]);
            // Only small words are left off the end, and never below two.
            for word in &plain[title.len()..kept] {
                prop_assert!(SMALL.contains(&word.as_str()), "{word:?} left off {text:?}");
            }
            prop_assert!(title.len() >= kept.min(2));
        }
    }
}

/// Juanjose, 2026-12-13, Q1298: a turn stopped before its first step still
/// says so on its own line (it showed only the time, and History said Done).
#[test]
fn a_turn_stopped_before_its_first_step_keeps_its_line() {
    let stopped = build(
        &turn(vec![
            json!({"kind": "stop", "status": "interrupted", "at_ms": 1_600}),
        ]),
        false,
    );
    // Codex said it was stopped: Edit and Resend under it (E1 B).
    assert_eq!(kinds(&stopped), ["user", "work", "footer", "take-out"]);
    let (parts, state, start, end) = work_of(&stopped);
    assert!(parts.is_empty());
    assert_eq!(state, WorkState::Stopped);
    assert_eq!(end.zip(start).map(|(e, s)| e - s), Some(600));
    // Failed before a step: the line, then the error.
    let failed = build(
        &turn(vec![
            json!({"kind": "error", "text": "stream disconnected", "at_ms": 1_200}),
            json!({"kind": "stop", "status": "failed", "at_ms": 1_300}),
        ]),
        false,
    );
    assert_eq!(work_of(&failed).1, WorkState::Failed);
    // One that ended well with only an answer still has none.
    let done = build(
        &turn(vec![
            json!({"kind": "text", "message": "m", "index": 0, "text": "Hello.", "at_ms": 1_100}),
            json!({"kind": "stop", "status": "completed", "at_ms": 1_200}),
        ]),
        false,
    );
    assert_eq!(kinds(&done), ["user", "reply", "footer"]);
}

/// Juanjose, 2026-12-13, Q1299: a turn waiting for the user knows since
/// when, for "Waiting for you · 7m 05s".
#[test]
fn a_waiting_turn_knows_since_when() {
    let waiting = build(
        &turn(vec![
            json!({"kind": "step", "id": "s1", "tool": "Bash", "input": {"command": "Rscript -e 'install()'"}, "at_ms": 2_000}),
            json!({"kind": "ask", "id": "a1", "step": "s1", "tool": "Bash", "input": {}, "at_ms": 2_500}),
        ]),
        true,
    );
    let since = waiting.items.iter().find_map(|item| match item {
        Item::Work {
            state, waiting_ms, ..
        } => Some((*state, *waiting_ms)),
        _ => None,
    });
    assert_eq!(since, Some((WorkState::Waiting, Some(2_500))));
    // Answered: working again, waiting for nothing.
    let answered = build(
        &turn(vec![
            json!({"kind": "step", "id": "s1", "tool": "Bash", "input": {}, "at_ms": 2_000}),
            json!({"kind": "ask", "id": "a1", "step": "s1", "tool": "Bash", "input": {}, "at_ms": 2_500}),
            json!({"kind": "answered", "id": "a1", "answer": {"behavior": "allow"}, "at_ms": 3_000}),
        ]),
        true,
    );
    let since = answered.items.iter().find_map(|item| match item {
        Item::Work {
            state, waiting_ms, ..
        } => Some((*state, *waiting_ms)),
        _ => None,
    });
    assert_eq!(since, Some((WorkState::Working, None)));
}

/// Juanjose, 2026-12-13, Q1298: Claude Code's notebook edit is asked in a
/// sentence, as every approval is (it read "wants to use edit_notebook").
#[test]
fn a_notebook_edit_is_asked_in_a_sentence() {
    let ask = |mode: Option<&str>| Ask {
        id: "a".into(),
        tool: "NotebookEdit".into(),
        input: json!({"notebook_path": "/p/de.ipynb", "new_source": "x", "edit_mode": mode}),
        answer: None,
        remember: vec![],
        scopes: None,
        at_ms: None,
    };
    assert_eq!(
        ask_view(&ask(None), None, "Claude Code").title,
        "Claude Code wants to edit a cell in de.ipynb"
    );
    assert_eq!(
        ask_view(&ask(Some("insert")), None, "Claude Code").title,
        "Claude Code wants to add a cell to de.ipynb"
    );
    assert_eq!(
        ask_view(&ask(Some("delete")), None, "Claude Code").title,
        "Claude Code wants to delete a cell in de.ipynb"
    );
}

/// The agent goes idle a moment before its turn's "completed" arrives: a
/// turn with only an answer must not flash "Stopped after …" meanwhile
/// (only an end the agent said keeps an empty turn's line).
#[test]
fn an_answer_whose_end_is_not_here_yet_has_no_line() {
    let waiting_for_end = build(
        &turn(vec![
            json!({"kind": "text", "message": "m", "index": 0, "text": "Hello.", "at_ms": 1_100}),
        ]),
        false,
    );
    assert_eq!(kinds(&waiting_for_end), ["user", "reply", "footer"]);
}

/// Juanjose, 2026-12-13, Q1301: a failed turn offers Try again with its own
/// message, only while it is the latest turn; the conversation's own errors
/// keep their words and offer nothing.
#[test]
fn try_again_brings_back_the_latest_failed_message() {
    let chat = build(
        &entries(vec![
            json!({"kind": "error", "text": "Codex couldn't compact"}),
            json!({"turn": "t1", "kind": "prompt", "text": "First", "at_ms": 1}),
            json!({"turn": "t1", "kind": "error", "text": "stream disconnected", "at_ms": 2}),
            json!({"turn": "t1", "kind": "stop", "status": "failed", "at_ms": 3}),
            json!({"turn": "t2", "kind": "prompt", "text": "Second", "at_ms": 4}),
            json!({"turn": "t2", "kind": "error", "text": "stream disconnected", "at_ms": 5}),
            json!({"turn": "t2", "kind": "stop", "status": "failed", "at_ms": 6}),
        ]),
        false,
    );
    let errors: Vec<(Option<&str>, bool)> = chat
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Error { retry, turn, .. } => Some((retry.as_deref(), *turn)),
            _ => None,
        })
        .collect();
    assert_eq!(
        errors,
        [(None, false), (None, true), (Some("Second"), true)]
    );
}

#[test]
fn a_failure_reads_as_a_plain_sentence() {
    assert_eq!(
        plain_error(
            "Codex",
            "stream disconnected before completion: error sending request for url (https://chatgpt.com/backend-api/codex/responses)"
        ),
        "Codex lost its connection and couldn't finish."
    );
    assert_eq!(
        plain_error("Claude Code", "You've hit your usage limit · resets 5pm"),
        "Claude Code reached a usage limit and couldn't finish."
    );
    assert_eq!(
        plain_error(
            "Codex",
            "Your input exceeds the context window of this model"
        ),
        "The conversation got too long for Codex to finish. Compact it or start a new one."
    );
    assert_eq!(
        plain_error("Codex", "Something odd: 42"),
        "Codex couldn't finish this turn."
    );
}

/// The notifications read how the latest turn stands, and when each
/// question was asked (Juanjose, 2026-12-13, Q1305).
#[test]
fn the_latest_turn_and_its_questions_are_kept_for_the_notifications() {
    let waiting = build(
        &turn(vec![
            json!({"kind": "step", "id": "s1", "tool": "Bash", "input": {}, "at_ms": 2_000}),
            json!({"kind": "ask", "id": "a1", "step": "s1", "tool": "Bash", "input": {}, "at_ms": 2_500}),
        ]),
        true,
    );
    assert_eq!(waiting.waiting[0].at_ms, Some(2_500));
    assert_eq!(
        waiting.last_turn,
        Some(TurnState {
            turn: "t".into(),
            state: WorkState::Waiting,
            start_ms: Some(1_000),
            end_ms: None,
            said: false,
        })
    );
    // Idle before its stop arrives: it ended, without saying how.
    let idle = build(
        &turn(vec![
            json!({"kind": "step", "id": "s1", "tool": "Bash", "input": {}, "at_ms": 2_000}),
            json!({"kind": "step_done", "id": "s1", "tool": "Bash", "output": "", "at_ms": 3_000}),
        ]),
        false,
    );
    let last = idle.last_turn.unwrap();
    assert!(last.state.ended() && !last.said);
    let done = build(
        &turn(vec![
            json!({"kind": "step", "id": "s1", "tool": "Bash", "input": {}, "at_ms": 2_000}),
            json!({"kind": "step_done", "id": "s1", "tool": "Bash", "output": "", "at_ms": 3_000}),
            json!({"kind": "stop", "status": "completed", "at_ms": 3_100}),
        ]),
        false,
    );
    let last = done.last_turn.unwrap();
    assert_eq!(
        (last.state, last.said, last.end_ms),
        (WorkState::Done, true, Some(3_100))
    );
}

/// A version's note of what it carried goes with its first message of its
/// own; with two notes before it (a version made from a version's first
/// message has its source's copied), the last.
#[test]
fn what_a_version_carried_goes_with_its_first_own_message() {
    let carried = |path: &str| serde_json::json!([{"path": path, "changes": [{"diff": "@@ -1 +1 @@\n-a\n+b\n", "added": 1, "removed": 1, "made": false}]}]);
    let chat = build(
        &entries(vec![
            json!({"kind": "prompt", "turn": "t1", "text": "Fit DESeq2", "at_ms": 1}),
            json!({"kind": "stop", "turn": "t1", "status": "completed", "at_ms": 2}),
            json!({"kind": "session", "source": "fork", "at_ms": 3}),
            json!({"kind": "put_back", "op": "version-1", "files": [], "carried": carried("old.R"), "at_ms": 4}),
            json!({"kind": "put_back", "op": "version-2", "files": [], "carried": carried("fit.R"), "at_ms": 5}),
            json!({"kind": "prompt", "turn": "t2", "text": "Use cell + dex", "at_ms": 6}),
            json!({"kind": "stop", "turn": "t2", "status": "completed", "at_ms": 7}),
        ]),
        false,
    );
    assert!(chat.turns[0].carried.is_empty());
    assert_eq!(chat.turns[1].carried.len(), 1);
    assert_eq!(chat.turns[1].carried[0].path, "fit.R");
    assert_eq!(chat.turns[1].carried[0].changes[0].added, Some(1));
}
