//! An open document follows changes made to its file on disk by anything
//! else (an agent, a version switch, the Console, the Terminal, git),
//! checked once a second through the daemon while it shows, on This Mac and
//! on servers, as the Files pane is (Juanjose, 2026-12-19; the check of
//! Q1519, `docs/decisions/files.md`; Quarto pages and notebooks since
//! 2026-12-24).
//!
//! - With no unsaved edits it takes the change up by itself: one edit of
//!   the part that changed, so the caret and the scroll stay, and ⌘Z
//!   takes the change back (the document then unsaved).
//! - With unsaved edits it is not overwritten: one quiet line over the
//!   editor says so, with Reload (⌘Z brings the edits back) and Keep Mine
//!   (the next save writes them over the change).
//! - Gone from disk at two checks in a row (git and `sed -i` delete and
//!   write again), the line says so, with Close and Keep (kept, it is
//!   unsaved until a save writes it again).
//! - A save asked for over a change asks in the same line: Cancel, then
//!   the red Save Over; Escape is Cancel.
//!
//! On a Quarto page and in a notebook each result stays with its chunk or
//! cell, which says "edited since run" when its code changed. A notebook's
//! cells are taken up together: ⌘Z brings back all of what it was. A
//! Quarto document shown as cells is left as it is: a chunk's id there is
//! its place, so results would show under other code.

use std::rc::Rc;
use std::time::Duration;

use lsp_types::Position;
use nsh_base::editor::EditorEdit;
use nsh_base::{EditorApi, EditorPosition, EditorRange};
use nsh_core::prelude::*;
use sandhill_daemon::line_ends::{differing, kept, shown};
use sandhill_proto::{Call, FileStat, FileText};

use crate::daemon::{Daemon, runtime};
use crate::editor::find::position;
use crate::editor::language::doc::position_byte;
use crate::look::{self, palette};
use crate::notebook::{self, Cell, Format, Notebook};
use crate::workbench::{Link, Workbench};

const EVERY: Duration = Duration::from_secs(1);

/// Checks in a row that find the file gone before the line says so.
const GONE_AFTER: u8 = 2;

/// What the line over the editor says about the file on disk.
#[derive(Debug, Clone, PartialEq)]
pub enum OnDisk {
    /// It changed on disk while the document held unsaved edits: Reload
    /// or Keep Mine. `mtime_ms` is the change's, so each change is said
    /// once; `texts` is what the file's cells hold now, a script's or a
    /// page's its whole text (`None`: over 5 MB, or not a notebook any
    /// more).
    Changed {
        mtime_ms: i64,
        texts: Option<Vec<String>>,
    },
    /// It is gone from disk: Close or Keep.
    Deleted,
    /// A save asked for found it changed on disk: Cancel or Save Over.
    SaveOver,
}

/// Whether `nb` follows its file on disk: any document shown whole (not the
/// first 5 MB of a larger file), but for a Quarto document shown as cells.
pub(crate) fn follows(nb: &Notebook) -> bool {
    let as_cells = nb.format == Format::Quarto && !nb.quarto_source();
    !as_cells && !nb.truncated
}

