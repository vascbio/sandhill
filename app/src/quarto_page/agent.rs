//! The AI in the page (`docs/design/quarto-page-plan.md`, phase 3): what an
//! agent reads of the page as it is, unsaved text too, and what it changes,
//! each change one edit of the page's text that one ⌘Z takes back. The page
//! is left unsaved, for the user to look first (Q622).
//!
//! An agent names a chunk by its id and its code as it read it
//! (`sandhill_daemon::cells::chunks`): the page is read again, compared and
//! edited at once, nothing between. What the user typed is never written
//! over: the edit is refused, saying why. Keep and Undo for each change
//! stand under its chunk (`agents::changes`, [`Card`]).

use std::collections::HashMap;
use std::rc::Rc;

use anyhow::{Context as _, Result, bail, ensure};
use nsh_base::editor::EditorEdit;
use nsh_base::{EditorApi, EditorPosition, EditorRange};
use sandhill_daemon::{
    cells::{
        self,
        chunks::{self as places, Change as Splice, Named, Place, Removed},
    },
    line_ends::{differing, shown},
    ties::digest,
};
use sandhill_proto::{ChunkNow, ChunksNow};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::code::Parsed;
use super::{Chunk, Page, stored};
use crate::agents::{
    cell_ai,
    changes::{Added, Change, Taken, new_uid},
};
use crate::editor::diff::{self, DiffLine};
use crate::notebook::Notebook;
use crate::workbench::Workbench;

/// An edit made, as the daemon and the run after it need it.
pub struct Edited {
    pub cell_id: String,
    pub language: String,
    /// A chunk added: the one above it.
    pub after: Option<String>,
    /// The chunk; none once deleted.
    pub key: Option<u64>,
}

/// A chunk the agent deleted, until brought back or let go.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gone {
    pub uid: u64,
    /// The document's path.
    pub file: String,
    pub by: String,
    removed: Removed,
    /// The chunks that stood around it.
    above: Option<String>,
    below: Option<String>,
    /// Its key in the page, which it has again once it is back, by Undo or
    /// ⌘Z.
    #[serde(skip)]
    key: Option<u64>,
    /// It is, or the user deleted it themselves since.
    #[serde(skip)]
    pub back: bool,
}

impl Gone {
    /// Chunks' ids changed.
    pub fn rename(&mut self, renames: &HashMap<&str, &str>) {
        for id in [&mut self.above, &mut self.below].into_iter().flatten() {
            if let Some(new) = renames.get(id.as_str()) {
                *id = (*new).to_owned();
            }
        }
    }

    /// Its first line of code, else its first option.
    pub fn line(&self) -> &str {
        let lines = self.removed.chunk().lines().skip(1).map(str::trim);
        let lines = lines.filter(|line| !line.is_empty() && !line.starts_with("```"));
        let code = lines.clone().find(|line| !line.starts_with("#|"));
        code.or_else(|| lines.clone().next()).unwrap_or_default()
    }

    /// The place among `chunks` it goes back to: above this one.
    pub fn place(&self, chunks: &[Chunk]) -> usize {
        let at = |id: &Option<String>| {
            let id = id.as_ref()?;
            chunks.iter().position(|chunk| chunk.id == *id)
        };
        match (at(&self.above), at(&self.below)) {
            (Some(above), _) => above + 1,
            (None, Some(below)) => below,
            // It was the first, or none around it is there.
            (None, None) if self.above.is_none() => 0,
            (None, None) => chunks.len(),
        }
    }
}

/// What the agent changed in a chunk, as it shows under it.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub words: String,
    /// The lines Undo takes back; none for a chunk it added.
    pub lines: Vec<DiffLine>,
}

/// The page's editor, once it is on screen.
fn editor(wb: &Workbench) -> Result<Rc<EditorApi>> {
    let editor = wb.find.editor(0).filter(|_| wb.page.drawn(wb));
    let (api, _) = editor.context("Sandhill is still opening this document. Call again.")?;
    Ok(api)
}

