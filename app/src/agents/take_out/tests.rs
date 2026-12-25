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
        gone: false,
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
        gone: false,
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
        gone: false,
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

/// A switch to another version makes its recorded changes again (Q1513).
#[test]
fn a_change_is_made_again() {
    let before = "# Treated vs control\nres <- results(dds)\nplot(res)\n";
    let after = "# Treated vs control\nres <- results(dds, name = \"t\")\ntop <- subset(res, padj < 0.05)\nplot(res)\n";
    assert_eq!(
        redo(P, Some(before), &[change(before, after)]),
        Ok(after.into())
    );
    // Changed since: its lines aren't there, so it isn't made.
    assert_eq!(
        redo(P, Some("# Something else\n"), &[change(before, after)]),
        Err(Why::Changed)
    );
    // Codex's own hunk, with no file header.
    let diff = "@@ -1,3 +1,4 @@\n # Treated vs control\n-res <- results(dds)\n+res <- results(dds, name = \"t\")\n+top <- subset(res, padj < 0.05)\n plot(res)";
    let codex = Change {
        added: Some(2),
        removed: Some(1),
        diff: diff.into(),
        earlier: None,
        made: false,
        gone: false,
    };
    assert_eq!(redo(P, Some(before), &[codex]), Ok(after.into()));
}

#[test]
fn a_file_a_version_made_comes_back_where_nothing_is() {
    assert_eq!(
        redo(P, None, &[made("one\ntwo\n")]),
        Ok("one\ntwo\n".into())
    );
    let edited = "one\nTWO\n";
    assert_eq!(
        redo(P, None, &[made("one\ntwo\n"), change("one\ntwo\n", edited)]),
        Ok(edited.into())
    );
    // Something is there already: it isn't written over.
    assert_eq!(
        redo(P, Some("mine\n"), &[made("one\ntwo\n")]),
        Err(Why::Changed)
    );
}

/// GSE52778's design line, changed one way in the version shown and
/// another in the version asked for: the switch gives the other's.
#[test]
fn a_switch_takes_one_versions_changes_back_and_makes_the_others() {
    let parting =
        "library(DESeq2)\ndds <- DESeqDataSet(airway, design = ~ dex)\ndds <- DESeq(dds)\n";
    let shown =
        "library(DESeq2)\ndds <- DESeqDataSet(airway, design = ~ cell + dex)\ndds <- DESeq(dds)\n";
    let other = "library(DESeq2)\ndds <- DESeqDataSet(airway, design = ~ dex)\ndds <- DESeq(dds, test = \"LRT\", reduced = ~ 1)\n";
    let mine = [change(parting, shown)];
    let theirs = [change(parting, other)];
    assert_eq!(
        switch_text(P, Some(shown), &mine, &theirs),
        Ok(Some(other.into()))
    );
    assert_eq!(
        switch_text(P, Some(other), &theirs, &mine),
        Ok(Some(shown.into()))
    );
    // Left as the other version had it by a switch that didn't move it:
    // it stays.
    assert_eq!(
        switch_text(P, Some(other), &mine, &theirs),
        Ok(Some(other.into()))
    );
    // Changed by hand since: named, not written.
    assert_eq!(
        switch_text(P, Some("library(limma)\n"), &mine, &theirs),
        Err(Why::Changed)
    );
    // A file only the shown version made goes; one only the other made
    // comes back.
    assert_eq!(
        switch_text(P, Some("one\n"), &[made("one\n")], &[]),
        Ok(None)
    );
    assert_eq!(
        switch_text(P, None, &[], &[made("one\n")]),
        Ok(Some("one\n".into()))
    );
}

#[test]
fn a_file_with_windows_line_ends_keeps_them() {
    let before = "library(DESeq2)\nx <- 1\ny <- 2\n";
    let after = "library(DESeq2)\nx <- 10\nnew <- 3\ny <- 2\n";
    let windows = |text: &str| text.replace('\n', "\r\n");
    let changes = [change(before, after)];
    let (old, new) = (windows(before), windows(after));
    assert_eq!(
        switch_file(P, Some(&new), &changes, &[]),
        Ok(Some(old.clone()))
    );
    assert_eq!(switch_file(P, Some(&old), &[], &changes), Ok(Some(new)));
    // One line of the Mac among them stays one.
    let mixed = "library(DESeq2)\nx <- 10\r\nnew <- 3\r\ny <- 2\r\n";
    let back = "library(DESeq2)\nx <- 1\r\ny <- 2\r\n";
    assert_eq!(
        switch_file(P, Some(mixed), &changes, &[]),
        Ok(Some(back.into()))
    );
}