/// Lives with the document view of `path`: checks the file once a second
/// (and once at the start, so a tab shown again catches up at once).
pub(crate) fn watch(wb: &Workbench, path: String) {
    let wb = wb.clone();
    spawn(async move {
        let rt = runtime();
        let mut gone = 0u8;
        // The change that could not be read (written half by now, or not a
        // notebook any more).
        let mut unread = None;
        let mut first = true;
        loop {
            if !first {
                let _ = rt.spawn(async { tokio::time::sleep(EVERY).await }).await;
            }
            first = false;
            let Some(daemon) = ready(&wb, &path) else {
                continue;
            };
            let load = wb.document_load();
            let base = wb.disk_mtime();
            let Ok(stats) = daemon
                .call::<Vec<FileStat>>(Call::StatFiles {
                    paths: vec![path.clone()],
                    pixels: false,
                })
                .await
            else {
                continue;
            };
            if !still(&wb, &path, load, base) {
                continue;
            }
            let Some(stat) = stats.into_iter().next().filter(|s| s.path == path) else {
                continue;
            };
            let said = said(&wb, load);
            let Some(mtime) = stat.mtime_ms else {
                gone = gone.saturating_add(1);
                // Kept (Keep) holds no text as read from disk: said once.
                let kept = wb.saved_text().is_none();
                if gone >= GONE_AFTER && said.is_none() && !kept {
                    wb.on_disk.set(Some((load, OnDisk::Deleted)));
                }
                continue;
            };
            gone = 0;
            if said == Some(OnDisk::Deleted) {
                // Back again (Keep was not pressed): compared as any change.
                wb.on_disk.set(None);
            }
            let told = matches!(said, Some(OnDisk::Changed { mtime_ms, .. }) if mtime_ms == mtime);
            if mtime == base || told || said == Some(OnDisk::SaveOver) {
                continue;
            }
            let read = follow(&wb, &daemon, &path, load, base).await;
            if read || !still(&wb, &path, load, base) {
                unread = None;
            } else if unread.replace(mtime) == Some(mtime) {
                // Said once, not read again until it changes.
                let texts = None;
                let mtime_ms = mtime;
                wb.on_disk
                    .set(Some((load, OnDisk::Changed { mtime_ms, texts })));
            }
        }
    });
}

/// The daemon to ask, while `path` shows, connected, with no save under
/// way and no question about a linked file waiting.
fn ready(wb: &Workbench, path: &str) -> Option<Rc<Daemon>> {
    let shown = wb
        .notebook
        .with_untracked(|nb| nb.as_ref().is_some_and(|nb| nb.path == path && follows(nb)));
    (shown
        && wb.link.get_untracked() == Link::Ready
        && !wb.saving.get_untracked()
        && !wb.linked.asking())
    .then(|| wb.daemon())
    .flatten()
}

/// Nothing changed while the daemon answered: the same document shows,
/// read or saved at the same time, and no save started.
fn still(wb: &Workbench, path: &str, load: u64, base: i64) -> bool {
    wb.document_load() == load
        && wb.disk_mtime() == base
        && !wb.saving.get_untracked()
        && wb
            .notebook
            .with_untracked(|nb| nb.as_ref().is_some_and(|nb| nb.path == path))
}

/// What the line says for the document shown at `load`.
fn said(wb: &Workbench, load: u64) -> Option<OnDisk> {
    wb.on_disk
        .get_untracked()
        .filter(|(said_for, _)| *said_for == load)
        .map(|(_, said)| said)
}

/// Reads the open document's file as opening does, and whether it is only
/// its first 5 MB.
fn read(
    wb: &Workbench,
    daemon: Rc<Daemon>,
    path: String,
) -> impl Future<Output = anyhow::Result<(FileText, bool)>> + 'static {
    let project = wb.project_path();
    let format = (wb.notebook).with_untracked(|nb| nb.as_ref().map(|nb| nb.format));
    async move {
        match format {
            Some(format @ (Format::Ipynb | Format::Quarto)) => {
                let read = crate::documents::read_whole(&daemon, &path, format).await;
                read.map(|read| (read, false))
            }
            _ => crate::documents::read_text_preview(daemon, path, project).await,
        }
    }
}