/// The position of byte `at` of `text` in its editor.
fn position(text: &str, at: usize) -> EditorPosition {
    let line = text[..at].rfind('\n').map_or(0, |end| end + 1);
    let number = text[..line].matches('\n').count();
    let column = text[line..at].encode_utf16().count();
    EditorPosition::new(number as u32, column as u32)
}

/// Makes `changes` of the page's text, as one edit, reads the chunks again
/// and does `then`, which may add or take away lines under them. The caret
/// and the lines in view stay with their text.
fn splice(
    wb: &Workbench,
    api: &EditorApi,
    page: &Parsed,
    changes: &[&Splice],
    then: impl FnOnce(),
) {
    let empty = |change: &&&Splice| change.at.is_empty() && change.text.is_empty();
    let changes: Vec<&&Splice> = changes.iter().filter(|change| !empty(change)).collect();
    if changes.is_empty() {
        return then();
    }
    let first = api.visible_range().start;
    let top = |at: EditorPosition| {
        let bounds = api.range_bounds(EditorRange::new(at, at));
        bounds.first().map(|bounds| bounds.bounds.origin.y)
    };
    let (scroll, was) = (api.scroll_offset(), top(first));
    let mut line = first.line;
    let edits = changes.iter().map(|change| {
        let (from, to) = (
            position(&page.text, change.at.start),
            position(&page.text, change.at.end),
        );
        // The first line in view, where it will be.
        if first.line > to.line {
            line += change.text.matches('\n').count() as u32;
            line -= to.line - from.line;
        }
        EditorEdit::new(EditorRange::new(from, to), change.text.clone())
    });
    let edits: Vec<EditorEdit> = edits.collect();
    api.edit(edits);
    wb.page.edited(wb, &api.value());
    wb.page.reread(wb);
    then();
    let now = top(EditorPosition::new(line, 0));
    let mut place = scroll;
    if let (Some(was), Some(now)) = (was, now) {
        place.y = api.scroll_offset().y + (now - was);
    }
    api.set_scroll_offset(place);
}

impl Page {
    /// Where a new chunk goes when the agent doesn't say: where the caret
    /// is, and under the chunk it added from there last.
    fn place(&self, api: &EditorApi, page: &Parsed) -> Result<Place> {
        let line = api.selections().last().map_or(0, |at| at.head.line);
        let added = self
            .inner
            .added
            .get()
            .filter(|added| added.0 == self.above(line));
        let added = added.and_then(|(_, key)| self.index(key));
        match added {
            Some(at) => Ok(Place::Under(at)),
            None => places::place_at(&page.text, &page.chunks, line as usize),
        }
    }

    /// The chunk `line` is in, or the nearest above it.
    fn above(&self, line: u32) -> Option<u64> {
        self.chunks.with_untracked(|chunks| {
            let above = chunks.iter().rev().find(|chunk| chunk.open <= line);
            above.map(|chunk| chunk.key)
        })
    }

    fn index(&self, key: u64) -> Option<usize> {
        let chunks = self.chunks;
        chunks.with_untracked(|chunks| chunks.iter().position(|chunk| chunk.key == key))
    }

    /// The chunk now at `at`.
    fn nth(&self, at: usize) -> Option<Chunk> {
        self.chunks.with_untracked(|chunks| chunks.get(at).cloned())
    }
}

