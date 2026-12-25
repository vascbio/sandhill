//! Where the daemon keeps the page's results. A result is kept under the id
//! its chunk had when it ran, and an unlabelled chunk's id is its place, so
//! as chunks are added, deleted and moved the two part. They meet again
//! ([`Stored::settle`], `Call::MoveCellOutputs`) when the page is saved,
//! left or closed, and before anything names an id to the daemon (a run,
//! Clear): else a run would take the place of another chunk's result.

use std::collections::{HashMap, HashSet};

use sandhill_daemon::qmd;
use sandhill_proto::{AWAY_CHUNK, CellMove, CellOutputs, DELETED_CHUNK, SavedChunks};

use super::chunks::{Chunk, Grave, SavedTies};
use super::endings;
use crate::workbench::RunView;

/// How the results on screen relate to their saved copies.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stored {
    /// Chunks that need to be rerun because their older result was ambiguous.
    pub rerun: HashSet<String>,
    /// Older copies shared by several chunks, by the one they belong to.
    legacy_ids: HashMap<String, String>,
    /// Where a result is kept when not under its chunk's id. `None`: an
    /// older daemon has used that place for another run since, so only the
    /// result on screen remains.
    elsewhere: HashMap<String, Option<String>>,
    /// Results of chunks deleted while the page was last open, which ended
    /// without closing it: they go when it closes.
    left_over: Vec<String>,
    /// The daemon moves results; one older than this app does not.
    moves: bool,
    /// The chunks (their keys and ids) of the text on disk, when known.
    on_disk: Option<Vec<(u64, String)>>,
}

impl Stored {
    /// The page opened: `found`, its chunks, each showing one of `saved` as
    /// `ties` says.
    pub fn opened(
        found: &[qmd::Chunk],
        saved: &[CellOutputs],
        ties: &SavedTies,
        moves: bool,
    ) -> Stored {
        let id = |i: usize| found[i].cell_id.clone();
        let kept = |i: usize| saved[i].cell_id.clone();
        Stored {
            rerun: ties.rerun.iter().map(|i| id(*i)).collect(),
            legacy_ids: (ties.legacy.iter())
                .map(|(chunk, old)| (id(*chunk), kept(*old)))
                .collect(),
            elsewhere: (ties.runs.iter().enumerate())
                .filter_map(|(chunk, run)| Some((id(chunk), kept((*run)?))))
                .filter(|(id, kept)| id != kept)
                .map(|(id, kept)| (id, Some(kept)))
                .collect(),
            left_over: ties.left_over.iter().map(|i| kept(*i)).collect(),
            moves,
            on_disk: None,
        }
    }

    /// The page has new keys for `chunks`, its text being that on disk
    /// unless it is `unsaved`.
    pub fn read_anew(&mut self, chunks: &[Chunk], unsaved: bool) {
        self.on_disk = (!unsaved).then(|| ids(chunks));
    }

    /// Where the daemon keeps the result of `id`, if it has one of its own.
    fn kept_id<'a>(&'a self, id: &'a str) -> Option<&'a str> {
        match self.elsewhere.get(id) {
            Some(kept) => kept.as_deref(),
            None => {
                let kept = || self.elsewhere.values().flatten();
                (!kept().any(|kept| kept == id)).then_some(id)
            }
        }
    }

    /// What to clear in the daemon for the results of `ids`, old copies
    /// too, where they are not another chunk's (`chunks`: the ids in use).
    pub fn clear_ids(&self, ids: &[String], chunks: &HashSet<String>) -> Vec<String> {
        let old = |id| self.legacy_ids.get(id).filter(|old| !chunks.contains(*old));
        (ids.iter().filter_map(|id| self.kept_id(id)))
            .chain(ids.iter().filter_map(old).map(String::as_str))
            .map(str::to_owned)
            .collect()
    }

    /// `id` runs: its result is kept under that id from now on.
    pub fn ran(&mut self, id: &str) {
        self.rerun.remove(id);
        self.elsewhere.remove(id);
        for kept in self.elsewhere.values_mut() {
            if kept.as_deref() == Some(id) {
                *kept = None;
            }
        }
    }

    /// The results of `ids` were cleared.
    pub fn cleared(&mut self, ids: &[String]) {
        self.elsewhere.retain(|id, _| !ids.contains(id));
    }