/// The file changed on disk: reads it and takes it up, or says so when the
/// document holds unsaved edits. `false` when it could not be read, or holds
/// no such document.
async fn follow(wb: &Workbench, daemon: &Rc<Daemon>, path: &str, load: u64, base: i64) -> bool {
    let Ok((read, truncated)) = read(wb, Rc::clone(daemon), path.to_string()).await else {
        return false;
    };
    crate::checks::hold_disk_change().await;
    // "Save over?" asked while it was read stays until it is answered; the
    // next check says the change, if it still holds.
    if !still(wb, path, load, base) || said(wb, load) == Some(OnDisk::SaveOver) {
        return true;
    }
    let changed = |texts| {
        let mtime_ms = read.mtime_ms;
        Some((load, OnDisk::Changed { mtime_ms, texts }))
    };
    // Now over 5 MB: the editor can't hold it whole, so it is said.
    if truncated {
        wb.on_disk.set(changed(None));
        return true;
    }
    let Some(again) = parsed(wb, path, &read.text) else {
        return false;
    };
    let same = if again.single_editor() {
        same_text(wb, &again, read.mtime_ms)
    } else {
        same_cells(wb, &again, read.mtime_ms)
    };
    if same {
        // Also when a change said before was taken back.
        wb.on_disk.set(None);
        return true;
    }
    if wb.dirty.get_untracked() {
        let texts = again.cells.iter().map(|cell| cell.source.clone());
        wb.on_disk.set(changed(Some(texts.collect())));
    } else {
        // Not yet in its editor (a tab just shown): the next check tries
        // again.
        take_up(wb, again, read.mtime_ms);
    }
    true
}

/// Whether `again`, read at `mtime_ms`, holds the text the open script, text
/// file or page has already, which then counts as read from it.
fn same_text(wb: &Workbench, again: &Notebook, mtime_ms: i64) -> bool {
    let new = again.cells[0].source.clone();
    let id = again.cells[0].id.clone();
    let saved = wb.saved_text();
    let current = wb.source_text(&id);
    if let (Some(saved), Some(current)) = (&saved, &current)
        && shown(saved) == shown(&new)
    {
        // Written again as it was (touched), or only with other line ends,
        // which are the document's too then: later saves expect it.
        if *saved != new {
            wb.edited(&id, &kept(&new, &shown(current), None));
            wb.saved_as(vec![new]);
        }
        wb.set_disk_mtime(mtime_ms);
        return true;
    }
    // The unsaved edits are what is on disk now.
    let same = current.is_some_and(|current| shown(&current) == shown(&new));
    if same {
        wb.took_up(again.clone(), mtime_ms);
    }
    same
}

/// The same for a notebook, its saved outputs and all: what the next save
/// writes comes from them too.
fn same_cells(wb: &Workbench, again: &Notebook, mtime_ms: i64) -> bool {
    let Some(nb) = wb.notebook.get_untracked() else {
        return false;
    };
    let texts = |nb: &Notebook| {
        nb.cells
            .iter()
            .map(|c| c.source.clone())
            .collect::<Vec<_>>()
    };
    let now = |c: &Cell| wb.source_text(&c.id).unwrap_or_else(|| c.source.clone());
    let Ok(on_disk) = again.render(&texts(again)) else {
        return false;
    };
    let holds = |texts: &[String]| nb.render(texts).is_ok_and(|text| text == on_disk);
    if holds(&wb.saved_texts()) {
        wb.set_disk_mtime(mtime_ms);
        return true;
    }
    let same = holds(&nb.cells.iter().map(now).collect::<Vec<_>>());
    if same {
        wb.took_up_same_cells(again.clone(), mtime_ms);
    }
    same
}

/// `text`, read from `path`, as the open document: of its kind (as it was
/// opened) and in its colouring, with its cell's id. It keeps the file's
/// line ends, which the next save writes again.
fn parsed(wb: &Workbench, path: &str, text: &str) -> Option<Notebook> {
    let nb = wb.notebook.get_untracked().filter(|nb| nb.path == path)?;
    let mut again = notebook::parse_as(path, text, nb.format).ok()?;
    if nb.quarto_source() {
        let sources: Vec<String> = again.cells.iter().map(|c| c.source.clone()).collect();
        return Some(crate::quarto_page::as_page(&again, &sources)).filter(Notebook::quarto_source);
    }
    if nb.format == Format::Ipynb {
        return Some(again);
    }
    if again.cells.len() != 1 {
        return None;
    }
    again.language = nb.language.clone();
    again.cells[0].id = nb.cells[0].id.clone();
    Some(again)
}

