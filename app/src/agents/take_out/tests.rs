use proptest::prelude::*;
use similar::TextDiff;

use super::*;

/// A plain text file.
const P: &str = "/p/notes.txt";

/// A change as the file card records it: `old` to `new` as unified hunks.
fn change(old: &str, new: &str) -> Change {
    let diff = TextDiff::from_lines(old, new)
        .unified_diff()
        .context_radius(3)
        .to_string();
    let added = diff.lines().filter(|l| l.starts_with('+')).count();
    let removed = diff.lines().filter(|l| l.starts_with('-')).count();
    Change {
        added: Some(added),
        removed: Some(removed),
        diff,
        earlier: None,
        made: false,
    }
}

fn made(text: &str) -> Change {
    let lines: Vec<&str> = text.lines().collect();
    let mut diff = format!("@@ -0,0 +1,{} @@\n", lines.len());
    for line in &lines {
        diff.push_str(&format!("+{line}\n"));
    }
    Change {
        added: Some(lines.len()),
        removed: Some(0),
        diff,
        earlier: None,
        made: true,
    }
}

#[test]
fn a_stopped_turns_edit_is_undone() {
    let before = "# Treated vs control\nres <- results(dds)\nplot(res)\n";
    let after = "# Treated vs control\nres <- results(dds, name = \"t\")\ntop <- subset(res, padj < 0.05)\nplot(res)\n";
    assert_eq!(
        undo(P, after, &[change(before, after)]),
        Ok(Back::Text(before.into()))
    );
}

#[test]
fn several_changes_are_undone_the_last_first() {
    let one = "a\nb\nc\nd\ne\nf\ng\nh\n";
    let two = "a\nB\nc\nd\ne\nf\ng\nh\n";
    let three = "a\nB\nc\nd\ne\nf\nG\nh\nI\n";
    assert_eq!(
        undo(P, three, &[change(one, two), change(two, three)]),
        Ok(Back::Text(one.into()))
    );
}

/// Changed since the turn: left as it is (E4 A's "only where the file is
/// still as the turn left it").
#[test]
fn a_file_changed_since_is_left() {
    let before = "x <- 1\ny <- 2\n";
    let after = "x <- 1\ny <- 3\n";
    let since = "x <- 10\ny <- 30\n";
    assert_eq!(undo(P, since, &[change(before, after)]), Err(Why::Changed));
}

#[test]
fn a_change_without_its_lines_is_left() {
    let mut unknown = change("a\n", "b\n");
    unknown.added = None;
    assert_eq!(undo(P, "b\n", &[unknown]), Err(Why::Unable));
}

/// An empty file the turn filled is emptied again, not sent to the Trash
/// (the property test's counterexample: old "", new "a").
#[test]
fn an_empty_file_filled_is_emptied_again() {
    assert_eq!(
        undo(P, "a\n", &[change("", "a\n")]),
        Ok(Back::Text(String::new()))
    );
}

/// The property test's second counterexample: a file of one empty line
/// emptied by a turn gets its line back (old "", mid "\n", new "").
#[test]
fn an_emptied_line_comes_back() {
    assert_eq!(
        undo(P, "", &[change("", "\n"), change("\n", "")]),
        Ok(Back::Text(String::new()))
    );
    assert_eq!(
        undo(P, "", &[change("\n", "")]),
        Ok(Back::Text("\n".into()))
    );
}

#[test]
fn a_file_the_turn_made_goes() {
    assert_eq!(
        undo(P, "one\ntwo\n", &[made("one\ntwo\n")]),
        Ok(Back::Remove)
    );
    // Made, then changed by the same turns: both undone, it still goes.
    let edited = "one\nTWO\n";
    assert_eq!(
        undo(
            P,
            edited,
            &[made("one\ntwo\n"), change("one\ntwo\n", edited)]
        ),
        Ok(Back::Remove)
    );
    // Made and then changed by someone else: left.
    assert_eq!(
        undo(P, "one\nthree\n", &[made("one\ntwo\n")]),
        Err(Why::Changed)
    );
}

/// Codex's own hunks, numbered as its diff says (the stand-in's).
#[test]
fn codexs_hunks_are_undone() {
    let diff = "@@ -1,4 +1,5 @@\n # Treated vs control\n-res <- results(dds)\n+res <- results(dds, name = \"condition_treated_vs_control\")\n+top <- subset(res, padj < 0.05)\n plot(res)";
    let now = "# Treated vs control\nres <- results(dds, name = \"condition_treated_vs_control\")\ntop <- subset(res, padj < 0.05)\nplot(res)\n";
    let codex = Change {
        added: Some(2),
        removed: Some(1),
        diff: diff.into(),
        earlier: None,
        made: false,
    };
    assert_eq!(
        undo(P, now, &[codex]),
        Ok(Back::Text(
            "# Treated vs control\nres <- results(dds)\nplot(res)\n".into()
        ))
    );
}

/// The same lines twice in the file: the hunk's own place is used.
#[test]
fn a_repeated_passage_is_found_where_the_hunk_says() {
    let before = "x\nx\nx\nx\nx\nx\nx\nx\nx\nx\nx\nx\n";
    let after = "x\nx\nx\nx\nx\nx\nx\nx\ny\nx\nx\nx\nx\n";
    assert_eq!(
        undo(P, after, &[change(before, after)]),
        Ok(Back::Text(before.into()))
    );
}