/// An agent's `add_cell`, `edit_cell` or `delete_cell` (`method`), or the
/// user's own Add Cell Below, which has no `by`.
pub fn edit(wb: &Workbench, method: &str, params: &Value) -> Result<Edited> {
    let api = editor(wb)?;
    let asked = |name: &str| params[name].as_str();
    let file = asked("file").context("No file was given")?;
    let name = crate::welcome::base_name(file);
    let line = params["line"].as_u64().map(|line| line as usize);
    // What was typed a moment ago is read first; from here to the edit
    // nothing else runs.
    wb.page.reread(wb);
    let page = wb.page.parsed(&api.value());
    let named = |id| Named {
        id,
        code: asked(if method == "add_cell" {
            "after_code"
        } else {
            "old_code"
        }),
        line,
        asks: if method == "add_cell" {
            "after_code"
        } else {
            "old_code"
        },
    };
    let code = asked("code").unwrap_or_default();
    let ai = wb.agents.cell_ai;
    match method {
        "add_cell" => {
            let place = match asked("after") {
                Some(id) => Place::Under(places::find_place(&page.chunks, &named(id), name)?),
                None => wb.page.place(&api, &page)?,
            };
            let above = match place {
                Place::Under(at) => Some(at),
                Place::Below(line) => {
                    (page.chunks.iter()).rposition(|chunk| chunk.open_line <= line + 1)
                }
                Place::Last => page.chunks.len().checked_sub(1),
            };
            let language =
                cells::chunk_language(&page.text, &page.chunks, above, asked("language"), file)?;
            let (change, at) = places::add(&page.text, &page.chunks, place, &language, code)?;
            let caret = api.selections().last().map_or(0, |at| at.head.line);
            let gap = wb.page.above(caret);
            let added = asked("by").map(|by| {
                let text = change.apply(&page.text);
                let now = wb.page.parsed(&text);
                let new = &now.chunks[at];
                let lead = change.text.find("```").unwrap_or(0);
                let added = Added {
                    code: text[places::inside(&text, new)].to_owned(),
                    lead: change.text[..lead].to_owned(),
                    tail: change.text[new.to - change.at.start..].to_owned(),
                };
                Change::added(by, added)
            });
            splice(wb, &api, &page, &[&change], || {
                if let (Some(added), Some(chunk)) = (added, wb.page.nth(at)) {
                    ai.set_change(file, &chunk.id, added);
                }
            });
            let chunk = wb.page.nth(at).context("The new chunk was not found")?;
            wb.page.inner.added.set(Some((gap, chunk.key)));
            Ok(Edited {
                after: at.checked_sub(1).and_then(|at| Some(wb.page.nth(at)?.id)),
                cell_id: chunk.id,
                language,
                key: Some(chunk.key),
            })
        }
        "edit_cell" => {
            let id = asked("cell_id").context("No cell was given")?;
            let at = places::find(&page.chunks, &named(id), name)?;
            let change = places::set_code(&page.text, &page.chunks, at, code)?;
            let before = page.text[places::inside(&page.text, &page.chunks[at])].to_owned();
            let text = change.apply(&page.text);
            let after = text[places::inside(&text, &wb.page.parsed(&text).chunks[at])].to_owned();
            // Known before the text changes, which asks what stands of it.
            let known = wb.page.nth(at).context("The chunk was not found")?;
            let by = asked("by").unwrap_or("the agent");
            ai.edited(file, &known.id, by, before, after);
            splice(wb, &api, &page, &[&change], || ());
            let chunk = wb.page.nth(at).context("The chunk was not found")?;
            Ok(Edited {
                cell_id: chunk.id,
                language: chunk.language,
                after: None,
                key: Some(chunk.key),
            })
        }
        "delete_cell" => {
            let id = asked("cell_id").context("No cell was given")?;
            let at = places::find(&page.chunks, &named(id), name)?;
            let chunk = wb.page.nth(at).context("The chunk was not found")?;
            let change = places::remove(&page.text, &page.chunks, at)?;
            let removed = Removed::new(&page.text, &page.chunks, at, &change);
            splice(wb, &api, &page, &[&change], || {
                ai.gone.update(|all| {
                    all.retain(|gone| gone.key != Some(chunk.key));
                    all.push(Gone {
                        uid: new_uid(),
                        file: file.to_owned(),
                        by: asked("by").unwrap_or("the agent").to_owned(),
                        removed,
                        above: (at.checked_sub(1)).and_then(|at| Some(wb.page.nth(at)?.id)),
                        below: wb.page.nth(at).map(|chunk| chunk.id),
                        key: Some(chunk.key),
                        back: false,
                    });
                });
            });
            Ok(Edited {
                cell_id: chunk.id,
                language: chunk.language,
                after: None,
                key: None,
            })
        }
        _ => bail!("Unknown editor action"),
    }
}

