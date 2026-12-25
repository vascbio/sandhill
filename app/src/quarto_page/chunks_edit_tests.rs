//! Which results are whose after a Quarto document is edited
//! (`docs/design/property-tests-plan.md`, section 2.1, c1c5d09b: a chunk
//! added above others took the results of the chunk below it). Phase 1
//! tested pasting copies (`chunks.rs`); these try adding, editing, moving
//! and deleting.

use std::collections::{BTreeMap, HashMap};

use proptest::prelude::*;

use super::chunks::{Changed, Saved, Tie, code_of, keyed, read, read_again, tie, tie_saved};

/// A chunk of the document: its language, label (if any) and code.
#[derive(Clone, Debug)]
struct Written {
    language: &'static str,
    label: Option<String>,
    code: String,
}

fn text(chunks: &[Written]) -> String {
    let mut text = String::from("---\ntitle: QC\n---\n\nThe counts.\n\n");
    for c in chunks {
        text.push_str(&format!("```{{{}}}\n", c.language));
        if let Some(label) = &c.label {
            text.push_str(&format!("#| label: {label}\n"));
        }
        text.push_str(&c.code);
        text.push_str("\n```\n\nText about it.\n\n");
    }
    text
}

/// Chunks of distinct code, some labelled with labels of their own.
fn document() -> impl Strategy<Value = Vec<Written>> {
    prop::collection::vec(
        (
            prop::sample::select(vec!["r", "python"]),
            any::<bool>(),
            prop::sample::select(vec!["TP53", "GAPDH", "ACTB"]),
        ),
        1..7,
    )
    .prop_map(|chunks| {
        chunks
            .into_iter()
            .enumerate()
            .map(|(i, (language, labelled, gene))| Written {
                language,
                label: labelled.then(|| format!("{}-{i}", gene.to_lowercase())),
                code: format!("summary({gene}_counts[{i}])"),
            })
            .collect()
    })
}

/// An edit, and for each chunk after it the chunk it was (`None`: new).
#[derive(Clone, Debug)]
enum Edit {
    Add {
        at: prop::sample::Index,
        labelled: bool,
    },
    Change(prop::sample::Index),
    Move(prop::sample::Index, prop::sample::Index),
    Delete(prop::sample::Index),
}

fn edit() -> impl Strategy<Value = Edit> {
    let at = any::<prop::sample::Index>;
    prop_oneof![
        (at(), any::<bool>()).prop_map(|(at, labelled)| Edit::Add { at, labelled }),
        at().prop_map(Edit::Change),
        (at(), at()).prop_map(|(from, to)| Edit::Move(from, to)),
        at().prop_map(Edit::Delete),
    ]
}

fn edited(before: &[Written], edit: &Edit) -> (Vec<Written>, Vec<Option<usize>>) {
    let mut after: Vec<Written> = before.to_vec();
    let mut was: Vec<Option<usize>> = (0..before.len()).map(Some).collect();
    match edit {
        Edit::Add { at, labelled } => {
            let at = at.index(after.len() + 1);
            after.insert(
                at,
                Written {
                    language: "r",
                    label: labelled.then(|| "new-plot".to_string()),
                    code: "plot(ACTB_counts)".into(),
                },
            );
            was.insert(at, None);
        }
        Edit::Change(at) => {
            let at = at.index(after.len());
            after[at].code.push_str("\nhead(GAPDH_counts)");
        }
        Edit::Move(from, to) => {
            let from = from.index(after.len());
            let chunk = after.remove(from);
            let moved = was.remove(from);
            let to = to.index(after.len() + 1);
            after.insert(to, chunk);
            was.insert(to, moved);
        }
        Edit::Delete(at) => {
            let at = at.index(after.len());
            after.remove(at);
            was.remove(at);
        }
    }
    (after, was)
}

/// A saved result: the id it is kept under and the code that made it.
struct Result {
    id: String,
    code: String,
    language: String,
}

