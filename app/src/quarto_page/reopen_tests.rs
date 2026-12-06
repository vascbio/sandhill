//! On opening, saved results find their chunks
//! (`docs/design/property-tests-plan.md`, section 3.6; `chunks::tie_saved`).
//! Kept in a file of its own and to what holds whatever order the passes
//! take: other work changes how results are matched on reopening.

use proptest::prelude::*;

use super::chunks::{Saved, read, tie_saved};

#[derive(Debug, Clone)]
struct Result {
    id: String,
    code: Option<String>,
}

impl Saved for Result {
    fn id(&self) -> &str {
        &self.id
    }
    fn code(&self) -> Option<&str> {
        self.code.as_deref()
    }
}

/// A document of chunks, some labelled, some sharing code.
fn document() -> impl Strategy<Value = String> {
    prop::collection::vec(
        (
            prop::option::of(prop::sample::select(vec!["setup", "TP53", "GAPDH", "plot"])),
            prop::sample::select(vec![
                "summary(TP53_counts)",
                "mean(GAPDH)",
                "plot(ACTB)",
                "",
            ]),
        ),
        0..6,
    )
    .prop_map(|chunks| {
        let mut text = String::from("# Expression\n\n");
        let mut used = Vec::new();
        for (label, code) in chunks {
            // Labels stay unique here: repeated labels wait for Juanjose.
            let label = label.filter(|l| !used.contains(l));
            if let Some(l) = label {
                used.push(l);
            }
            let header = label.map(|l| format!(" {l}")).unwrap_or_default();
            text.push_str(&format!("```{{r{header}}}\n{code}\n```\n\nText.\n\n"));
        }
        text
    })
}

proptest! {
    /// Each saved result goes to one chunk at most; a chunk's label finds
    /// the result kept under it; and an unchanged document finds every
    /// chunk's own result.
    #[test]
    fn saved_results_find_their_chunks_on_opening(
        text in document(),
        extra in prop::collection::vec(
            (
                prop::sample::select(vec!["setup", "TP53", "chunk-1", "chunk-2", "chunk-5"]),
                prop::option::of(prop::sample::select(vec!["summary(TP53_counts)", "mean(GAPDH)", "plot(BRCA1)"])),
            ),
            0..5,
        ),
        shuffle in any::<u64>(),
    ) {
        let found = read(&text);
        // Unchanged: every chunk's own result, in any order.
        let mut own: Vec<Result> = found
            .iter()
            .map(|c| Result { id: c.cell_id.clone(), code: Some(c.code.clone()) })
            .collect();
        let n = own.len();
        if n > 1 {
            own.rotate_left((shuffle % n as u64) as usize);
        }
        let tied = tie_saved(&found, &own);
        for (chunk, t) in found.iter().zip(&tied) {
            let t = t.expect("an unchanged chunk found no result");
            prop_assert_eq!(&own[t].id, &chunk.cell_id);
        }
        // With other results beside them: one chunk each at most, and a
        // label finds its own.
        let mut saved = own.clone();
        saved.extend(extra.into_iter().map(|(id, code)| Result { id: id.into(), code: code.map(Into::into) }));
        let tied = tie_saved(&found, &saved);
        let mut taken: Vec<usize> = tied.iter().flatten().copied().collect();
        let count = taken.len();
        taken.sort_unstable();
        taken.dedup();
        prop_assert_eq!(taken.len(), count, "a result went to two chunks");
        for (chunk, t) in found.iter().zip(&tied) {
            if let Some(label) = &chunk.label {
                let t = t.expect("a labelled chunk found no result");
                prop_assert_eq!(&saved[t].id, label);
            }
        }
    }
}