    /// Chunks' ids changed (`renames`, old to new); `has` says which had a
    /// result. The daemon keeps each where it was.
    pub fn rename(&mut self, renames: &HashMap<&str, &str>, has: impl Fn(&str) -> bool) {
        let now = |id: String| match renames.get(id.as_str()) {
            Some(new) => (*new).to_owned(),
            None => id,
        };
        self.rerun = self.rerun.drain().map(now).collect();
        let legacy = self.legacy_ids.drain();
        self.legacy_ids = legacy.map(|(id, old)| (now(id), old)).collect();
        for id in renames.keys().filter(|id| has(id)) {
            let here = Some((*id).to_owned());
            self.elsewhere.entry((*id).to_owned()).or_insert(here);
        }
        self.elsewhere = (self.elsewhere.drain())
            .map(|(id, kept)| (now(id), kept))
            .filter(|(id, kept)| kept.as_ref() != Some(id))
            .collect();
    }

    /// The moves that bring each of `results` to `target` of its id in the
    /// daemon; from now on that is where they are.
    fn settle<'a>(
        &mut self,
        results: impl Iterator<Item = &'a String>,
        target: impl Fn(&str) -> String,
    ) -> Vec<CellMove> {
        let mut moves = Vec::new();
        for id in results {
            let from = match self.elsewhere.get(id) {
                Some(Some(kept)) => kept.clone(),
                Some(None) => continue,
                None => id.clone(),
            };
            let to = target(id);
            if to == *id {
                self.elsewhere.remove(id);
            } else {
                self.elsewhere.insert(id.clone(), Some(to.clone()));
            }
            if from != to {
                self.legacy_ids.retain(|_, old| *old != from);
                moves.push(CellMove { from, to });
            }
        }
        moves
    }

    /// Every result of `page` to its chunk's id now. Nothing for a daemon
    /// that can't move them.
    pub fn settle_page(&mut self, page: &Shown) -> Vec<CellMove> {
        if !self.moves {
            return Vec::new();
        }
        self.settle(page.with_results(), str::to_owned)
    }

    /// The page was saved as `written`; it can have changed since. Every
    /// result to the id its chunk has in that text, which the daemon keeps
    /// with those that need it.
    pub fn saved(
        &mut self,
        page: &Shown,
        written: &Written,
    ) -> Option<(Vec<CellMove>, SavedChunks)> {
        if !self.moves {
            return None;
        }
        self.on_disk = Some(written.ids.clone());
        let moves = self.back_to(page, &written.ids);
        let shown: HashMap<u64, &str> = page.places().collect();
        let has = |key: &u64| {
            shown.get(key).is_some_and(|id| {
                page.results.contains_key(*id) && self.elsewhere.get(*id) != Some(&None)
            })
        };
        let cell_ids = (written.ids.iter())
            .filter(|(key, _)| has(key))
            .map(|(_, id)| id.clone())
            .collect();
        let text = written.text.clone();
        Some((moves, SavedChunks { text, cell_ids }))
    }

    /// Every result of `page` to its chunk's id in another text, which has
    /// chunks with these keys and `ids`.
    fn back_to(&mut self, page: &Shown, ids: &[(u64, String)]) -> Vec<CellMove> {
        let in_text: HashMap<u64, &str> = ids.iter().map(|(key, id)| (*key, &**id)).collect();
        let used: HashSet<&str> = in_text.values().copied().collect();
        let keys: HashMap<&str, u64> = page.places().map(|(key, id)| (id, key)).collect();
        self.settle(page.with_results(), |id| {
            let key = keys.get(id).copied().unwrap_or_default();
            match in_text.get(&key) {
                Some(id) => (*id).to_owned(),
                None if used.contains(id) => aside(key),
                None => id.to_owned(),
            }
        })
    }

    /// The page closes. As it is on disk, the results of deleted chunks go,
    /// but for those a change on disk took away ([`away`]); its changes
    /// `discarded` for the text saved last, its results go back to where
    /// that has them, and none goes.
    pub fn close(&mut self, page: &Shown, discarded: bool) -> Closed {
        if !self.moves {
            return Closed::default();
        }
        if discarded {
            let ids = self.on_disk.take();
            return Closed {
                moves: ids.map_or(Vec::new(), |ids| self.back_to(page, &ids)),
                let_go: Vec::new(),
            };
        }
        let moves = self.settle_page(page);
        let graves = page.graves.iter().map(|grave| &grave.id);
        let gone = graves
            .filter(|id| page.results.contains_key(*id))
            .filter(|id| !id.starts_with(AWAY_CHUNK));
        let mut let_go: Vec<String> = gone
            .filter_map(|id| self.kept_id(id).map(str::to_owned))
            .collect();
        let_go.append(&mut self.left_over);
        Closed { moves, let_go }
    }

    /// The daemon did not move the results of `page`, and may not have
    /// moved some before: where each is is not known. None is moved,
    /// cleared or let go until the page opens again, which finds them.
    pub fn lost(&mut self, page: &Shown) {
        self.moves = false;
        let results = page.with_results().cloned();
        self.elsewhere = results.map(|id| (id, None)).collect();
    }
}

