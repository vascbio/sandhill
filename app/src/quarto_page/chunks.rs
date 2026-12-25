//! The page's chunks as read from its text, and which results are whose
//! (`docs/design/done/quarto-page-plan.md`, "Tying results to chunks"):
//!
//! - On open ([`tie_saved`]): compare the current text with the saved
//!   text. Older runs fall back to label, id and code. An old shared id
//!   needs the code and language to identify one chunk.
//! - While typing ([`tie`]): a moment after typing stops, the chunks are
//!   read again and each is the one it was by label, then identical code
//!   (using closing fences carried by the editor to distinguish copies),
//!   then its place between the chunks found around it. A chunk typed above
//!   another takes it in until its closing fence is there ([`Was`]).
//!
//! Pure functions, so the page's own code only applies what they say.

use std::collections::{HashMap, HashSet};

use sandhill_daemon::qmd;
pub use sandhill_daemon::ties::{Saved, SavedTies, code_of, read, tie_saved};

/// A chunk as the page knows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    /// Stays with the chunk while it moves and its id changes: its blocks
    /// are named by it, so they keep what they show.
    pub key: u64,
    /// The unique id its runs are kept under (`qmd::parse_chunks`).
    pub id: String,
    pub label: Option<String>,
    pub language: String,
    /// Its opening and closing fences' lines, from 0. A chunk never closed
    /// ends on the text's last line.
    pub open: u32,
    pub close: u32,
    /// Its code as a run sends it, and as today's cells keep it
    /// (`notebook::parse_quarto`): without the line breaks at its end.
    pub code: String,
    /// What it was before a chunk typed above it, not closed yet, took it
    /// in.
    pub was: Option<Was>,
}

/// A chunk inside another that is being typed above it: the new one's
/// opening fence is there and its closing one is not, so the chunk below
/// reads as the end of its code.
#[derive(Clone, Debug, PartialEq)]
pub struct Was {
    label: Option<String>,
    language: String,
    code: String,
}

impl Was {
    /// What `old` was, when it is now the end of `code`, fence and all.
    fn inside(old: &Chunk, code: &str) -> Option<Was> {
        let was = old.was.clone().unwrap_or_else(|| Was {
            label: old.label.clone(),
            language: old.language.clone(),
            code: old.code.clone(),
        });
        let above = code.strip_suffix(&*was.code)?.strip_suffix('\n')?;
        let fence = above.rsplit('\n').next()?.trim_start();
        (fence.starts_with("```") || fence.starts_with("~~~")).then_some(was)
    }
}

/// `found` as the page's chunks, keyed by `keys` (one per chunk).
pub fn keyed(found: &[qmd::Chunk], keys: &[u64]) -> Vec<Chunk> {
    found
        .iter()
        .zip(keys)
        .map(|(c, key)| Chunk {
            key: *key,
            id: c.cell_id.clone(),
            label: c.label.clone(),
            language: c.language.clone(),
            open: c.open_line.saturating_sub(1) as u32,
            close: c.close_line.saturating_sub(1) as u32,
            code: code_of(c),
            was: None,
        })
        .collect()
}

/// A chunk deleted from the text: ⌘Z (or typing it again) brings it back
/// with its result, which waits under `id` until then.
#[derive(Clone, Debug, PartialEq)]
pub struct Grave {
    pub key: u64,
    pub label: Option<String>,
    pub language: String,
    pub code: String,
    pub id: String,
}

/// How the text changed that is read again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Changed {
    /// In the page, typed or by an agent.
    Here,
    /// By another program, on disk: as when a page is opened, a chunk with
    /// other code is not known by its place alone (`qmd::continues_code`).
    OnDisk,
}

/// What [`read_again`] finds.
#[derive(Debug, PartialEq)]
pub struct Again {
    /// Each chunk's key, in the text's order.
    pub keys: Vec<u64>,
    /// What each was, when a chunk typed above has just taken it in.
    was: Vec<Option<Was>>,
    /// The ids that changed, old then new.
    pub renames: Vec<(String, String)>,
    pub graves: Vec<Grave>,
}

impl Again {
    /// `found`, which was read again, as the page's chunks.
    pub fn chunks(&self, found: &[qmd::Chunk]) -> Vec<Chunk> {
        let mut chunks = keyed(found, &self.keys);
        for (chunk, was) in chunks.iter_mut().zip(&self.was) {
            chunk.was.clone_from(was);
        }
        chunks
    }
}