impl Page {
    /// The page's file holds `again` now, read at `mtime_ms`
    /// (`crate::on_disk`): one edit of the part that changed, which ⌘Z takes
    /// back, the caret and the lines in view with their text. Each result
    /// stays with its chunk, kept with this text; that of a chunk that went
    /// waits for it, also once the page is closed.
    pub(crate) fn take_up(&self, wb: &Workbench, api: &EditorApi, again: Notebook, mtime_ms: i64) {
        // The chunks as they are before the change, typed a moment ago too.
        self.reread(wb);
        let page = self.now(wb);
        let path = again.path.clone();
        let new = shown(&again.cells[0].source).into_owned();
        let (start, old_end, new_end) = differing(&page.text, &new);
        let change = Splice {
            at: start..old_end,
            text: new[start..new_end].to_owned(),
        };
        // What saves compare with first, so the edit is not unsaved.
        wb.took_up(again, mtime_ms);
        self.inner.from_disk.set(true);
        splice(wb, api, &page, &[&change], || {});
        self.inner.from_disk.set(false);
        if let Some(written) = self.written(wb) {
            wb.page_saved(&path, &written);
        }
    }
}

/// Refuses an agent's edit while the page is not what the file would become:
/// a save under way, or a file on disk that changed since the page read it
/// (`mtime_ms`, as the daemon sees it now).
pub fn check_disk(wb: &Workbench, params: &Value) -> Result<()> {
    let name = crate::welcome::base_name(params["file"].as_str().unwrap_or_default());
    ensure!(
        !wb.saving.get_untracked(),
        "Nothing was changed: {name} is being saved. Call again."
    );
    match params["mtime_ms"].as_i64() {
        Some(mtime) if mtime == wb.disk_mtime() => Ok(()),
        // The page reads it by itself within a second.
        Some(_) if !wb.dirty.get_untracked() => bail!(
            "Nothing was changed: {name} changed on disk, and Sandhill is reading it again. Wait a moment, read it and call again."
        ),
        Some(_) => bail!(
            "Nothing was changed: {name} changed on disk while it has unsaved changes in the user's window. Ask the user to choose Reload or Keep Mine above it, then read it and call again."
        ),
        None => bail!(
            "Nothing was changed: {name} is no longer on disk. Ask the user what to do with it."
        ),
    }
}

/// The page's chunks as they are now, and where the caret is.
pub fn read(wb: &Workbench) -> Result<ChunksNow> {
    let api = editor(wb)?;
    // Results go to their chunks' ids in the daemon first, whoever asks
    // for them next.
    wb.settle_results();
    let chunks = wb.page.shown(wb, chunks_now).context("Call again.")?;
    let head = api.selections().last().map(|at| at.head.line);
    let caret_chunk = wb.page.chunks.with_untracked(|chunks| {
        let holds =
            |chunk: &&Chunk| head.is_some_and(|at| (chunk.open..=chunk.close).contains(&at));
        chunks.iter().find(holds).map(|chunk| chunk.id.clone())
    });
    Ok(ChunksNow {
        chunks,
        in_window: true,
        unsaved: wb.dirty.get_untracked(),
        caret: head.map(|line| line + 1),
        caret_chunk,
        selection: Some(api.selected_text()).filter(|text| !text.is_empty()),
    })
}

/// The chunks of a page, shown or in a tab behind, each with its own run.
pub(crate) fn chunks_now(page: &stored::Shown) -> Vec<ChunkNow> {
    let now = page.chunks.iter().map(|chunk| {
        let run = page.results.get(&chunk.id);
        let run = run.filter(|run| !run.run.is_empty());
        ChunkNow {
            cell_id: chunk.id.clone(),
            language: chunk.language.clone(),
            line: chunk.open + 1,
            code: chunk.code.clone(),
            run: run.map(|run| run.run.clone()),
            ran_ms: run.and_then(|run| run.started_ms),
        }
    });
    now.collect()
}