impl Saved for Result {
    fn id(&self) -> &str {
        &self.id
    }
    fn code(&self) -> Option<&str> {
        Some(&self.code)
    }
    fn language(&self) -> &str {
        &self.language
    }
    fn quarto_source(&self) -> Option<&str> {
        Some("before")
    }
}

fn saved(before: &str, stale: &[bool]) -> Vec<Result> {
    read(before)
        .into_iter()
        .enumerate()
        .map(|(i, chunk)| {
            let mut code = code_of(&chunk);
            if stale.get(i) == Some(&true) {
                code.push_str("\nprint(1)");
            }
            Result {
                id: chunk.cell_id,
                code,
                language: chunk.language,
            }
        })
        .collect()
}

fn reopen(before: String, after: &str, saved: &[Result]) -> Vec<Option<usize>> {
    tie_saved(
        after,
        &read(after),
        saved,
        &BTreeMap::from([("before".into(), before)]),
    )
    .runs
}

proptest! {
    /// While typing: adding, editing, moving or deleting a chunk never
    /// moves another chunk's results to it; each chunk stays itself and a
    /// new one has none.
    #[test]
    fn an_edit_moves_no_results_while_typing(before in document(), edit in edit()) {
        let (after, was) = edited(&before, &edit);
        let found = read(&text(&before));
        let keys: Vec<u64> = (1..=found.len() as u64).collect();
        let known = keyed(&found, &keys);
        let tied = tie(
            &known,
            &[],
            &read(&text(&after)),
            &HashMap::new(),
            Changed::Here,
        );
        let was: Vec<_> = was.into_iter().map(|i| i.map(Tie::Chunk)).collect();
        prop_assert_eq!(tied, was);
    }

    /// On open: with results saved by each chunk's code before the edit,
    /// adding, moving or deleting a chunk ties every result to the chunk
    /// that made it, and none to a new chunk; an edited chunk keeps its
    /// own (its run line then says "edited since run").
    #[test]
    fn an_edit_moves_no_saved_results(before in document(), edit in edit()) {
        let (after, was) = edited(&before, &edit);
        let before = text(&before);
        let saved = saved(&before, &[]);
        let tied = reopen(before, &text(&after), &saved);
        prop_assert_eq!(tied, was);
    }
}

proptest! {
    /// On open, with some results saved before their chunk's code changed
    /// ("edited since run"): adding, moving or deleting a chunk never
    /// moves another chunk's result to it. (A result whose chunk both
    /// changed and moved can be lost: nothing is left to know it by.)
    #[test]
    fn an_edit_moves_no_results_saved_before_a_chunk_changed(
        before in document(),
        edit in edit(),
        stale in prop::collection::vec(any::<bool>(), 7),
    ) {
        let (after, was) = edited(&before, &edit);
        let before = text(&before);
        let saved = saved(&before, &stale);
        let tied = reopen(before, &text(&after), &saved);
        for (j, (tied, was)) in tied.iter().zip(&was).enumerate() {
            prop_assert!(tied.is_none() || tied == was, "chunk {j} got result {tied:?}, made by {was:?}");
        }
    }
}

/// The chunks' keys after `before` is typed into, one text after another,
/// with a pause after each: `before`'s chunks have the keys 1, 2, 3...
fn typed(before: &str, stages: &[String]) -> Vec<u64> {
    let found = read(before);
    let mut next = found.len() as u64;
    let mut known = keyed(&found, &(1..=next).collect::<Vec<_>>());
    let mut graves = Vec::new();
    for now in stages {
        let found = read(now);
        let fresh = || {
            next += 1;
            next
        };
        let aside = |key| format!("gone-{key}");
        let none = HashMap::new();
        let again = read_again(
            &known,
            std::mem::take(&mut graves),
            &found,
            &none,
            Changed::Here,
            fresh,
            aside,
        );
        known = again.chunks(&found);
        graves = again.graves;
    }
    known.iter().map(|chunk| chunk.key).collect()
}