/// The text read again: each chunk of `found` keeps the key it had among
/// `known`, or takes that of a deleted one typed back, or gets `fresh`;
/// one no longer there joins the graves, its result under `aside`.
pub fn read_again(
    known: &[Chunk],
    mut graves: Vec<Grave>,
    found: &[qmd::Chunk],
    carried: &HashMap<u64, u32>,
    edit: Changed,
    mut fresh: impl FnMut() -> u64,
    aside: impl Fn(u64) -> String,
) -> Again {
    let tied = tie(known, &graves, found, carried, edit);
    let was = (found.iter().zip(&tied))
        .map(|(chunk, tie)| match tie {
            Some(Tie::Chunk(i)) => Was::inside(&known[*i], &code_of(chunk)),
            _ => None,
        })
        .collect();
    let mut renames = Vec::new();
    let keys = (found.iter().zip(&tied))
        .map(|(chunk, tie)| {
            let (key, id) = match tie {
                Some(Tie::Chunk(i)) => (known[*i].key, &known[*i].id),
                Some(Tie::Grave(g)) => (graves[*g].key, &graves[*g].id),
                None => return fresh(),
            };
            if *id != chunk.cell_id {
                renames.push((id.clone(), chunk.cell_id.clone()));
            }
            key
        })
        .collect();
    let mut at = 0;
    graves.retain(|_| {
        at += 1;
        !tied.contains(&Some(Tie::Grave(at - 1)))
    });
    for (i, chunk) in known.iter().enumerate() {
        if tied.contains(&Some(Tie::Chunk(i))) {
            continue;
        }
        let id = aside(chunk.key);
        renames.push((chunk.id.clone(), id.clone()));
        graves.push(Grave {
            key: chunk.key,
            label: chunk.label.clone(),
            language: chunk.language.clone(),
            code: chunk.code.clone(),
            id,
        });
    }
    Again {
        keys,
        was,
        renames,
        graves,
    }
}

/// Which chunk one read again is: one of those known, or a deleted one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tie {
    Chunk(usize),
    Grave(usize),
}

/// For each chunk of `found` (read again from the text), the chunk of
/// `known` it is, if any: what a chunk typed above took in; else the same
/// label; else identical code, a deleted
/// chunk's too; else the first one left between the chunks tied around it
/// (the chunk being typed in, whose code changed; after an edit on disk
/// only when its code continues the old one's); else a deleted one with its
/// label. Each is tied at most once.
pub fn tie(
    known: &[Chunk],
    graves: &[Grave],
    found: &[qmd::Chunk],
    carried: &HashMap<u64, u32>,
    edit: Changed,
) -> Vec<Option<Tie>> {
    let known_ties = tie_known(known, graves, found, carried, edit);
    let mut tied = known_ties;
    // Typed back with other code: a label is still its own.
    for (j, chunk) in found.iter().enumerate() {
        let alone = || found.iter().filter(|c| c.label == chunk.label).count() == 1;
        if tied[j].is_none() && chunk.label.is_some() && alone() {
            tied[j] = (0..graves.len())
                .rev()
                .find(|g| graves[*g].label == chunk.label)
                .map(Tie::Grave)
                .filter(|tie| !tied.contains(&Some(*tie)));
        }
    }
    tied
}

