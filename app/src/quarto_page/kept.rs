//! What the agent changed in a Quarto document and nobody has kept or
//! undone yet, in the project's state from save to save, so that Keep and
//! Undo stand under the same chunks when the document opens again
//! (`docs/design/done/quarto-page-plan.md`, phase 3).
//!
//! A chunk without a label is named by its place, so its id says which one
//! it is only in the text that was saved. Where the file was changed
//! outside Sandhill since, a change goes by its chunk's code, which no
//! other chunk may have had or have now; else it is let go, never put
//! under another chunk.

use std::collections::HashMap;

use sandhill_daemon::{cells::chunks::inside, line_ends::shown, qmd, ties::digest};
use serde::{Deserialize, Serialize};

use super::agent::Gone;
use crate::agents::changes::Change;

/// The agent's changes in one document, as it was last saved.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// The text's digest, its line ends aside.
    text: String,
    changed: Vec<Changed>,
    gone: Vec<Gone>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Changed {
    id: String,
    language: String,
    /// The chunk's code then.
    code: String,
    /// No other chunk of the document had it.
    alone: bool,
    change: Change,
}

impl Kept {
    /// What stands of the changes in `text`, as saved. `change` gives a
    /// chunk's by its id.
    pub fn of(text: &str, change: impl Fn(&str) -> Option<Change>, gone: Vec<Gone>) -> Kept {
        let text = shown(text);
        let chunks = qmd::parse_chunks(&text);
        let code = |chunk: &qmd::Chunk| text[inside(&text, chunk)].to_owned();
        let changed = chunks.iter().filter_map(|chunk| {
            let code = code(chunk);
            let change = change(&chunk.cell_id).filter(|change| !change.gone(&code))?;
            Some(Changed {
                id: chunk.cell_id.clone(),
                language: chunk.language.clone(),
                alone: alone(&text, &chunks, &chunk.language, &code).is_some(),
                change: change.saved(),
                code,
            })
        });
        Kept {
            text: digest(&text),
            changed: changed.collect(),
            gone,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.gone.is_empty()
    }

    /// The changes by the ids of their chunks in `text`, which was opened,
    /// and the chunks deleted.
    pub fn opened(self, text: &str) -> (HashMap<String, Change>, Vec<Gone>) {
        let text = shown(text);
        if digest(&text) == self.text {
            let changed = self.changed.into_iter();
            return (changed.map(|own| (own.id, own.change)).collect(), self.gone);
        }
        let chunks = qmd::parse_chunks(&text);
        let found = self.changed.into_iter().filter_map(|own| {
            let at = alone(&text, &chunks, &own.language, &own.code).filter(|_| own.alone)?;
            Some((chunks[at].cell_id.clone(), own.change))
        });
        (found.collect(), Vec::new())
    }

    /// Without the change `uid`, which was kept, undone or let go. Whether
    /// it was there.
    pub fn forget(&mut self, uid: u64) -> bool {
        let before = self.changed.len() + self.gone.len();
        self.changed.retain(|own| own.change.uid != uid);
        self.gone.retain(|gone| gone.uid != uid);
        self.changed.len() + self.gone.len() != before
    }
}

/// The one chunk of `text` with this code in this language.
fn alone(text: &str, chunks: &[qmd::Chunk], language: &str, code: &str) -> Option<usize> {
    let holds =
        |chunk: &&qmd::Chunk| chunk.language == language && text[inside(text, chunk)] == *code;
    let mut same = chunks.iter().enumerate().filter(|(_, chunk)| holds(chunk));
    let (at, _) = same.next()?;
    same.next().is_none().then_some(at)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const PLOT: &str = "plot(counts)\n";
    const LOGGED: &str = "plot(log1p(counts))\n";

    fn doc(codes: &[&str]) -> String {
        let chunk = |code: &&str| format!("Some text.\n\n```{{r}}\n{code}```\n\n");
        codes.iter().map(chunk).collect()
    }

    fn logged() -> Change {
        Change::new("Claude", PLOT.into(), LOGGED.into())
    }

    /// `text` saved with the agent's change in chunk `at`, then read back
    /// from the project's state.
    fn saved(text: &str, at: &str) -> Kept {
        let kept = Kept::of(text, |id| (id == at).then(logged), Vec::new());
        serde_json::from_value(serde_json::to_value(kept).unwrap()).unwrap()
    }

    #[test]
    fn the_same_text_has_the_change_under_the_same_chunk() {
        let text = doc(&["dim(counts)\n", LOGGED, LOGGED]);
        let (changes, _) = saved(&text, "chunk-3").opened(&text);
        assert_eq!(changes.keys().collect::<Vec<_>>(), ["chunk-3"]);
        // Only its line ends are other ones.
        let (changes, _) = saved(&text, "chunk-3").opened(&text.replace('\n', "\r\n"));
        assert_eq!(changes.keys().collect::<Vec<_>>(), ["chunk-3"]);
    }

    #[test]
    fn a_file_changed_outside_has_it_by_the_chunks_code_or_not_at_all() {
        let text = doc(&["dim(counts)\n", LOGGED]);
        let moved = doc(&["1\n", "dim(counts)\n", LOGGED]);
        let (changes, _) = saved(&text, "chunk-2").opened(&moved);
        assert_eq!(changes.keys().collect::<Vec<_>>(), ["chunk-3"]);
        for other in [
            doc(&["dim(counts)\n", "plot(1)\n"]),
            doc(&[LOGGED, LOGGED]),
            doc(&[LOGGED]).replace("{r}", "{python}"),
        ] {
            assert!(saved(&text, "chunk-2").opened(&other).0.is_empty());
        }
        // Its twin was left alone by the agent, and may be the one that is
        // still there.
        let twins = doc(&[LOGGED, LOGGED]);
        let left = doc(&[LOGGED]);
        assert!(saved(&twins, "chunk-1").opened(&left).0.is_empty());
    }

    #[test]
    fn a_change_kept_or_taken_back_is_not_there_again() {
        let text = doc(&[LOGGED]);
        let mut kept = saved(&text, "chunk-1");
        let uid = kept.changed[0].change.uid;
        assert!(!kept.is_empty() && !kept.forget(uid + 1));
        assert!(kept.forget(uid) && kept.is_empty());
        assert!(saved(&doc(&[PLOT]), "chunk-1").is_empty());
    }

    proptest! {
        /// Whatever became of the file, the change is under a chunk with
        /// the code the agent left, or nowhere; and with a chunk the agent
        /// never touched, never.
        #[test]
        fn a_change_is_never_under_another_chunk(
            codes in prop::collection::vec(prop::sample::select(vec!["1\n", "2\n", LOGGED]), 1..6),
            at in any::<prop::sample::Index>(),
            left in prop::collection::vec(any::<bool>(), 6),
            more in prop::collection::vec(prop::sample::select(vec!["1\n", "3\n"]), 0..3),
        ) {
            let at = at.index(codes.len());
            let mut codes = codes;
            codes[at] = LOGGED;
            let kept = saved(&doc(&codes), &format!("chunk-{}", at + 1));
            // Chunks deleted, and others added at the top.
            let stay: Vec<usize> = (0..codes.len()).filter(|i| left[*i]).collect();
            let now: Vec<&str> = (more.iter().copied()).chain(stay.iter().map(|i| codes[*i])).collect();
            let (changes, _) = kept.opened(&doc(&now));
            prop_assert!(changes.len() <= 1);
            for id in changes.keys() {
                let place: usize = id.strip_prefix("chunk-").unwrap().parse().unwrap();
                prop_assert_eq!(stay.get(place - 1 - more.len()), Some(&at));
            }
        }
    }
}