/// The page as it shows.
pub struct Shown<'a> {
    pub chunks: &'a [Chunk],
    pub graves: &'a [Grave],
    /// The ids that have a result.
    pub results: &'a HashMap<String, RunView>,
}

impl<'a> Shown<'a> {
    fn places(&self) -> impl Iterator<Item = (u64, &'a str)> + use<'a> {
        let chunks = self.chunks.iter().map(|chunk| (chunk.key, &*chunk.id));
        chunks.chain(self.graves.iter().map(|grave| (grave.key, &*grave.id)))
    }

    fn with_results(&self) -> impl Iterator<Item = &'a String> + use<'a> {
        let results = self.results;
        let chunks = self.chunks.iter().map(|chunk| &chunk.id);
        let ids = chunks.chain(self.graves.iter().map(|grave| &grave.id));
        ids.filter(|id| results.contains_key(*id))
    }
}

/// The keys of `chunks`, each with its id.
fn ids(chunks: &[Chunk]) -> Vec<(u64, String)> {
    chunks.iter().map(|c| (c.key, c.id.clone())).collect()
}

/// A text of the page that a save writes, and each chunk's id in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    text: String,
    ids: Vec<(u64, String)>,
}

impl Written {
    /// `chunks`: those of `text`, just read.
    pub fn new(text: &str, chunks: &[Chunk]) -> Written {
        Written {
            text: endings::shown(text).into_owned(),
            ids: ids(chunks),
        }
    }
}

/// What a page that closes tells the daemon, in this order.
#[derive(Debug, Default, PartialEq)]
pub struct Closed {
    pub moves: Vec<CellMove>,
    pub let_go: Vec<String>,
}

/// A new id for the result of a deleted chunk, used by no other page, now
/// or when this one opens again.
pub fn aside(key: u64) -> String {
    format!("{DELETED_CHUNK}{}", never_used(key))
}

/// The same for a chunk that went as the file was changed on disk.
pub fn away(key: u64) -> String {
    format!("{AWAY_CHUNK}{}", never_used(key))
}

fn never_used(key: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    format!("{now:x}-{key}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(elsewhere: &[(&str, Option<&str>)], moves: bool) -> Stored {
        Stored {
            elsewhere: (elsewhere.iter())
                .map(|(id, kept)| (id.to_string(), kept.map(str::to_owned)))
                .collect(),
            moves,
            ..Stored::default()
        }
    }

    #[test]
    fn clearing_a_restored_result_uses_the_id_it_was_saved_under() {
        let mut stored = stored(
            &[("chunk-2", Some("chunk-1")), ("chunk-3", Some("chunk-2"))],
            false,
        );
        assert_eq!(stored.kept_id("chunk-1"), None);
        assert_eq!(stored.kept_id("chunk-2"), Some("chunk-1"));
        assert_eq!(stored.kept_id("chunk-3"), Some("chunk-2"));
        // An older daemon keeps the new run where another's result was.
        stored.ran("chunk-1");
        assert_eq!(stored.kept_id("chunk-1"), Some("chunk-1"));
        assert_eq!(stored.kept_id("chunk-2"), None);
        assert_eq!(stored.kept_id("chunk-3"), Some("chunk-2"));
    }

    #[test]
    fn moves_follow_what_changed_since_the_last_ones() {
        let mut stored = stored(&[], true);
        let same = |id: &str| id.to_owned();
        let shown = ["chunk-2".to_string(), "chunk-3".to_string()];
        // A chunk typed above both.
        let renames = HashMap::from([("chunk-1", "chunk-2"), ("chunk-2", "chunk-3")]);
        stored.rename(&renames, |_| true);
        let mut moves = stored.settle(shown.iter(), same);
        moves.sort_by(|a, b| a.from.cmp(&b.from));
        let moved: Vec<_> = moves.iter().map(|m| (&*m.from, &*m.to)).collect();
        assert_eq!(moved, [("chunk-1", "chunk-2"), ("chunk-2", "chunk-3")]);
        assert_eq!(stored.settle(shown.iter(), same), []);
        // And deleted again.
        let back = HashMap::from([("chunk-2", "chunk-1"), ("chunk-3", "chunk-2")]);
        stored.rename(&back, |_| true);
        let shown = ["chunk-1".to_string(), "chunk-2".to_string()];
        assert_eq!(stored.settle(shown.iter(), same).len(), 2);
    }
}