/// Puts `again`, read at `mtime_ms`, in the open document and its editors;
/// whether it could. Only when the editors shown hold the document's text:
/// a tab just shown may not have its editor yet (or still the last tab's),
/// and taking it up then would leave the old text on screen counted as the
/// new, for the next save to write over the change.
fn take_up(wb: &Workbench, again: Notebook, mtime_ms: i64) -> bool {
    if again.single_editor() {
        let Some(api) = holding(wb, 0) else {
            return false;
        };
        if again.quarto_source() {
            wb.page.take_up(wb, &api, again, mtime_ms);
        } else {
            let text = shown(&again.cells[0].source).into_owned();
            // What saves compare with first, so the editor's change is not
            // unsaved.
            wb.took_up(again, mtime_ms);
            replace_keeping_place(&api, &text);
        }
    } else {
        // Typed a moment ago, an editor says so a moment later.
        let cells = (wb.notebook).with_untracked(|nb| nb.as_ref().map_or(0, |nb| nb.cells.len()));
        let behind = |ix: &usize| wb.find.editor(*ix).is_some() && holding(wb, *ix).is_none();
        if (0..cells).any(|ix| behind(&ix)) {
            return false;
        }
        wb.took_up_cells(again, mtime_ms);
    }
    wb.on_disk.set(None);
    true
}

/// The editor of the open document's cell `index`, once it holds the cell's
/// text (a tab just shown may not have its editor yet, or still the last
/// tab's).
pub(crate) fn holding(wb: &Workbench, index: usize) -> Option<Rc<EditorApi>> {
    let (api, _) = wb.find.editor(index)?;
    let id = wb
        .notebook
        .with_untracked(|nb| nb.as_ref()?.cells.get(index).map(|c| c.id.clone()))?;
    let text = wb.source_text(&id)?;
    (api.value() == *shown(&text)).then_some(api)
}

/// Where the place `at` of `old` is in `new`: with the text around it, as
/// one edit of the part that differs carries it.
pub(crate) fn carried(old: &str, new: &str, at: EditorPosition) -> EditorPosition {
    let (start, old_end, new_end) = differing(old, new);
    let byte = position_byte(old, Position::new(at.line, at.column));
    let now = if byte < start {
        byte
    } else if byte >= old_end {
        byte - old_end + new_end
    } else {
        new_end
    };
    position(new, now)
}

/// Makes the editor's text `new` by one edit of the part that differs:
/// the caret and selections move with the text around them, the scroll
/// stays, and ⌘Z takes it back in one step.
fn replace_keeping_place(api: &EditorApi, new: &str) {
    let old = api.value();
    if old == new {
        return;
    }
    let (start, old_end, new_end) = differing(&old, new);
    let at = |byte: usize| api.offset_to_position(old[..byte].encode_utf16().count() as u32);
    let range = EditorRange::new(at(start), at(old_end));
    let scroll = api.scroll_offset();
    api.edit(vec![EditorEdit::new(
        range,
        new[start..new_end].to_string(),
    )]);
    api.set_scroll_offset(scroll);
}

/// Reload: the file as it is on disk now, in place of the unsaved edits
/// (⌘Z brings them back).
fn reload(wb: &Workbench, path: String) {
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let load = wb.document_load();
    let read = read(wb, daemon, path.clone());
    let wb2 = wb.clone();
    wb.task(async move {
        let read = read.await;
        let wb = wb2;
        if wb.document_load() != load
            || wb.saving.get_untracked()
            || said(&wb, load) == Some(OnDisk::SaveOver)
        {
            return;
        }
        let name = crate::welcome::base_name(&path).to_string();
        match read {
            Ok((_, true)) => wb.notice.problem(format!(
                "{name} is now over 5 MB: close it and open it again to see it."
            )),
            Ok((read, false)) => match parsed(&wb, &path, &read.text) {
                Some(again) => {
                    take_up(&wb, again, read.mtime_ms);
                }
                None => wb.notice.problem(format!(
                    "Reloading failed: what {name} holds now is not a notebook."
                )),
            },
            Err(err) => wb.notice.problem(format!("Reloading failed: {err:#}")),
        }
    });
}

