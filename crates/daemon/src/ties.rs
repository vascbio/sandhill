//! Which saved result belongs to which chunk of a Quarto document
//! (`docs/design/done/quarto-page-plan.md`, "Tying results to chunks"): the page
//! asks when it opens, and the daemon before it tells an agent what a chunk
//! of a document no window has open showed, or moves its results.

use std::collections::{BTreeMap, HashMap, HashSet};

use sha2::{Digest, Sha256};

use crate::{line_ends, qmd};

/// A chunk's code as a run sends it.
pub fn code_of(chunk: &qmd::Chunk) -> String {
    chunk.code.trim_end_matches(['\n', '\r']).to_string()
}

/// What tells `text` from any other.
pub fn digest(text: &str) -> String {
    let digest = Sha256::digest(text);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The chunks of `text`, as an editor holds it: their places are places in
/// it.
pub fn read(text: &str) -> Vec<qmd::Chunk> {
    qmd::parse_chunks(&line_ends::shown(text))
}

/// Whether `current` is the code that ran, `before`: the same text, or the
/// same lines once trailing whitespace is ignored, with only blank lines
/// added at the end.
pub fn same_code(current: &str, before: &str) -> bool {
    if current == before {
        return true;
    }
    let mut lines = current.split('\n');
    for old in before.trim_end().lines().map(str::trim_end) {
        match lines.next() {
            Some(line) if line.trim_end() == old => {}
            _ => return false,
        }
    }
    lines.all(|line| line.trim().is_empty())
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
    /// since.
    fn deleted(&self) -> bool {
        self.id().starts_with(sandhill_proto::DELETED_CHUNK)
    }
    /// Its chunk went from the open page, deleted there or with a change on
    /// disk: it is tied only to that same chunk back again.
    fn set_aside(&self) -> bool {
        self.deleted() || self.id().starts_with(sandhill_proto::AWAY_CHUNK)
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
    /// Results of deleted chunks that are shown under none: the chunk is
    /// nowhere in the document, or it is there with other code than made
    /// the result, or with a later one.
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
    let mut deleted = Vec::new();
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
        if result.deleted() {
            deleted.push(i);
        }
        if let Some((current, same)) = place
            && (same || !result.set_aside())
            && runs[current].is_none_or(|other: usize| {
                (saved[other].started_ms(), other) < (result.started_ms(), i)
            })
        {
            runs[current] = Some(i);
        }
    }
    let shown = |i: &usize| runs.contains(&Some(*i));
    let left_over = deleted.into_iter().filter(|i| !shown(i)).collect();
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
                    && (!result.set_aside() || same_source(chunk, result))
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
        if saved.quarto_source().is_some() || saved.set_aside() {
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