fn tie_known(
    known: &[Chunk],
    graves: &[Grave],
    found: &[qmd::Chunk],
    carried: &HashMap<u64, u32>,
    edit: Changed,
) -> Vec<Option<Tie>> {
    let mut tied: Vec<Option<usize>> = vec![None; found.len()];
    let mut used = HashSet::new();
    let codes: Vec<_> = found.iter().map(code_of).collect();
    // One that a chunk typed above took in, now that this is closed: the
    // chunk typed is new, whatever its label. It is below that one, so the
    // last of any copies.
    for (i, old) in known.iter().enumerate() {
        let Some(was) = &old.was else { continue };
        if let Some(j) = (0..found.len()).rev().find(|j| {
            tied[*j].is_none()
                && was.label == found[*j].label
                && was.language == found[*j].language
                && was.code == codes[*j]
        }) {
            tied[j] = Some(i);
            used.insert(i);
        }
    }
    // A label can identify a chunk on its own only while unique on both
    // sides of the edit. Copies with the same label use their fences.
    let mut label_counts = HashMap::<&str, (usize, usize)>::new();
    for label in known.iter().filter_map(|c| c.label.as_deref()) {
        label_counts.entry(label).or_default().0 += 1;
    }
    for label in found.iter().filter_map(|c| c.label.as_deref()) {
        label_counts.entry(label).or_default().1 += 1;
    }
    for (j, chunk) in found.iter().enumerate() {
        let Some(label) = chunk.label.as_deref() else {
            continue;
        };
        if tied[j].is_some() || label_counts[label] != (1, 1) {
            continue;
        }
        if let Some(i) = (0..known.len())
            .find(|i| !used.contains(i) && known[*i].label.as_deref() == Some(label))
        {
            tied[j] = Some(i);
            used.insert(i);
        }
    }
    // A copy and its original can have the same code and language. Match
    // surviving closing fences before looking for moved chunks by code.
    for (j, (chunk, code)) in found.iter().zip(&codes).enumerate() {
        if tied[j].is_some() {
            continue;
        }
        let close = chunk.close_line.saturating_sub(1) as u32;
        if let Some(i) = (0..known.len()).find(|i| {
            let old = &known[*i];
            !used.contains(i)
                && old.label == chunk.label
                && old.language == chunk.language
                && old.code == *code
                && carried.get(&old.key) == Some(&close)
        }) {
            tied[j] = Some(i);
            used.insert(i);
        }
    }
    // By identical code, nearest place first for the remaining chunks.
    for (j, (chunk, code)) in found.iter().zip(&codes).enumerate() {
        if tied[j].is_some() {
            continue;
        }
        let mut candidates: Vec<usize> = (0..known.len())
            .filter(|i| !used.contains(i) && known[*i].code == *code)
            .collect();
        candidates.sort_by_key(|i| (known[*i].label != chunk.label, i.abs_diff(j)));
        if let Some(&i) = candidates.first() {
            tied[j] = Some(i);
            used.insert(i);
        }
    }
    // A deleted chunk typed back as it was, the one deleted last first:
    // not the chunk typed in its place meanwhile.
    let mut back: Vec<Option<usize>> = vec![None; found.len()];
    for (j, (chunk, code)) in found.iter().zip(&codes).enumerate() {
        if tied[j].is_none() {
            back[j] = (0..graves.len()).rev().find(|g| {
                let grave = &graves[*g];
                !back.contains(&Some(*g))
                    && grave.label == chunk.label
                    && grave.language == chunk.language
                    && grave.code == *code
            });
        }
    }
    // By place: between the chunks tied before and after it.
    for j in 0..found.len() {
        if tied[j].is_some() || back[j].is_some() {
            continue;
        }
        let after = tied[..j].iter().flatten().max().map_or(0, |i| i + 1);
        let before = tied[j + 1..]
            .iter()
            .flatten()
            .min()
            .copied()
            .unwrap_or(known.len());
        let edited = |i: &usize| {
            let old = &known[*i];
            edit == Changed::Here
                || old.label == found[j].label
                    && old.language == found[j].language
                    && qmd::continues_code(&old.code, &codes[j])
        };
        if let Some(i) = (after..before).find(|i| !used.contains(i) && edited(i)) {
            tied[j] = Some(i);
            used.insert(i);
        }
    }
    (tied.into_iter().zip(back))
        .map(|(chunk, grave)| chunk.map(Tie::Chunk).or(grave.map(Tie::Grave)))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use proptest::prelude::*;

    fn tie_legacy(found: &[qmd::Chunk], saved: &[S]) -> SavedTies {
        tie_saved("", found, saved, &BTreeMap::new())
    }

    fn known(text: &str) -> Vec<Chunk> {
        let found = read(text);
        let keys: Vec<u64> = (1..=found.len() as u64).collect();
        keyed(&found, &keys)
    }

    /// The keys `text`'s chunks get from `before`'s (0: none).
    fn keys_after(before: &str, text: &str) -> Vec<u64> {
        keys_after_with_fences(before, text, &HashMap::new())
    }

    fn keys_after_with_fences(before: &str, text: &str, carried: &HashMap<u64, u32>) -> Vec<u64> {
        let known = known(before);
        let fresh = || 0;
        let aside = |key| format!("gone-{key}");
        let graves = Vec::new();
        read_again(
            &known,
            graves,
            &read(text),
            carried,
            Changed::Here,
            fresh,
            aside,
        )
        .keys
    }

    const DOC: &str = "---\ntitle: QC\n---\n\n```{r}\nx <- 1\n```\n\nText.\n\n```{r}\n#| label: top-genes\nhead(top)\n```\n\n```{python}\nprint(2)\n```\n";

    #[test]
    fn chunks_know_their_lines_ids_and_code() {
        let chunks = known(DOC);
        let ids: Vec<_> = chunks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["chunk-1", "top-genes", "chunk-3"]);
        assert_eq!((chunks[0].open, chunks[0].close), (4, 6));
        assert_eq!((chunks[1].open, chunks[1].close), (10, 13));
        assert_eq!(chunks[1].code, "#| label: top-genes\nhead(top)");
        assert_eq!(chunks[2].language, "python");
    }

    #[test]
    fn typing_above_moves_nothing_from_its_chunk() {
        let text = DOC.replace("Text.", "Text.\n\nMore text.\nAnd more.");
        assert_eq!(keys_after(DOC, &text), [1, 2, 3]);
    }

    #[test]
    fn a_new_chunk_above_takes_no_result_and_the_others_keep_theirs() {
        // An unlabelled chunk.s id moves with its place (the Python chunk,
        // chunk-3, becomes chunk-4), but it is still the same chunk.
        let text = DOC.replace("Text.", "```{r}\ny <- 2\n```\n\nText.");
        let found = read(&text);
        assert_eq!(found[3].cell_id, "chunk-4");
        assert_eq!(keys_after(DOC, &text), [1, 0, 2, 3]);
    }

    proptest! {
        #[test]
        fn pasting_copies_above_keeps_the_original_key(
            gene in prop::sample::select(vec!["TP53", "GAPDH", "ACTB"]),
            copies in 1..5usize,
            digits in 0..100u32,
        ) {
            let chunk = format!("```{{r}}\nsummary({gene}_counts[{digits}])\n```\n");
            let after = chunk.repeat(copies + 1);
            let mut expected = vec![0; copies];
            expected.push(1);
            let original_close = (copies * 3 + 2) as u32;
            prop_assert_eq!(
                keys_after_with_fences(&chunk, &after, &HashMap::from([(1, original_close)])),
                expected
            );
        }
    }

    #[test]
    fn identical_pastes_above_and_below_keep_the_original_where_it_was_carried() {
        let chunk = "```{r}\nsummary(TP53_counts[0])\n```\n";
        let after = chunk.repeat(2);
        // The same text after the paste can come from two different edits.
        assert_eq!(
            keys_after_with_fences(chunk, &after, &HashMap::from([(1, 5)])),
            [0, 1]
        );
        assert_eq!(
            keys_after_with_fences(chunk, &after, &HashMap::from([(1, 2)])),
            [1, 0]
        );
    }

    #[test]
    fn editing_an_earlier_chunk_to_identical_code_keeps_both_keys() {
        let chunk = "```{r}\nsummary(TP53_counts)\n```\n";
        let before = format!("{}{}", chunk.replace("TP53", "GAPDH"), chunk);
        assert_eq!(
            keys_after_with_fences(&before, &chunk.repeat(2), &HashMap::from([(1, 2), (2, 5)])),
            [1, 2]
        );
    }

    #[test]
    fn the_chunk_being_typed_in_stays_itself() {
        let text = DOC.replace("x <- 1", "x <- 10\ny <- x * 2");
        assert_eq!(keys_after(DOC, &text), [1, 2, 3]);
        // So does a labelled one whose code changes, and one whose label
        // changes.
        let text = DOC.replace("head(top)", "head(top, 20)");
        assert_eq!(keys_after(DOC, &text), [1, 2, 3]);
        let text = DOC.replace("top-genes", "top-20");
        assert_eq!(keys_after(DOC, &text), [1, 2, 3]);
    }

    #[test]
    fn moved_chunks_go_with_their_label_or_code() {
        // The last chunk moved to the top.
        let text = DOC
            .replace("```{python}\nprint(2)\n```\n", "")
            .replace("---\n\n", "---\n\n```{python}\nprint(2)\n```\n\n");
        assert_eq!(keys_after(DOC, &text), [3, 1, 2]);
    }

    #[test]
    fn a_deleted_chunk_is_tied_to_nothing() {
        let text = DOC.replace("```{r}\nx <- 1\n```\n", "");
        assert_eq!(keys_after(DOC, &text), [2, 3]);
    }

    struct S(&'static str, Option<&'static str>);
    impl Saved for S {
        fn id(&self) -> &str {
            self.0
        }
        fn code(&self) -> Option<&str> {
            self.1
        }
        fn language(&self) -> &str {
            "R"
        }
    }

    #[test]
    fn saved_results_find_their_chunks_on_open() {
        // chunk-1's result was made when it was second; the first chunk is
        // new; top-genes's code changed since; chunk-3 is unknown code.
        let text = DOC.replace("---\n\n", "---\n\n```{r}\nnew <- 0\n```\n\n");
        let found = read(&text);
        let saved = [
            S("top-genes", Some("#| label: top-genes\nhead(top, 3)")),
            S("chunk-1", Some("x <- 1")),
            S("chunk-4", Some("print(1)")),
        ];
        let tied = tie_legacy(&found, &saved);
        // The new chunk is chunk-1 now, with other code: x <- 1's result
        // moved with its code to chunk-2.
        assert_eq!(tied.runs, [None, Some(1), Some(0), Some(2)]);
    }

    #[test]
    fn a_result_of_other_code_stays_under_its_id() {
        let found = read("```{r}\nx <- 2\n```\n");
        let tied = tie_legacy(&found, &[S("chunk-1", Some("x <- 1"))]);
        assert_eq!(tied.runs, [Some(0)]);
    }

    #[test]
    fn pasting_a_copy_with_a_label_keeps_the_originals_result() {
        let chunk = "```{r setup}\nsummary(TP53_counts)\n```\n";
        assert_eq!(
            keys_after_with_fences(chunk, &chunk.repeat(2), &HashMap::from([(1, 5)])),
            [0, 1]
        );
    }

    #[test]
    fn old_shared_ids_need_one_owner_and_yield_to_a_newer_result_for_that_chunk() {
        let found = read(
            "```{r chunk-2}\nsummary(TP53_counts)\n```\n\n```{r}\nsummary(GAPDH_counts)\n```\n",
        );
        let old = S("chunk-2", Some("summary(GAPDH_counts)"));
        let ties = tie_legacy(&found, &[old]);
        assert_eq!(ties.runs, [None, Some(0)]);
        assert_eq!(ties.legacy, [(1, 0)]);
        assert!(ties.rerun.is_empty());

        let ties = tie_legacy(
            &found,
            &[
                S("chunk-2", Some("summary(GAPDH_counts)")),
                S("quarto-id-2-chunk-2", Some("summary(GAPDH_counts)")),
            ],
        );
        assert_eq!(ties.runs, [None, Some(1)]);
        assert_eq!(ties.legacy, [(1, 0)]);
        assert!(ties.rerun.is_empty());
    }

    #[test]
    fn an_ambiguous_old_result_marks_only_chunks_that_still_need_a_rerun() {
        let chunk = "```{r setup}\nsummary(TP53_counts)\n```\n";
        let found = read(&format!("{chunk}\n{chunk}"));
        let ties = tie_legacy(&found, &[S("setup", Some("summary(TP53_counts)"))]);
        assert_eq!(ties.runs, [None, None]);
        assert_eq!(ties.rerun, [0, 1]);
        assert!(ties.legacy.is_empty());

        let ties = tie_legacy(
            &found,
            &[
                S("setup", None),
                S("quarto-id-1-setup", Some("summary(TP53_counts)")),
            ],
        );
        assert_eq!(ties.runs, [Some(1), None]);
        assert_eq!(ties.rerun, [1]);
        assert!(ties.legacy.is_empty());
    }

    #[test]
    fn reordering_duplicate_labels_keeps_each_distinct_saved_result() {
        let found = read(
            "```{r setup}\nsummary(GAPDH_counts)\n```\n\n```{r setup}\nsummary(TP53_counts)\n```\n",
        );
        let ties = tie_legacy(
            &found,
            &[
                S("quarto-id-1-setup", Some("summary(TP53_counts)")),
                S("quarto-id-2-setup", Some("summary(GAPDH_counts)")),
            ],
        );
        assert_eq!(ties.runs, [Some(1), Some(0)]);
    }
}
