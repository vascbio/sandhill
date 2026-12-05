//! The page's chunks as read from its text, and which results are whose
//! (`docs/design/quarto-page-plan.md`, "Tying results to chunks"):
//!
//! - On open ([`tie_saved`]): by label; else by id when the saved code
//!   still matches; else by identical code (an unlabelled chunk that
//!   moved); else by id, so its run line says "edited since run".
//! - While typing ([`tie`]): a moment after typing stops, the chunks are
//!   read again and each is the one it was by label, then identical code
//!   (using closing fences carried by the editor to distinguish copies),
//!   then its place between the chunks found around it.
//!
//! Pure functions, so the page's own code only applies what they say.

use std::collections::{HashMap, HashSet};

use sandhill_daemon::qmd;

use crate::editor::diff::same_code;

/// A chunk as the page knows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    /// Stays with the chunk while it moves and its id changes: its blocks
    /// are named by it, so they keep what they show.
    pub key: u64,
    /// The id its runs are kept under: its label, else `chunk-<n>`, its
    /// place among the chunks (`qmd::parse_chunks`).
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

/// The chunks of `text`, with no keys yet (0).
pub fn read(text: &str) -> Vec<qmd::Chunk> {
    qmd::parse_chunks(text)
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

/// For each chunk of `found` (read again from the text), the chunk of
/// `known` it is, if any: the same label; else identical code; else the
/// first one left between the chunks tied around it (the chunk being
/// typed in, whose code changed). Each of `known` is tied at most once.
pub fn tie(
    known: &[Chunk],
    found: &[qmd::Chunk],
    carried: &HashMap<u64, u32>,
) -> Vec<Option<usize>> {
    let mut tied: Vec<Option<usize>> = vec![None; found.len()];
    let mut used = HashSet::new();
    // By label.
    for (j, chunk) in found.iter().enumerate() {
        let Some(label) = &chunk.label else { continue };
        if let Some(i) =
            (0..known.len()).find(|i| !used.contains(i) && known[*i].label.as_ref() == Some(label))
        {
            tied[j] = Some(i);
            used.insert(i);
        }
    }
    let codes: Vec<_> = found.iter().map(code_of).collect();
    // A copy and its original can have the same code and language. Match
    // surviving closing fences before looking for moved chunks by code.
    for (j, (chunk, code)) in found.iter().zip(&codes).enumerate() {
        if tied[j].is_some() || chunk.label.is_some() {
            continue;
        }
        let close = chunk.close_line.saturating_sub(1) as u32;
        if let Some(i) = (0..known.len()).find(|i| {
            let old = &known[*i];
            !used.contains(i)
                && old.label.is_none()
                && old.language == chunk.language
                && old.code == *code
                && carried.get(&old.key) == Some(&close)
        }) {
            tied[j] = Some(i);
            used.insert(i);
        }
    }
    // By identical code, nearest place first for the remaining chunks.
    for (j, code) in codes.iter().enumerate() {
        if tied[j].is_some() {
            continue;
        }
        let mut candidates: Vec<usize> = (0..known.len())
            .filter(|i| !used.contains(i) && known[*i].code == *code)
            .collect();
        candidates.sort_by_key(|i| i.abs_diff(j));
        if let Some(&i) = candidates.first() {
            tied[j] = Some(i);
            used.insert(i);
        }
    }
    // By place: between the chunks tied before and after it.
    for j in 0..found.len() {
        if tied[j].is_some() {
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
    tied
}

/// A saved result as [`tie_saved`] needs it: the id it is kept under and
/// the code that made it, when known.
pub trait Saved {
    fn id(&self) -> &str;
    fn code(&self) -> Option<&str>;
}

impl Saved for sandhill_proto::CellOutputs {
    fn id(&self) -> &str {
        &self.cell_id
    }
    fn code(&self) -> Option<&str> {
        self.code.as_deref()
    }
}

/// For each chunk of `found`, which of `saved` (results from the daemon:
/// its journal, else the results folder) is its, on open: by label; else
/// by id when the saved code still matches; else by identical code (an
/// unlabelled chunk that moved); else by id, made by other code (the run
/// line then says "edited since run").
pub fn tie_saved<S: Saved>(found: &[qmd::Chunk], saved: &[S]) -> Vec<Option<usize>> {
    let mut tied: Vec<Option<usize>> = vec![None; found.len()];
    let mut used = HashSet::new();
    let mut pass = |tied: &mut Vec<Option<usize>>, matches: &dyn Fn(&qmd::Chunk, &S) -> bool| {
        for (j, chunk) in found.iter().enumerate() {
            if tied[j].is_some() {
                continue;
            }
            if let Some(i) =
                (0..saved.len()).find(|i| !used.contains(i) && matches(chunk, &saved[*i]))
            {
                tied[j] = Some(i);
                used.insert(i);
            }
        }
    };
    let same = |chunk: &qmd::Chunk, s: &S| s.code().is_some_and(|c| same_code(&code_of(chunk), c));
    pass(&mut tied, &|c, s| c.label.as_deref() == Some(s.id()));
    pass(&mut tied, &|c, s| c.cell_id == s.id() && same(c, s));
    // Identical code moves only unlabelled results: a label's result is
    // its label's.
    pass(&mut tied, &|c, s| {
        c.label.is_none() && s.id().starts_with("chunk-") && same(c, s)
    });
    pass(&mut tied, &|c, s| c.cell_id == s.id());
    tied
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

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
        tie(&known, &read(text), carried)
            .into_iter()
            .map(|t| t.map_or(0, |i| known[i].key))
            .collect()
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
        let tied = tie_saved(&found, &saved);
        // The new chunk is chunk-1 now, with other code: x <- 1's result
        // moved with its code to chunk-2.
        assert_eq!(tied, [None, Some(1), Some(0), Some(2)]);
    }

    #[test]
    fn a_result_of_other_code_stays_under_its_id() {
        let found = read("```{r}\nx <- 2\n```\n");
        let tied = tie_saved(&found, &[S("chunk-1", Some("x <- 1"))]);
        assert_eq!(tied, [Some(0)]);
    }
}