/// Sandhill's own `edit_cell` on a notebook's cell (Codex's way of
/// editing the open notebook): undone in that cell, the notebook written
/// back in nbformat's layout.
#[test]
fn a_notebook_cells_change_is_undone_in_that_cell() {
    let notebook = |code: &str| {
        let mut text = serde_json::to_string_pretty(&serde_json::json!({
            "cells": [
                {"cell_type": "code", "execution_count": null, "id": "first", "metadata": {},
                 "outputs": [], "source": code},
                {"cell_type": "markdown", "id": "note", "metadata": {}, "source": "x = 2"}
            ],
            "metadata": {}, "nbformat": 4, "nbformat_minor": 5
        }))
        .unwrap();
        text.push('\n');
        text
    };
    let mut cell = change("x = 1\n", "x = 2\ny = x * 3\n");
    cell.diff = cell
        .diff
        .lines()
        .map(|l| {
            if l.starts_with("@@") {
                format!("{l} cell first\n")
            } else {
                format!("{l}\n")
            }
        })
        .collect();
    let now = notebook("x = 2\ny = x * 3\n");
    let Ok(Back::Text(back)) = undo("/p/a.ipynb", &now, std::slice::from_ref(&cell)) else {
        panic!("not undone");
    };
    let nb = crate::notebook::parse("/p/a.ipynb", &back).unwrap();
    assert_eq!(nb.cells[0].source, "x = 1\n");
    // The markdown cell with the same words is untouched.
    assert_eq!(nb.cells[1].source, "x = 2");
    // Its cell's text changed since: left.
    assert_eq!(
        undo("/p/a.ipynb", &notebook("z = 0\n"), &[cell]),
        Err(Why::Changed)
    );
}

/// A cell the agent added can't be taken back out by Sandhill: the tick
/// doesn't name its notebook.
#[test]
fn an_added_cell_is_not_offered() {
    let added = Change {
        made: false,
        ..made("print('from the agent')\n")
    };
    assert!(!undoable("/p/a.ipynb", std::slice::from_ref(&added)));
    assert!(undoable("/p/notes.txt", &[added]));
}

fn asked(what: What, turns: usize, files: Vec<MadeFile>) -> TakeOut {
    TakeOut {
        conversation: "c".into(),
        turn: "t1".into(),
        turns: (1..=turns).map(|n| format!("t{n}")).collect(),
        what,
        text: "Plot the genes that change".into(),
        chips: Vec::new(),
        put_back: !files.is_empty(),
        files,
        op: None,
    }
}

#[test]
fn the_question_says_what_goes_and_what_stays() {
    let qmd = MadeFile {
        path: "/p/analysis.qmd".into(),
        changes: vec![Change {
            added: Some(2),
            removed: Some(1),
            diff: "@@ -1 +1,2 @@\n-a\n+b\n+c\n".into(),
            earlier: None,
            made: false,
        }],
    };
    let (title, tick, stays, verb) = words(&asked(What::Resend, 1, vec![qmd.clone()]));
    assert_eq!(
        title,
        "Take this turn out and put your message back in the box?"
    );
    assert_eq!(
        tick.as_deref(),
        Some("Also put back analysis.qmd as it was before (+2 −1)")
    );
    assert!(stays.starts_with("Code it ran in your R or Python session stays"));
    assert_eq!(verb, "Take Out");
    let (title, tick, stays, verb) = words(&asked(What::Edit, 2, vec![qmd.clone(), qmd]));
    assert_eq!(
        title,
        "Edit this message? It and the turn after it leave the conversation."
    );
    assert_eq!(
        tick.as_deref(),
        Some("Also put back 2 files as they were before: analysis.qmd, analysis.qmd")
    );
    assert!(stays.starts_with("Code they ran"));
    assert_eq!(verb, "Edit");
    let (title, tick, _, verb) = words(&asked(What::Remove, 1, Vec::new()));
    assert_eq!(title, "Take this turn out of the conversation?");
    assert_eq!(tick, None);
    assert_eq!(verb, "Remove");
    let (title, ..) = words(&asked(What::Edit, 4, Vec::new()));
    assert_eq!(
        title,
        "Edit this message? It and the 3 turns after it leave the conversation."
    );
}

#[test]
fn only_codex_can_take_turns_out_until_claude_codes_trial() {
    assert!(available("codex"));
    assert!(!available("claude"));
}

/// Lines from a few words, so passages repeat as they do in code.
fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop::sample::select(vec!["a", "b", "c", "x <- 1", ""]),
        0..24,
    )
    .prop_map(|lines| lines.iter().map(|l| format!("{l}\n")).collect())
}

proptest! {
    /// Undoing a recorded change gives back exactly the text before it,
    /// and two changes in a row undo to the first text.
    #[test]
    fn undoing_a_recorded_change_gives_back_the_text_before(old in text(), mid in text(), new in text()) {
        prop_assert_eq!(undo(P, &mid, &[change(&old, &mid)]), Ok(Back::Text(old.clone())));
        prop_assert_eq!(
            undo(P, &new, &[change(&old, &mid), change(&mid, &new)]),
            Ok(Back::Text(old))
        );
    }
}
