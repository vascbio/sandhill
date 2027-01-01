//! What a document keeps when its editors are made again, or its tab goes
//! somewhere else, for a reason other than another tab showing
//! ([`super::Parked`]): its cells changed, its
//! file was renamed, its connection dropped (Juanjose, 2026-12-23,
//! `docs/decisions/editor-and-kernels.md`).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use nsh_base::editor::EditorKept;
use nsh_core::prelude::*;
use sandhill_daemon::line_ends::shown;
use sandhill_proto::{Call, SessionInfo, SessionStatus, Subscribed};

use super::restored::Results;
use super::{Parked, Session, Shape, Workbench};
use crate::daemon::Daemon;
use crate::notebook::{self, Notebook};
use crate::on_disk::carried;

/// What a document's editors hold beside their text, by their order, and
/// where its page was.
struct Editors {
    kept: HashMap<usize, EditorKept>,
    scroll: f32,
    place: Option<crate::quarto_page::Place>,
}

/// `path` is `folder`, or inside it.
fn within(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// A document at `from` is the same kind of document at `to`: its editor,
/// colours and kernel stay.
fn same_kind(from: &str, to: &str) -> bool {
    let kind = |path: &str| {
        let extension = std::path::Path::new(path)
            .extension()
            .map(|e| e.to_ascii_lowercase());
        (notebook::format_of(path), extension)
    };
    kind(from) == kind(to)
}

impl Workbench {
    fn leave_editors(&self) -> Editors {
        Editors {
            // First: it moves the results of chunks typed a moment ago.
            place: self.page.leave(self),
            kept: self.find.leave(),
            scroll: self.page_scroll.leave(),
        }
    }

    fn come_back(&self, editors: Editors) {
        self.page.come_back(editors.place);
        self.find.come_back(editors.kept);
        self.page_scroll.come_back(editors.scroll);
    }

    /// The open document's editors are about to be made again with the same
    /// text: they come back as they are.
    pub(crate) fn editors_made_again(&self) {
        self.come_back(self.leave_editors());
    }

    /// The open notebook is now `nb`, a cell of it added, changed or taken
    /// out: its editors are made again, those of the other cells as they
    /// were, the keyboard in the one that had it. Unsaved until it is saved.
    pub(crate) fn cells_changed(&self, nb: Notebook) {
        self.cells_are(nb, true, None);
    }

    /// The open notebook's file, read at `mtime_ms`, holds what it holds
    /// itself, its unsaved edits too: nothing is unsaved.
    pub(crate) fn took_up_same_cells(&self, nb: Notebook, mtime_ms: i64) {
        self.read_from_disk(&nb, mtime_ms);
        self.cells_are(nb, false, None);
    }

    /// The open notebook's file holds `nb` now, read at `mtime_ms`
    /// (`crate::on_disk`): its cells are those, each with its results, the
    /// keyboard and the page where they were. ⌘Z brings back what it was,
    /// unsaved edits too.
    pub(crate) fn took_up_cells(&self, nb: Notebook, mtime_ms: i64) {
        self.replaced_by(nb, false, |before, nb| {
            // Nothing on disk holds it now.
            before.dirty = true;
            self.read_from_disk(nb, mtime_ms);
        });
    }

    /// An earlier version of the open notebook, `nb`, is restored: the same,
    /// but unsaved, and the results of the cells not in `same`, whose code
    /// it changes, are cleared.
    pub(crate) fn restore_cells(&self, nb: Notebook, same: &HashSet<String>) {
        self.replaced_by(nb, true, |before, nb| {
            let cells = before.notebook.cells.iter().chain(&nb.cells);
            let changed = cells.map(|cell| cell.id.clone());
            let changed = changed.filter(|id| !same.contains(id)).collect();
            self.cell_runs
                .update(|runs| before.results = Results::cleared(changed, runs));
            for cell in &nb.cells {
                self.edited(&cell.id, &cell.source);
            }
        });
    }

    /// The open notebook is `nb` now, a step of undo; `then` is given what it
    /// was, first.
    fn replaced_by(&self, nb: Notebook, unsaved: bool, then: impl FnOnce(&mut Shape, &Notebook)) {
        let Some(mut before) = self.shape_now() else {
            return;
        };
        then(&mut before, &nb);
        let sources: Vec<String> = nb.cells.iter().map(|c| c.source.clone()).collect();
        before.editors = self.cells_are(nb, unsaved, Some(&before.notebook));
        self.restored(before, sources);
        self.fetch_pictures_for_notebook();
    }

    /// The cells of `nb` in place of the open notebook's, each with what its
    /// editor held. Given what the notebook `was`, a cell with other text
    /// since has only the caret, with the text around it: its undo goes with
    /// the text it had. Gives back what goes into no editor, by the order
    /// the cells had.
    fn cells_are(
        &self,
        nb: Notebook,
        unsaved: bool,
        was: Option<&Notebook>,
    ) -> HashMap<usize, EditorKept> {
        let now: HashMap<usize, usize> = self.notebook.with_untracked(|old| {
            let old = old.iter().flat_map(|old| old.cells.iter().enumerate());
            old.filter_map(|(ix, cell)| {
                let now = nb.cells.iter().position(|c| c.id == cell.id)?;
                Some((ix, now))
            })
            .collect()
        });
        let mut left = HashMap::new();
        let focused = self
            .find
            .focused_order()
            .and_then(|ix| now.get(&ix).copied());
        {
            let mut editors = self.leave_editors();
            for (ix, kept) in std::mem::take(&mut editors.kept) {
                let Some(&at) = now.get(&ix) else {
                    left.insert(ix, kept);
                    continue;
                };
                let new = &nb.cells[at].source;
                match was.map(|was| &was.cells[ix].source) {
                    Some(old) if old != new => {
                        let (old, new) = (shown(old), shown(new));
                        let place = kept.place(|at| carried(&old, &new, at));
                        editors.kept.insert(at, place);
                        left.insert(ix, kept);
                    }
                    _ => drop(editors.kept.insert(at, kept)),
                }
            }
            self.find.clear();
            self.come_back(editors);
        }
        batch(|| {
            self.notebook.set(Some(nb));
            self.dirty.set(unsaved);
            self.agents
                .editor_changes
                .update(|rev| *rev = rev.wrapping_add(1));
        });
        if let Some(ix) = focused {
            self.give_keyboard(ix);
        }
        left
    }

    /// `focus` says whether anything in the window has the keyboard.
    pub(crate) fn follow_keyboard(&self, focus: Option<Signal<bool>>) {
        self.inner.keyboard.set(focus);
    }

    /// The document's `order`th editor has the keyboard again once it is on
    /// screen, unless something else has it by then.
    pub(crate) fn give_keyboard(&self, order: usize) {
        let wb = self.clone();
        self.keyboard_back(move || {
            if let Some((api, _)) = wb.find.editor(order) {
                wb.code_editors.give(api);
            }
        });
    }

    /// `focus` gives a part of the document that was made again the
    /// keyboard, unless something else has it by then.
    pub(crate) fn keyboard_back(&self, focus: impl FnOnce() + 'static) {
        let (wb, load) = (self.clone(), self.document_load());
        self.task(async move {
            // The window hears with the next frame on screen who has the
            // keyboard now, and who no longer has it. A busy Mac draws that
            // late, so each look waits for a frame, not for a time alone.
            for _ in 0..5 {
                let at_least = timer(std::time::Duration::from_millis(20));
                next_frame().await;
                at_least.await;
                if wb.document_load() != load || untracked(|| wb.document_covered()) {
                    return;
                }
                // An editor pressed in the meantime keeps it: the window
                // hadn't heard yet, and what was typed next, or Shift+Return,
                // went to the cell before (Juanjose, 2026-12-25).
                let window = wb.inner.keyboard.get();
                let taken =
                    wb.code_editors.taken() || window.is_some_and(|focus| focus.get_untracked());
                if !taken {
                    return focus();
                }
            }
        });
    }

    /// The name of a document open from `path` (or from inside it), in any
    /// tab, that has unsaved changes.
    pub(crate) fn unsaved_within(&self, path: &str) -> Option<String> {
        let mut unsaved = self.unsaved_tabs().into_iter();
        let rel = unsaved.find(|rel| self.join(rel).is_some_and(|open| within(&open, path)))?;
        Some(crate::welcome::base_name(&rel).to_string())
    }

    /// What was at `from` in the project (a file, or a folder) is at `to`
    /// now: the tabs of the files in it go there too, each document as it
    /// was, its kernel and results too. One renamed to another kind of file
    /// opens anew as that. Where a tab of the new name (its file was gone)
    /// has unsaved text by now, both stay: this one says its file is gone.
    pub(crate) fn moved(&self, from: &str, to: &str) {
        let Some(root) = self.join("") else { return };
        let rel = |path: &str| {
            let rel = path.strip_prefix(root.trim_end_matches('/'))?;
            Some(rel.trim_start_matches('/').to_string())
        };
        let (Some(from), Some(to)) = (rel(from), rel(to)) else {
            return;
        };
        let history = self.history.file.get_untracked();
        if history.is_some_and(|(_, rel)| within(&rel, &from)) {
            self.history.close();
        }
        let stale = |rel: &String| within(rel, &to) && !within(rel, &from);
        let unsaved = self.unsaved_tabs();
        // Where the document `rel` is now, when it moved.
        let now = |rel: &String| {
            let new = within(rel, &from).then(|| format!("{to}{}", &rel[from.len()..]))?;
            (!(stale(&new) && unsaved.contains(&new))).then_some(new)
        };
        let gone: Vec<(String, String)> = self.tabs.with_untracked(|tabs| {
            let moved = tabs.iter().filter_map(|tab| Some((tab.clone(), now(tab)?)));
            moved.collect()
        });
        // A tab whose file was deleted before, now another file's name.
        let shown = self.open_file.get_untracked();
        if shown.is_some_and(|rel| stale(&rel) && !unsaved.contains(&rel)) {
            self.close_shown();
        }
        let shown = self.open_file.get_untracked();
        let shown = gone.iter().find(|(old, _)| shown.as_ref() == Some(old));
        if shown.is_some() {
            self.park_here();
        }
        // One behind another is read again when it is picked.
        let earlier = |rel: &String| stale(rel) && !unsaved.contains(rel);
        self.inner
            .parked
            .borrow_mut()
            .retain(|rel, _| !earlier(rel));
        self.documents_moved(&|path: &str| match rel(path) {
            Some(rel) if earlier(&rel) => None,
            Some(rel) => now(&rel).map_or(Some(path.to_string()), |new| self.join(&new)),
            None => Some(path.to_string()),
        });
        for (old, new) in &gone {
            let parked = self.inner.parked.borrow_mut().remove(old);
            if let Some(mut doc) = parked
                && (doc.dirty || same_kind(old, new))
                && let Some(nb) = &mut doc.notebook
                && let Some(path) = self.join(new)
            {
                nb.moved_to(&path);
                self.inner.parked.borrow_mut().insert(new.clone(), doc);
            }
        }
        batch(|| {
            self.parked_dirty.update(|dirty| {
                for (old, new) in &gone {
                    if dirty.remove(old) {
                        dirty.insert(new.clone());
                    }
                }
            });
            self.tabs.update(|tabs| {
                for (old, new) in &gone {
                    tabs.retain(|tab| tab != new);
                    if let Some(tab) = tabs.iter_mut().find(|tab| *tab == old) {
                        tab.clone_from(new);
                    }
                }
            });
        });
        if let Some((_, new)) = shown {
            self.show_tab(new.clone());
        }
    }

    /// Before the window is emptied (Disconnect, Reconnect) or its project
    /// opens again: its tabs go, but for those with unsaved changes, which
    /// nothing on disk holds. The connection dropped, or their save was
    /// refused.
    pub(super) fn keep_unsaved_tabs(&self) {
        if self.dirty.get_untracked() {
            self.park();
        }
        let mut parked = self.inner.parked.borrow_mut();
        parked.retain(|_, doc| doc.dirty);
        for doc in parked.values_mut() {
            // What waited for a kernel to start doesn't run by itself later.
            doc.waiting.clear();
            if doc.session == Session::Starting {
                doc.session = Session::None;
            }
        }
        let left: HashSet<String> = parked.keys().cloned().collect();
        drop(parked);
        self.tabs
            .update(|tabs| tabs.retain(|tab| left.contains(tab)));
        self.parked_dirty.set(left);
    }

    /// The kernels of the tabs kept as the connection went are followed
    /// again, from the last event seen of each.
    pub(super) fn follow_kept(&self, daemon: Rc<Daemon>) {
        let kernel = |doc: &Parked| match &doc.session {
            Session::Ready(id) => Some(id.clone()),
            _ => None,
        };
        let kernels: HashSet<String> = {
            let parked = self.inner.parked.borrow();
            parked.values().filter_map(kernel).collect()
        };
        if kernels.is_empty() {
            return;
        }
        let wb = self.clone();
        self.task(async move {
            let Ok(all) = daemon.call::<Vec<SessionInfo>>(Call::ListSessions).await else {
                return;
            };
            for id in kernels {
                let runs = all
                    .iter()
                    .any(|s| s.id == id && s.status == SessionStatus::Running);
                let since = wb.inner.seen.borrow().get(&id).copied();
                let followed = runs
                    && daemon
                        .call::<Subscribed>(Call::Subscribe {
                            session: id.clone(),
                            since_seq: since,
                        })
                        .await
                        .is_ok();
                if !wb.is_current_daemon(&daemon) {
                    return;
                }
                if !followed {
                    wb.kernel_went(&id);
                }
            }
        });
    }

    /// Kernel `id` no longer runs, as the document it ran for says.
    pub(super) fn kernel_went(&self, id: &str) {
        let of = |session: &Session| matches!(session, Session::Ready(s) if s == id);
        let went = || Session::Failed("The kernel stopped".into());
        if self.session.with_untracked(of) {
            self.session.set(went());
        }
        let mut parked = self.inner.parked.borrow_mut();
        for doc in parked.values_mut().filter(|doc| of(&doc.session)) {
            doc.session = went();
        }
    }

    /// Event `seq` of kernel `session` was seen, or everything before it is
    /// known already.
    pub(super) fn saw(&self, session: &str, seq: i64) {
        let mut seen = self.inner.seen.borrow_mut();
        match seen.get_mut(session) {
            Some(last) => *last = seq.max(*last),
            None => drop(seen.insert(session.to_string(), seq)),
        }
    }
}

/// Who has the keyboard after an editor was covered or made again, on a clock
/// of the test's own.
#[cfg(test)]
mod keyboard_tests {
    use std::time::{Duration, SystemTime};

    use nsh_core::prelude::*;
    use nsh_testing::Headless;

    use crate::panes::side::data::{WindowFocus, follow_window_focus};
    use crate::workbench::Workbench;

    /// An editor, and a field beside it. "Back" is a cover that goes at once:
    /// the editor lets go of the keyboard and is to have it again.
    #[component]
    fn Cells() -> impl IntoElement {
        let root = element_ref();
        follow_window_focus(root);
        let wb = Workbench::new("local".into());
        wb.follow_keyboard(use_context::<WindowFocus>().map(|focus| focus.0));
        let given = signal(0);
        let cell = crate::editor::code_editor("python", "len('TP53')", |_| {});
        let api = cell.api;
        let element = crate::editor::edit_menu::follow(&wb, cell.element, api, false);
        let back = move |lets_go: bool| {
            if lets_go && let Some(api) = api.api::<nsh_base::EditorApi>() {
                api.blur();
            }
            wb.keyboard_back(move || given.update(|n| *n += 1));
        };
        let again = back.clone();
        view()
            .size_full()
            .element_ref(&root)
            .child(view().h(px(80.0)).test_id("cell").child(element))
            .child(nsh_core::element::input().test_id("field"))
            .child(text("Back").on_press(move || back(true)).test_id("back"))
            .child(
                text("Made again")
                    .on_press(move || again(false))
                    .test_id("again"),
            )
            .child(text(move || format!("given {}", given.get())))
    }

    fn start() -> Headless {
        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Cells>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(400.0), px(300.0));
        config.clock = nsh_core::time::Clock::manual(SystemTime::UNIX_EPOCH);
        let mut app = Headless::start(config).unwrap();
        app.wait_for_within("id:again", Duration::from_secs(10))
            .unwrap();
        app
    }

    /// Far longer than it is looked for.
    fn later(app: &mut Headless) {
        app.run_for(Duration::from_secs(2)).unwrap();
    }

    #[test]
    fn the_editor_pressed_meanwhile_keeps_it() {
        let mut app = start();
        // Nothing has it: it goes back.
        app.press("id:again").unwrap();
        later(&mut app);
        assert!(app.shows("given 1"));
        // An editor took it, or a field: it stays there.
        for other in ["id:cell", "id:field"] {
            app.type_text(other, "").unwrap();
            app.press("id:again").unwrap();
            later(&mut app);
            assert!(app.shows("given 1"), "taken from {other}");
        }
    }

    /// A busy Mac draws the next frame late. Until then the window hasn't
    /// heard that the editor let go of the keyboard, and the editor itself
    /// may not have either. It was given up for lost after 0.1 seconds
    /// (2027-01-01, seen first on GitHub's Mac).
    #[test]
    fn a_late_frame_is_waited_for() {
        let given = [true, false].map(|heard| {
            let mut app = start();
            app.type_text("id:cell", "").unwrap();
            later(&mut app);
            app.pause_clock().unwrap();
            let back = app.screen().id("id:back").unwrap();
            let press = nsh_core::EventPayload::Press(Default::default());
            let engine = app.engine().control();
            engine.dispatch_event(back, nsh_core::EventKind::Press, press);
            if heard {
                app.settle();
            }
            // Time goes by, and no frame comes.
            let (said, done) = std::sync::mpsc::channel();
            let second = Duration::from_secs(1);
            let engine = app.engine().control();
            engine.advance_clock(second, move || said.send(()).unwrap());
            done.recv_timeout(10 * second).unwrap();
            app.settle();
            assert!(app.shows("given 0"));
            app.resume_clock().unwrap();
            later(&mut app);
            app.shows("given 1")
        });
        assert_eq!(given, [true, true], "the editor had heard, and not yet");
    }
}

#[cfg(test)]
mod tests {
    use super::{same_kind, within};

    #[test]
    fn a_renamed_document_stays_what_it_is_or_opens_anew() {
        assert!(same_kind("scripts/de.R", "scripts/de2.r"));
        assert!(same_kind("notes.md", "methods.md"));
        assert!(!same_kind("de.R", "de.py"));
        assert!(!same_kind("report.qmd", "report.Rmd"));
        assert!(!same_kind("sizes.txt", "sizes.csv"));
        assert!(!same_kind("Makefile", "README"));
    }

    #[test]
    fn a_folder_holds_what_is_under_it_only() {
        assert!(within("scripts/de.R", "scripts"));
        assert!(within("scripts", "scripts"));
        assert!(!within("scripts2/de.R", "scripts"));
    }
}