/// Shows the chunk an agent just added or changed, lit up for a moment,
/// unless General's "Follow the AI's edits" is off.
pub fn follow(wb: &Workbench, key: u64) {
    if !crate::settings::general().follow_agent {
        return;
    }
    let (Some((api, _)), Some(chunk)) = (wb.find.editor(0), wb.page.chunk(key)) else {
        return;
    };
    // All of it when it fits, else from its top.
    api.reveal_position(EditorPosition::new(chunk.close, 0), false);
    api.reveal_position(EditorPosition::new(chunk.open, 0), false);
    crate::cells::light(wb, &chunk.id);
}

/// `with` on the page's text and the chunk with `key` in it, just read.
fn with_chunk<T>(
    wb: &Workbench,
    key: u64,
    with: impl FnOnce(&EditorApi, &Parsed, usize, &Chunk) -> Result<T>,
) -> Result<T> {
    let api = editor(wb)?;
    wb.page.reread(wb);
    let page = wb.page.parsed(&api.value());
    let at = wb.page.index(key).filter(|at| *at < page.chunks.len());
    let at = at.context("The chunk is no longer there.")?;
    let chunk = wb.page.nth(at).context("The chunk is no longer there.")?;
    with(&api, &page, at, &chunk)
}

/// Keep under the chunk with `key`: the agent's change is the user's now.
pub fn keep(wb: &Workbench, key: u64) {
    let (Some(chunk), Some(file)) = (wb.page.chunk(key), path(wb)) else {
        return;
    };
    cell_ai::keep(wb, &file, &chunk.id);
}

/// Undo under it: the agent's lines go, those typed since stay. One edit,
/// so ⌘Z brings the change back, and Undo with it.
pub fn undo(wb: &Workbench, key: u64) {
    let Some(file) = path(wb) else { return };
    let ai = wb.agents.cell_ai;
    let undone = with_chunk(wb, key, |api, page, at, chunk| {
        let change = ai.change(&file, &chunk.id).context("Nothing to undo")?;
        let now = &page.text[places::inside(&page.text, &page.chunks[at])];
        let who = cell_ai::agent_name(&change.by);
        let edit = match (change.taken_back(now), &change.added) {
            (Taken::To(text), _) => places::set_inside(&page.text, &page.chunks, at, &text)?,
            (Taken::Out, Some(added)) => {
                places::take_out(&page.text, &page.chunks, at, &added.lead, &added.tail)?
            }
            (_, Some(_)) => bail!(
                "You changed this cell after {who} added it, so it stays. Delete it in the text if you don’t want it."
            ),
            _ => bail!(
                "You changed the same lines after {who} did, so they stay. ⌘Z goes back one step at a time."
            ),
        };
        ai.undone(&file, &chunk.id, now);
        splice(wb, api, page, &[&edit], || ());
        Ok(())
    });
    if let Err(err) = undone {
        wb.notice.problem(format!("{err:#}"));
    }
}

/// Gives the chunks with these keys other code, each from what it holds
/// now, as one edit.
pub fn set_codes(wb: &Workbench, codes: &[(u64, String, String)]) -> Result<()> {
    let api = editor(wb)?;
    wb.page.reread(wb);
    let page = wb.page.parsed(&api.value());
    let changes = codes.iter().map(|(key, old, new)| {
        let chunk = wb.page.chunk(*key).filter(|chunk| chunk.code == *old);
        let at = chunk.and_then(|chunk| wb.page.index(chunk.key));
        let at = at.context("The chunk changed since")?;
        places::set_code(&page.text, &page.chunks, at, new)
    });
    let changes: Vec<Splice> = changes.collect::<Result<_>>()?;
    splice(wb, &api, &page, &changes.iter().collect::<Vec<_>>(), || ());
    Ok(())
}

