//! The page's chunks as read from its text, and which results are whose
//! (`docs/design/quarto-page-plan.md`, "Tying results to chunks"):
//!
//! - On open ([`tie_saved`]): compare the current text with the saved
//!   text. Older runs fall back to label, id and code. An old shared id
//!   needs the code and language to identify one chunk.
//! - While typing ([`tie`]): a moment after typing stops, the chunks are
//!   read again and each is the one it was by label, then identical code
//!   (using closing fences carried by the editor to distinguish copies),
//!   then its place between the chunks found around it.
//!
//! Pure functions, so the page's own code only applies what they say.

use std::collections::{BTreeMap, HashMap, HashSet};

use sandhill_daemon::qmd;

use crate::editor::diff::same_code;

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
}

/// A chunk's code as a run sends it.
pub fn code_of(chunk: &qmd::Chunk) -> String {
    chunk.code.trim_end_matches(['\n', '\r']).to_string()
}

/// The chunks of `text`, with no keys yet (0), as the editor holds it:
/// their places are places in it.
pub fn read(text: &str) -> Vec<qmd::Chunk> {
    qmd::parse_chunks(&super::endings::shown(text))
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

/// What [`read_again`] finds.
#[derive(Debug, PartialEq)]
pub struct Again {
    /// Each chunk's key, in the text's order.
    pub keys: Vec<u64>,
    /// The ids that changed, old then new.
    pub renames: Vec<(String, String)>,
    pub graves: Vec<Grave>,
}

/// The text read again: each chunk of `found` keeps the key it had among
/// `known`, or takes that of a deleted one typed back, or gets `fresh`;
/// one no longer there joins the graves, its result under `aside`.
pub fn read_again(
    known: &[Chunk],
    mut graves: Vec<Grave>,
    found: &[qmd::Chunk],
    carried: &HashMap<u64, u32>,
    mut fresh: impl FnMut() -> u64,
    aside: impl Fn(u64) -> String,
) -> Again {
    let tied = tie(known, &graves, found, carried);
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
/// `known` it is, if any: the same label; else identical code, a deleted
/// chunk's too; else the first one left between the chunks tied around it
/// (the chunk being typed in, whose code changed); else a deleted one with
/// its label. Each is tied at most once.
pub fn tie(
    known: &[Chunk],
    graves: &[Grave],
    found: &[qmd::Chunk],
    carried: &HashMap<u64, u32>,
) -> Vec<Option<Tie>> {
    let known_ties = tie_known(known, graves, found, carried);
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
) -> Vec<Option<Tie>> {
    let mut tied: Vec<Option<usize>> = vec![None; found.len()];
    let mut used = HashSet::new();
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
        if label_counts[label] != (1, 1) {
            continue;
        }
        if let Some(i) = (0..known.len())
            .find(|i| !used.contains(i) && known[*i].label.as_deref() == Some(label))
        {
            tied[j] = Some(i);
            used.insert(i);
        }
    }
    let codes: Vec<_> = found.iter().map(code_of).collect();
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
        if let Some(i) = (after..before).find(|i| !used.contains(i)) {
            tied[j] = Some(i);
            used.insert(i);
        }
    }
    (tied.into_iter().zip(back))
        .map(|(chunk, grave)| chunk.map(Tie::Chunk).or(grave.map(Tie::Grave)))
        .collect()
}

/// A saved result as [`tie_saved`] needs it: the id it is kept under and
/// the code of its chunk when it was made, when known.
pub trait Saved {
    fn id(&self) -> &str;
    fn code(&self) -> Option<&str>;
    fn language(&self) -> &str;
    fn quarto_source(&self) -> Option<&str> {
        None
    }
    /// Its chunk's id in that copy of the document, when no longer `id`.
    fn quarto_id(&self) -> Option<&str> {
        None
    }
    /// Its chunk's id when it was made.
    fn chunk_id(&self) -> &str {
        self.quarto_id().unwrap_or(self.id())
    }
    /// Its chunk was deleted from the page, which has not been closed
    /// since: it is tied only to that same chunk back again.
    fn deleted(&self) -> bool {
        self.id().starts_with(sandhill_proto::DELETED_CHUNK)
    }
    fn started_ms(&self) -> i64 {
        0
    }
}

impl Saved for sandhill_proto::CellOutputs {
    fn id(&self) -> &str {
        &self.cell_id
    }
    fn code(&self) -> Option<&str> {
        let part = self.part.as_ref().map(|part| part.code.as_str());
        part.or(self.code.as_deref())
    }
    fn language(&self) -> &str {
        &self.language
    }
    fn quarto_source(&self) -> Option<&str> {
        self.quarto_source.as_deref()
    }
    fn quarto_id(&self) -> Option<&str> {
        self.quarto_id.as_deref()
    }
    fn started_ms(&self) -> i64 {
        self.started_ms
    }
}

#[derive(Debug)]
pub struct SavedTies {
    /// Index of each chunk's saved result, if one was found.
    pub runs: Vec<Option<usize>>,
    /// An old shared ID whose owner we could identify, by chunk index
    /// and saved result index. Clear removes this copy too.
    pub legacy: Vec<(usize, usize)>,
    /// Chunks with an ambiguous older result and no result of their own.
    pub rerun: Vec<usize>,
    /// Results whose chunks were deleted and are nowhere in the document.
    pub left_over: Vec<usize>,
}