/// Sandhill's own `edit_cell` made again in that cell.
#[test]
fn a_notebook_cells_change_is_made_again_in_that_cell() {
    let notebook = |code: &str| {
        let mut text = serde_json::to_string_pretty(&serde_json::json!({
            "cells": [
                {"cell_type": "code", "execution_count": null, "id": "first", "metadata": {},
                 "outputs": [], "source": code},
                {"cell_type": "markdown", "id": "note", "metadata": {}, "source": "x = 1"}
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
    let now = notebook("x = 1\n");
    let again = redo("/p/a.ipynb", Some(&now), std::slice::from_ref(&cell)).unwrap();
    let nb = crate::notebook::parse("/p/a.ipynb", &again).unwrap();
    assert_eq!(nb.cells[0].source, "x = 2\ny = x * 3\n");
    // The markdown cell with the same words is untouched.
    assert_eq!(nb.cells[1].source, "x = 1");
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

fn asked(turns: usize, files: Vec<MadeFile>) -> TakeOut {
    TakeOut {
        conversation: "c".into(),
        turn: "t1".into(),
        turns: (1..=turns).map(|n| format!("t{n}")).collect(),
        text: "Plot the genes that change".into(),
        put_back: !files.is_empty(),
        files,
        op: None,
    }
}

/// Remove under a stopped turn; Edit and Resend make a version since
/// 2026-12-18 (Q1512) and ask nothing.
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
            gone: false,
        }],
        deleted: 0,
    };
    let (title, tick, stays, verb) = words(&asked(1, vec![qmd.clone()]));
    assert_eq!(title, "Take this turn out of the conversation?");
    assert_eq!(
        tick.as_deref(),
        Some("Also put back analysis.qmd as it was before (+2 −1)")
    );
    assert!(stays.starts_with("Code it ran in your R or Python session stays"));
    assert_eq!(verb, "Remove");
    // Cells it deleted stay away, and it says so.
    let but = |deleted| MadeFile {
        deleted,
        ..qmd.clone()
    };
    let (_, tick, ..) = words(&asked(1, vec![but(1)]));
    assert_eq!(
        tick.as_deref(),
        Some("Also put back analysis.qmd as it was before (+2 −1), except the deleted cell")
    );
    let (_, tick, ..) = words(&asked(2, vec![but(1), but(2)]));
    assert_eq!(
        tick.as_deref(),
        Some(
            "Also put back 2 files as they were before, except the 3 deleted cells: analysis.qmd, analysis.qmd"
        )
    );
    let (_, tick, stays, _) = words(&asked(2, vec![qmd.clone(), qmd]));
    assert_eq!(
        tick.as_deref(),
        Some("Also put back 2 files as they were before: analysis.qmd, analysis.qmd")
    );
    assert!(stays.starts_with("Code they ran"));
    let (title, tick, _, verb) = words(&asked(1, Vec::new()));
    assert_eq!(title, "Take this turn out of the conversation?");
    assert_eq!(tick, None);
    assert_eq!(verb, "Remove");
}

#[test]
fn codex_and_claude_code_can_take_turns_out() {
    assert!(available("codex"));
    assert!(available("claude"));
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
    /// Making a recorded change again gives exactly the text after it, and
    /// the two ways undo each other.
    #[test]
    fn making_a_recorded_change_again_gives_the_text_after(old in text(), mid in text(), new in text()) {
        prop_assert_eq!(redo(P, Some(&old), &[change(&old, &mid)]), Ok(mid.clone()));
        prop_assert_eq!(
            redo(P, Some(&old), &[change(&old, &mid), change(&mid, &new)]),
            Ok(new.clone())
        );
        // redo(undo(y)) == y and undo(redo(x)) == x.
        let Ok(Back::Text(undone)) = undo(P, &mid, &[change(&old, &mid)]) else {
            panic!("not undone");
        };
        prop_assert_eq!(redo(P, Some(&undone), &[change(&old, &mid)]), Ok(mid.clone()));
        let made = redo(P, Some(&old), &[change(&old, &mid)]).unwrap();
        prop_assert_eq!(undo(P, &made, &[change(&old, &mid)]), Ok(Back::Text(old)));
    }

    /// From where two versions part, each changed the file its own way:
    /// switching from one gives exactly the other's text, both ways, over
    /// several changes each.
    #[test]
    fn a_switch_gives_the_other_versions_text(
        parting in text(),
        s1 in text(),
        s2 in text(),
        t1 in text(),
        t2 in text(),
    ) {
        let mine = [change(&parting, &s1), change(&s1, &s2)];
        let theirs = [change(&parting, &t1), change(&t1, &t2)];
        prop_assert_eq!(switch_text(P, Some(&s2), &mine, &theirs), Ok(Some(t2.clone())));
        prop_assert_eq!(switch_text(P, Some(&t2), &theirs, &mine), Ok(Some(s2)));
    }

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