/// Undo on a deleted chunk's line, `gone`: back where it was.
pub fn put_back(wb: &Workbench, gone: &Gone) {
    let back = || {
        let api = editor(wb)?;
        wb.page.reread(wb);
        let page = wb.page.parsed(&api.value());
        let at = wb.page.chunks.with_untracked(|chunks| gone.place(chunks));
        let change = gone.removed.put_back(&page.text, &page.chunks, at)?;
        // Its line goes; ⌘Z deletes it again, and the line is there again.
        splice(wb, &api, &page, &[&change], || {
            let key = wb.page.nth(at).map(|chunk| chunk.key);
            wb.agents.cell_ai.gone.update(|all| {
                if let Some(own) = all.iter_mut().find(|one| one.uid == gone.uid) {
                    (own.key, own.back) = (key, true);
                }
            });
            // One from an earlier opening was in no page read since.
            let mut left = wb.page.inner.left.borrow_mut();
            left.insert(gone.uid, digest(&page.text));
        });
        anyhow::Ok(())
    };
    if let Err(err) = back() {
        wb.notice.problem(format!("{err:#}"));
    }
}

fn path(wb: &Workbench) -> Option<String> {
    let notebook = wb.notebook;
    notebook.with_untracked(|nb| nb.as_ref().map(|nb| nb.path.clone()))
}

impl Page {
    /// The changes of the agent that stand in the page's text now: ⌘Z and
    /// ⇧⌘Z take them back and make them again. Asked at each key typed.
    pub(super) fn follow_changes(&self, wb: &Workbench) {
        let Some(file) = path(wb) else { return };
        let ai = wb.agents.cell_ai;
        if !ai.changed_in(&file) {
            return;
        }
        let page = self.now(wb);
        let known = self.chunks.get_untracked();
        // Chunks come and go: the page is read again in a moment.
        if known.len() != page.chunks.len() {
            return;
        }
        for (chunk, now) in known.iter().zip(&page.chunks) {
            let inside = || &page.text[places::inside(&page.text, now)];
            ai.follow(&file, &chunk.id, inside);
        }
    }

    /// Which of the chunks the agent deleted are back. One that is not
    /// there again was deleted by the agent only in the text it left
    /// (⇧⌘Z, or ⌘Z after Undo); else the user deleted it.
    fn follow_gone(&self, wb: &Workbench, file: &str) {
        let ai = wb.agents.cell_ai;
        let mut all = ai.gone.get_untracked();
        let mut left = self.inner.left.borrow_mut();
        left.retain(|uid, _| all.iter().any(|gone| gone.uid == *uid));
        let mut moved = false;
        for gone in all.iter_mut().filter(|gone| gone.file == file) {
            let there = |key| self.index(key).is_some();
            let back = gone.key.is_some_and(there) || {
                let now = digest(&self.now(wb).text);
                gone.back && left.get(&gone.uid) != Some(&now) || {
                    left.insert(gone.uid, now);
                    false
                }
            };
            moved |= back != gone.back;
            gone.back = back;
        }
        if moved {
            ai.gone.set(all);
        }
    }

    /// Works out again what shows under each chunk of the agent's changes.
    /// Reads no signal.
    pub(super) fn show_cards(&self, wb: &Workbench) {
        if self.inner.read.get() != self.inner.typed.get() || !self.drawn(wb) {
            return;
        }
        let ai = wb.agents.cell_ai;
        let file = path(wb).unwrap_or_default();
        self.follow_gone(wb, &file);
        let chunks = self.chunks.get_untracked();
        let mut cards = HashMap::new();
        if ai.changed_in(&file) {
            self.follow_changes(wb);
            let page = self.now(wb);
            for (chunk, now) in chunks.iter().zip(&page.chunks) {
                let inside = &page.text[places::inside(&page.text, now)];
                let change = ai.change(&file, &chunk.id);
                if let Some(card) = change.and_then(|change| card(&change, inside)) {
                    cards.insert(chunk.key, card);
                }
            }
        }
        if self.cards.with_untracked(|known| *known != cards) {
            self.cards.set(cards);
        }
    }
}

fn card(change: &Change, now: &str) -> Option<Card> {
    if change.gone(now) {
        return None;
    }
    let before = match change.taken_back(now) {
        Taken::To(before) => before,
        _ => change.before().to_owned(),
    };
    Some(match change.added {
        Some(_) => Card {
            words: cell_ai::told(&change.by, "added"),
            lines: Vec::new(),
        },
        None => Card {
            words: cell_ai::story_line(&change.by, &before, now),
            lines: diff::diff(&before, now),
        },
    })
}