/// Results from the journal or the results folder, matched on open.
pub fn tie_saved<S: Saved>(
    text: &str,
    found: &[qmd::Chunk],
    saved: &[S],
    sources: &BTreeMap<String, String>,
) -> SavedTies {
    let mut by_legacy_id = HashMap::<&str, Vec<usize>>::new();
    for (i, chunk) in found.iter().enumerate() {
        by_legacy_id.entry(&chunk.legacy_id).or_default().push(i);
    }
    let mut runs = vec![None; found.len()];
    let mut source_matches = HashMap::new();
    let mut left_over = Vec::new();
    for (i, result) in saved.iter().enumerate() {
        let Some(hash) = result.quarto_source() else {
            continue;
        };
        let Some(source) = sources.get(hash) else {
            // A missing snapshot cannot establish that an ID stayed put.
            continue;
        };
        let by_id = source_matches.entry(hash).or_insert_with(|| {
            let old = read(source);
            let tied = if source == text {
                (0..found.len()).map(Some).collect()
            } else {
                qmd::match_edited_chunks(&old, found)
            };
            tied.into_iter()
                .enumerate()
                .filter_map(|(current, old_i)| {
                    let (old, now) = (&old[old_i?], &found[current]);
                    let same = old.code == now.code && old.language == now.language;
                    Some((old.cell_id.clone(), (current, same)))
                })
                .collect::<HashMap<_, _>>()
        });
        let place = by_id.get(result.chunk_id()).copied();
        if result.deleted() && place.is_none() {
            left_over.push(i);
        }
        if let Some((current, same)) = place
            && (same || !result.deleted())
            && runs[current].is_none_or(|other: usize| {
                (saved[other].started_ms(), other) < (result.started_ms(), i)
            })
        {
            runs[current] = Some(i);
        }
    }
    let same = |chunk: &qmd::Chunk, s: &S| {
        s.code()
            .is_some_and(|c| same_code(chunk.code.trim_end_matches(['\n', '\r']), c))
    };
    let same_source =
        |c: &qmd::Chunk, s: &S| c.language.eq_ignore_ascii_case(s.language()) && same(c, s);
    let mut used = HashSet::new();
    let mut pass = |tied: &mut Vec<Option<usize>>, matches: &dyn Fn(&qmd::Chunk, &S) -> bool| {
        for (j, chunk) in found.iter().enumerate() {
            if tied[j].is_some() {
                continue;
            }
            if let Some(i) = (0..saved.len()).find(|i| {
                let result = &saved[*i];
                !used.contains(i)
                    && result.quarto_source().is_none()
                    && !by_legacy_id
                        .get(result.chunk_id())
                        .is_some_and(|group| group.len() > 1)
                    && matches(chunk, result)
                    && (!result.deleted() || same_source(chunk, result))
            }) {
                tied[j] = Some(i);
                used.insert(i);
            }
        }
    };
    pass(&mut runs, &|c, s| c.label.as_deref() == Some(s.chunk_id()));
    pass(&mut runs, &|c, s| c.cell_id == s.chunk_id() && same(c, s));
    // Within a group of colliding IDs, identical code can follow a chunk
    // when its position changes, if it identifies just one chunk.
    pass(&mut runs, &|c, s| {
        !by_legacy_id.contains_key(s.chunk_id())
            && qmd::collision_base(s.chunk_id()) == Some(c.legacy_id.as_str())
            && same_source(c, s)
            && by_legacy_id[c.legacy_id.as_str()]
                .iter()
                .filter(|&&i| same_source(&found[i], s))
                .count()
                == 1
    });
    // Identical code moves only unlabelled results: a label's result is
    // its label's.
    pass(&mut runs, &|c, s| {
        c.label.is_none() && s.chunk_id().starts_with("chunk-") && same(c, s)
    });
    pass(&mut runs, &|c, s| c.cell_id == s.chunk_id());

    let mut legacy = Vec::new();
    let mut ambiguous = HashSet::new();
    for (i, saved) in saved.iter().enumerate() {
        if saved.quarto_source().is_some() || saved.deleted() {
            continue;
        }
        let Some(group) = by_legacy_id.get(saved.id()).filter(|group| group.len() > 1) else {
            continue;
        };
        let owners: Vec<_> = group
            .iter()
            .copied()
            .filter(|&i| same_source(&found[i], saved))
            .collect();
        match owners.as_slice() {
            [owner] => {
                runs[*owner].get_or_insert(i);
                legacy.push((*owner, i));
            }
            [] => ambiguous.extend(group.iter().copied()),
            _ => ambiguous.extend(owners),
        }
    }
    let rerun = (0..found.len())
        .filter(|i| runs[*i].is_none() && ambiguous.contains(i))
        .collect();
    SavedTies {
        runs,
        legacy,
        rerun,
        left_over,
    }
}

#[cfg(test)]
mod tests {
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
        read_again(&known, Vec::new(), &read(text), carried, fresh, aside).keys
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