proptest! {
    /// A chunk typed by hand has no closing fence until its last line, and
    /// takes in the chunk below it until then. However it is written, with
    /// a pause after any of its lines, it gets no other chunk's results,
    /// and taking its lines out again leaves every chunk its own.
    #[test]
    fn a_chunk_typed_line_by_line_moves_no_results(
        before in document(),
        at in any::<prop::sample::Index>(),
        label in any::<bool>(),
        lines in prop::collection::vec("(plot|head)\\((ACTB|CD3E)\\)", 0..4),
        python in any::<bool>(),
        undone in any::<bool>(),
        pauses in prop::collection::vec(any::<bool>(), 7),
    ) {
        let at = at.index(before.len() + 1);
        let whole = text(&before);
        let (above, below) = whole.split_at(text(&before[..at]).len());
        let mut chunk = vec![if python { "```{python}" } else { "```{r}" }.to_string()];
        chunk.extend(label.then(|| "#| label: new-plot".into()));
        chunk.extend(lines);
        chunk.push("```".into());
        let stage = |n: usize| format!("{above}{}\n\n{below}", chunk[..n].join("\n"));
        let mut stages: Vec<String> = (1..=chunk.len())
            .filter(|n| *n == chunk.len() || pauses[*n - 1])
            .map(stage)
            .collect();
        let mut keys: Vec<u64> = (1..=before.len() as u64).collect();
        if undone {
            let back: Vec<_> = stages.iter().rev().skip(1).cloned().collect();
            stages.extend(back);
            stages.push(whole.clone());
            prop_assert_eq!(typed(&whole, &stages), keys);
        } else {
            let now = typed(&whole, &stages);
            keys.insert(at, now[at]);
            prop_assert!(now[at] > before.len() as u64, "it has the results of chunk {}", now[at]);
            prop_assert_eq!(now, keys);
        }
    }
}

/// As seen in the app (2026-12-24): the table's result went under the chunk
/// typed above it, and the table had none.
#[test]
fn a_chunk_typed_above_a_table_leaves_it_its_result() {
    let table = "```{r}\n#| label: table\nDT::datatable(genes)\n```\n";
    let words = "\n## The most common genes\n\n";
    let before = format!("{words}{table}");
    let stages = [
        "```{r}",
        "```{r}\nsum(counts)",
        "```{r}\nsum(counts)\n```\n",
    ];
    let stages = stages.map(|new| format!("{new}{words}{table}"));
    assert_eq!(typed(&before, &stages[..2]), [1], "it is in the open chunk");
    assert_eq!(typed(&before, &stages), [2, 1]);
}

/// What the property test found, as a person meets it: `summary(TP53_counts)`
/// was run, then edited since; outside the page (another editor, a merge,
/// an agent), a new chunk is added above it. Reopened, the new chunk shows
/// TP53's old result, marked "edited since run", and the TP53 chunk shows
/// none.
#[test]
fn a_chunk_added_above_an_edited_chunk_takes_none_of_its_results() {
    let before = [
        Written {
            language: "r",
            label: None,
            code: "summary(TP53_counts)".into(),
        },
        Written {
            language: "r",
            label: None,
            code: "summary(GAPDH_counts)".into(),
        },
    ];
    let previous_text = text(&before);
    let saved = saved(&previous_text, &[true, false]);
    let mut after = before.to_vec();
    after[0].code = "summary(TP53_counts, digits = 3)".into();
    after.insert(
        0,
        Written {
            language: "r",
            label: None,
            code: "plot(ACTB_counts)".into(),
        },
    );
    let tied = reopen(previous_text, &text(&after), &saved);
    assert_eq!(tied, [None, Some(0), Some(1)]);
}

#[test]
fn an_outside_paste_of_identical_unlabelled_chunks_leaves_ambiguous_results_unattached() {
    let before = "```{r}\nsummary(TP53_counts)\n```\n";
    let saved = saved(before, &[]);
    let after = format!("{before}\n{before}");
    assert_eq!(reopen(before.into(), &after, &saved), [None, None]);
    assert_eq!(
        tie_saved(&after, &read(&after), &saved, &BTreeMap::new()).runs,
        [None, None],
        "a missing snapshot must not fall back to an ordinal"
    );
}