/// Save Over: what is on disk now is what the save expects, so a further
/// change made meanwhile is still caught.
fn save_over(wb: &Workbench, path: String) {
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let load = wb.document_load();
    let stat = daemon.call::<Vec<FileStat>>(Call::StatFiles {
        paths: vec![path.clone()],
        pixels: false,
    });
    let wb2 = wb.clone();
    wb.task(async move {
        let stat = stat.await;
        let wb = wb2;
        if wb.document_load() != load {
            return;
        }
        if let Some(mtime) = stat
            .ok()
            .and_then(|s| s.into_iter().next())
            .filter(|s| s.path == path)
            .and_then(|s| s.mtime_ms)
        {
            wb.set_disk_mtime(mtime);
        }
        wb.on_disk.set(None);
        wb.save();
    });
}

/// The line over the open document is there (tracked): a notebook's strip
/// then stands above it instead of floating.
pub(crate) fn says(wb: &Workbench) -> bool {
    let load = wb.document_load();
    (wb.on_disk).with(|said| said.as_ref().is_some_and(|(said_for, _)| *said_for == load))
}

/// The quiet line over the editor of `path`, while there is something
/// to say about its file on disk. Said for another document shown before
/// (another tab, or this file before it was closed), it stays unsaid: the
/// first check says it again if it still holds.
pub(crate) fn line(wb: &Workbench, path: String) -> impl IntoElement {
    let wb = wb.clone();
    let load = wb.document_load();
    dynamic(move || {
        let said = wb
            .on_disk
            .get()
            .filter(|(said_for, _)| *said_for == load)
            .map(|(_, said)| said)?;
        Some(bar(&wb, &path, said))
    })
}

