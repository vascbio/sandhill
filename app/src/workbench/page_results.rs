//! The results of a Quarto page go with its chunks in the daemon too
//! (`crate::quarto_page::stored`): told before a run or Clear names a
//! chunk, when the page is saved, when it leaves the screen, and when it
//! closes, which is when the results of deleted chunks go.

use anyhow::Context as _;
use sandhill_proto::{Call, CellMove, ChunksNow, SavedChunks};
use serde_json::Value;

use super::{Parked, Workbench};
use crate::notebook::Notebook;
use crate::quarto_page::agent::Gone;
use crate::quarto_page::kept::Kept;
use crate::quarto_page::stored::{Closed, Shown, Stored, Written};

impl Parked {
    fn with_results<T>(&mut self, with: impl FnOnce(&mut Stored, &Shown) -> T) -> Option<T> {
        let place = self.place.as_ref()?;
        Some(with(&mut self.stored, &place.shown(&self.cell_runs)))
    }

    /// What its page tells the daemon as it closes.
    fn closes(&mut self) -> Option<(String, Closed)> {
        let nb = self.notebook.as_ref().filter(|nb| nb.quarto_source())?;
        let path = nb.path.clone();
        let discarded = self.dirty;
        let closed = self.with_results(|stored, page| stored.close(page, discarded))?;
        Some((path, closed))
    }
}

/// The project's state keeps each document's changes under this name.
const CHANGES: &str = "agent_changes";

impl Workbench {
    /// The document shown is the Quarto page at `path`.
    pub(crate) fn shows_page(&self, path: &str) -> bool {
        self.page_path().as_deref() == Some(path)
    }

    /// The Quarto documents in tabs behind the one shown.
    pub(crate) fn quarto_behind(&self) -> Vec<String> {
        let parked = self.inner.parked.borrow();
        let docs = parked.values().filter_map(|doc| doc.notebook.as_ref());
        let quarto = docs.filter(|nb| nb.format == crate::notebook::Format::Quarto);
        let mut paths: Vec<String> = quarto.map(|nb| nb.path.clone()).collect();
        paths.sort();
        paths
    }

    /// The chunks of the Quarto document `path` in a tab behind the one
    /// shown, as it holds them.
    pub(crate) fn chunks_behind(&self, path: &str) -> anyhow::Result<ChunksNow> {
        let parked = self.inner.parked.borrow();
        let mut docs = parked.values();
        let doc = docs.find(|doc| doc.notebook.as_ref().is_some_and(|nb| nb.path == path));
        let place = doc.and_then(|doc| Some((doc, doc.place.as_ref()?)));
        let (doc, place) = place
            .context("Sandhill can’t read this document now. Ask the user to show its tab.")?;
        Ok(ChunksNow {
            chunks: crate::quarto_page::agent::chunks_now(&place.shown(&doc.cell_runs)),
            in_window: true,
            unsaved: doc.dirty,
            ..ChunksNow::default()
        })
    }

    /// `with` on the results of the page at `path`, shown or in its tab;
    /// `None` when it is not open so, or not drawn yet.
    fn with_results<T>(
        &self,
        path: &str,
        with: impl FnOnce(&mut Stored, &Shown) -> T,
    ) -> Option<T> {
        let here = |nb: &Notebook| nb.path == path && nb.quarto_source();
        if self
            .notebook
            .with_untracked(|nb| nb.as_ref().is_some_and(here))
        {
            let mut stored = self.stored.get_untracked();
            let out = self.page.shown(self, |page| with(&mut stored, page))?;
            if self.stored.with_untracked(|now| *now != stored) {
                self.stored.set(stored);
            }
            return Some(out);
        }
        let mut parked = self.inner.parked.borrow_mut();
        let doc = (parked.values_mut()).find(|doc| doc.notebook.as_ref().is_some_and(here))?;
        doc.with_results(with)
    }

    /// The path of the page shown.
    pub(crate) fn page_path(&self) -> Option<String> {
        self.notebook.with_untracked(|nb| {
            let page = nb.as_ref().filter(|nb| nb.quarto_source())?;
            Some(page.path.clone())
        })
    }

    /// What the agent changed in the Quarto document `nb`, whose text is
    /// `text`, for the project's state to keep once that is saved.
    pub(super) fn changes_to_keep(&self, nb: &Notebook, text: &str) -> Option<Kept> {
        if nb.format != crate::notebook::Format::Quarto {
            return None;
        }
        let ai = self.agents.cell_ai;
        let gone = ai.gone.with_untracked(|all| {
            let here = |gone: &&Gone| gone.file == nb.path && !gone.back;
            let here = all.iter().filter(here);
            here.cloned().collect::<Vec<_>>()
        });
        if gone.is_empty() && !ai.changed_in(&nb.path) {
            return Some(Kept::default());
        }
        Some(Kept::of(text, |id| ai.change(&nb.path, id), gone))
    }

    pub(super) fn keep_changes(&self, path: &str, kept: &Kept) {
        let value = match kept.is_empty() {
            true => Value::Null,
            false => serde_json::to_value(kept).unwrap_or_default(),
        };
        self.remember(path, CHANGES, value);
    }

    fn kept_changes(&self, path: &str) -> Kept {
        serde_json::from_value(self.remembered(path, CHANGES)).unwrap_or_default()
    }