fn bar(wb: &Workbench, path: &str, said: OnDisk) -> View {
    let p = palette();
    let name = crate::welcome::base_name(path).to_string();
    let button = |label: &str, id: &str, act: Box<dyn Fn()>| {
        crate::window::button(label, false)
            .h(move || px(look::control_row()))
            .test_id(id)
            .on_press(act)
    };
    let (words, buttons) = match said {
        OnDisk::Changed { mtime_ms, texts } => {
            let (reload_wb, keep_wb) = (wb.clone(), wb.clone());
            let reload_path = path.to_string();
            (
                format!("{name} changed on disk."),
                vec![
                    button(
                        "Reload",
                        "on-disk-reload",
                        Box::new(move || reload(&reload_wb, reload_path.clone())),
                    ),
                    button(
                        "Keep Mine",
                        "on-disk-keep",
                        Box::new(move || {
                            // The next save writes the edits over the
                            // change, and they are unsaved against it.
                            keep_wb.set_disk_mtime(mtime_ms);
                            if let Some(texts) = texts.clone() {
                                keep_wb.saved_as(texts);
                            }
                            // Also when only a notebook's outputs differ.
                            keep_wb.dirty.set(true);
                            keep_wb.on_disk.set(None);
                        }),
                    ),
                ],
            )
        }
        OnDisk::Deleted => {
            let (close_wb, keep_wb) = (wb.clone(), wb.clone());
            (
                format!("{name} was deleted on disk."),
                vec![
                    button(
                        "Close",
                        "on-disk-close",
                        Box::new(move || close_wb.close_file()),
                    ),
                    button(
                        "Keep",
                        "on-disk-keep",
                        Box::new(move || {
                            keep_wb.kept_without_file();
                            keep_wb.on_disk.set(None);
                        }),
                    ),
                ],
            )
        }
        OnDisk::SaveOver => {
            let (cancel_wb, escape_wb, save_wb) = (wb.clone(), wb.clone(), wb.clone());
            let save_path = path.to_string();
            look::on_escape(move || escape_wb.on_disk.set(None));
            (
                format!(
                    "Save over {name}? It changed on disk since it was opened; yours replaces it."
                ),
                vec![
                    button(
                        "Cancel",
                        "on-disk-cancel",
                        Box::new(move || cancel_wb.on_disk.set(None)),
                    ),
                    crate::window::danger_button("Save Over", move || {
                        save_over(&save_wb, save_path.clone())
                    })
                    .h(move || px(look::control_row()))
                    .test_id("on-disk-save-over"),
                ],
            )
        }
    };
    view()
        .flex_row()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_8))
        .px(px(look::PANE_PAD_X))
        .py(px(look::GAP_6))
        .bg(p.chrome)
        .test_id("on-disk")
        .child(
            text(words)
                .text_size(move || px(look::small()))
                .text_color(p.muted),
        )
        .children(buttons)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn apply(old: &str, new: &str) -> String {
        let (start, old_end, new_end) = differing(old, new);
        format!(
            "{}{}{}",
            &old[..start],
            &new[start..new_end],
            &old[old_end..]
        )
    }

    #[test]
    fn only_the_changed_part_is_replaced() {
        let old = "genes <- c(\"TP53\")\nsummary(fit)\n";
        let new = "library(DESeq2)\ngenes <- c(\"TP53\")\nsummary(fit)\n";
        assert_eq!(differing(old, new), (0, 0, 16));
        assert_eq!(differing("abc", "abc"), (3, 3, 3));
        // A line changed in the middle: what comes before and after stays.
        assert_eq!(differing("a\nb\nc\n", "a\nB\nc\n"), (2, 3, 3));
        // Repeated text is not counted twice.
        assert_eq!(differing("aa", "a"), (1, 2, 1));
        // Characters of several bytes are not cut.
        assert_eq!(differing("基因 TP53", "基因组 TP53"), (6, 6, 9));
    }

    #[test]
    fn a_caret_goes_with_the_text_around_it() {
        let place = |line, column| EditorPosition::new(line, column);
        let old = "genes <- 基因\nsummary(TP53)\n";
        let new = "# theirs\ngenes <- 基因\nsummary(TP53)\n";
        assert_eq!(carried(old, new, place(0, 11)), place(1, 11));
        // A part that changed: after what is there now.
        assert_eq!(carried("a TP53 b", "a MYC b", place(0, 4)), place(0, 5));
        assert_eq!(carried("a TP53 b", "a MYC b", place(0, 8)), place(0, 7));
    }

    proptest! {
        /// A caret outside the part that changed has the same text before
        /// it, or after it, as it had.
        #[test]
        fn a_caret_keeps_the_text_beside_it(
            old in "[a-c\n基 ]{0,12}",
            new in "[a-c\n基 ]{0,12}",
            at in any::<prop::sample::Index>(),
        ) {
            let places: Vec<usize> = old.char_indices().map(|(i, _)| i).chain([old.len()]).collect();
            let byte = *at.get(&places);
            let now = carried(&old, &new, position(&old, byte));
            let now = position_byte(&new, Position::new(now.line, now.column));
            let (start, old_end, _) = differing(&old, &new);
            if byte < start {
                prop_assert_eq!(&new[..now], &old[..byte]);
            } else if byte >= old_end {
                prop_assert_eq!(&new[now..], &old[byte..]);
            }
        }

        /// The edit made from `differing` turns `old` into `new`, on
        /// character boundaries, and leaves nothing out when they are the same.
        #[test]
        fn the_edit_gives_the_new_text(old in "[a-c\\n基 ]{0,12}", new in "[a-c\\n基 ]{0,12}") {
            let (start, old_end, new_end) = differing(&old, &new);
            prop_assert!(start <= old_end && start <= new_end);
            prop_assert!(old.is_char_boundary(start) && old.is_char_boundary(old_end));
            prop_assert!(new.is_char_boundary(start) && new.is_char_boundary(new_end));
            prop_assert_eq!(apply(&old, &new), new.clone());
            if old == new {
                prop_assert_eq!(old_end, start);
                prop_assert_eq!(new_end, start);
            }
        }
    }
}