    /// The Quarto document at `path` was opened with `text`: what the agent
    /// changed in it before it was last saved.
    pub(super) fn changes_opened(&self, path: &str, text: &str) {
        let (changes, mut gone) = self.kept_changes(path).opened(text);
        // Its name can be another since they were kept.
        for gone in &mut gone {
            path.clone_into(&mut gone.file);
        }
        self.agents.cell_ai.opened(path, changes, gone);
    }

    /// The change `uid` in the document at `path` was kept or let go.
    pub(crate) fn forget_change(&self, path: &str, uid: u64) {
        let mut kept = self.kept_changes(path);
        if kept.forget(uid) {
            self.keep_changes(path, &kept);
        }
    }

    /// Documents were renamed: what the project remembers of them (their
    /// kernels, what an agent changed) goes with them, open or not, and
    /// the runs under way. `now` says where the one at a path is, `None`
    /// for an earlier file whose name another has.
    pub(super) fn documents_moved(&self, now: &dyn Fn(&str) -> Option<String>) {
        self.agents.cell_ai.files_moved(now);
        for sent in self.inner.sent.borrow_mut().values_mut() {
            if let Some(path) = now(&sent.file) {
                sent.file = path;
            }
        }
        // Read before the project's state is changed: `now` can ask for it.
        let known: Vec<String> = self.project.with_untracked(|p| {
            let documents = p.as_ref().and_then(|p| p.state["documents"].as_object());
            documents.map_or_else(Vec::new, |all| all.keys().cloned().collect())
        });
        let moved: Vec<(String, Option<String>)> = known
            .into_iter()
            .map(|path| (now(&path), path))
            .filter(|(now, path)| now.as_ref() != Some(path))
            .map(|(now, path)| (path, now))
            .collect();
        if !moved.is_empty() {
            self.change_documents(|documents| {
                let Some(all) = documents.as_object_mut() else {
                    return;
                };
                let taken = moved
                    .into_iter()
                    .map(|(path, now)| (now, all.remove(&path)));
                let taken: Vec<_> = taken.collect();
                all.extend(
                    taken
                        .into_iter()
                        .filter_map(|(now, of_it)| Some((now?, of_it?))),
                );
            });
        }
    }

    /// The daemon keeps each result of the page shown under its chunk's id
    /// now, whatever is sent in order after this.
    pub(crate) fn settle_results(&self) {
        let Some(path) = self.page_path().filter(|_| self.daemon().is_some()) else {
            return;
        };
        self.page.reread(self);
        let moves = self.with_results(&path, |stored, page| stored.settle_page(page));
        self.move_results(path, moves.unwrap_or_default(), None);
    }

    /// The page at `path` was saved as `written`.
    pub(crate) fn page_saved(&self, path: &str, written: &Written) {
        let told = self.with_results(path, |stored, page| stored.saved(page, written));
        if let Some((moves, saved)) = told.flatten() {
            self.move_results(path.to_string(), moves, Some(saved));
        }
    }

    fn move_results(&self, file: String, moves: Vec<CellMove>, saved: Option<SavedChunks>) {
        let saved = saved.filter(|saved| !saved.cell_ids.is_empty());
        let Some(daemon) = self
            .daemon()
            .filter(|_| !moves.is_empty() || saved.is_some())
        else {
            return;
        };
        let moved = daemon.call_in_order::<usize>(Call::MoveCellOutputs {
            file: file.clone(),
            moves,
            saved,
        });
        let wb = self.clone();
        self.task(async move {
            if let Err(err) = moved.await {
                tracing::warn!("the results of {file} stay where they were: {err:#}");
                wb.with_results(&file, |stored, page| stored.lost(page));
            }
        });
    }

    /// The document shown closes: as saved, or going back to that.
    pub(super) fn page_closes(&self) {
        let Some(path) = self.page_path() else {
            return;
        };
        let discarded = self.dirty.get_untracked();
        self.page.reread(self);
        if let Some(closed) = self.with_results(&path, |stored, page| stored.close(page, discarded))
        {
            self.tell_closed(path, closed);
        }
    }

    pub(super) fn parked_closes(&self, doc: &mut Parked) {
        if let Some((path, closed)) = doc.closes() {
            self.tell_closed(path, closed);
        }
    }

    /// The project closes, or Sandhill quits: its pages with it.
    pub(crate) fn pages_close(&self) {
        self.page_closes();
        let mut parked = self.inner.parked.take();
        for doc in parked.values_mut() {
            self.parked_closes(doc);
        }
        self.inner.parked.replace(parked);
    }

    /// Sent though the window closes; quitting waits for it.
    fn tell_closed(&self, file: String, closed: Closed) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let mut calls = Vec::new();
        if !closed.moves.is_empty() {
            calls.push(Call::MoveCellOutputs {
                file: file.clone(),
                moves: closed.moves,
                saved: None,
            });
        }
        if !closed.let_go.is_empty() {
            calls.push(Call::LetGoCellOutputs {
                file,
                cell_ids: closed.let_go,
            });
        }
        for call in calls {
            let told = daemon.call_in_order::<usize>(call);
            crate::quit::waits_for(async move {
                if let Err(err) = told.await {
                    tracing::warn!("{err:#}");
                }
            });
        }
    }
}
