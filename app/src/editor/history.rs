//! A file's history: the versions the daemon kept of it (as it was opened,
//! and at every save; `Call::FileVersions`), each compared with the file
//! now, with Copy and Restore This Version, as today's History tab
//! (`app/src/editor/history.rs`, `history/restore.rs`; files.md).
//!
//! It shows in the editor pane in place of the document, opened from
//! File → File History… or a file's right-click in the Files pane; Close
//! goes back to the document. Restoring is an edit (⌘Z takes a script's
//! back), not a save: nothing is written until the file is saved.

use std::ops::RangeInclusive;
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_daemon::line_ends::shown;
use sandhill_proto::{Call, FileText, FileVersionInfo, FileVersionReason, NotebookHistory};

use super::diff::{DiffLine, diff, every_line};
use crate::icons::icon;
use crate::look::{self, palette};
use crate::notebook::{self, Format};
use crate::workbench::Workbench;

/// Rows drawn before "Show all".
const FIRST_ROWS: usize = 4000;

/// A version compared with the file now.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparison {
    /// The version as text (a notebook's readable form).
    pub text: String,
    /// A notebook version's own JSON, which a restore needs.
    snapshot: Option<String>,
    /// The file now, as text.
    now: String,
    pub notice: Option<String>,
}

impl Comparison {
    pub fn new(
        version: String,
        now: anyhow::Result<String>,
        notebook: bool,
    ) -> anyhow::Result<Self> {
        let (text, snapshot) = if notebook {
            (
                NotebookHistory::from_version(&version)?.readable_text(),
                Some(version),
            )
        } else {
            (version, None)
        };
        let (now, mut notice) = match now {
            Ok(now) => (now, None),
            Err(err) => (
                String::new(),
                Some(format!("Could not read the current file: {err:#}")),
            ),
        };
        if notice.is_none()
            && !diff(&text, &now)
                .iter()
                .any(|line| matches!(line, DiffLine::Added(_) | DiffLine::Removed(_)))
        {
            notice = Some(
                if text == now {
                    "Same as the current file."
                } else {
                    "Only line endings differ."
                }
                .into(),
            );
        }
        Ok(Self {
            text,
            snapshot,
            now,
            notice,
        })
    }

    /// The picked lines of the version (from 1), else all of it.
    pub fn copy_text(&self, picked: Option<&RangeInclusive<usize>>) -> String {
        picked.map_or_else(
            || self.text.clone(),
            |range| {
                self.text
                    .split_inclusive('\n')
                    .skip(*range.start() - 1)
                    .take(range.end() - range.start() + 1)
                    .collect()
            },
        )
    }
}

/// What the history view shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Loaded<T> {
    Loading,
    Ready(T),
    Failed(String),
}

/// One window's file history.
#[derive(Clone)]
pub struct History {
    /// The file whose history shows (its path on the daemon's machine and
    /// in the project).
    pub file: Signal<Option<(String, String)>>,
    pub versions: Signal<Loaded<Vec<FileVersionInfo>>>,
    pub selected: Signal<Option<i64>>,
    pub comparison: Signal<Option<Loaded<Comparison>>>,
    /// Unchanged lines shown too.
    pub expanded: Signal<bool>,
    /// Every row drawn, past the first 4000.
    pub all: Signal<bool>,
    /// The version's lines picked for Copy (from 1), and where a pick began.
    pub picked: Signal<Option<RangeInclusive<usize>>>,
    anchor: Rc<std::cell::Cell<Option<usize>>>,
    /// Counts requests, so a late answer to an older one is dropped.
    generation: Rc<std::cell::Cell<u64>>,
}

impl Default for History {
    fn default() -> Self {
        History {
            file: signal(None),
            versions: signal(Loaded::Loading),
            selected: signal(None),
            comparison: signal(None),
            expanded: signal(false),
            all: signal(false),
            picked: signal(None),
            anchor: Rc::default(),
            generation: Rc::default(),
        }
    }
}

impl History {
    fn next(&self) -> u64 {
        self.generation.set(self.generation.get() + 1);
        self.generation.get()
    }

    pub fn close(&self) {
        self.next();
        self.file.set(None);
    }
}

/// The open document's text in the daemon's stored form, when `path` is
/// the open document (and not a preview of its start).
fn current_text(wb: &Workbench, path: &str) -> Option<String> {
    let nb = wb
        .notebook
        .get_untracked()
        .filter(|n| n.path == path && !n.truncated)?;
    let sources: Vec<String> = nb
        .cells
        .iter()
        .map(|c| wb.source_text(&c.id).unwrap_or_else(|| c.source.clone()))
        .collect();
    nb.history_comparison_text(&sources).ok()
}

/// Opens the history of `rel` (a file of the project).
pub fn open(wb: &Workbench, rel: &str) {
    let (Some(daemon), Some(root)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let path = format!("{}/{rel}", root.trim_end_matches('/'));
    let h = wb.history.clone();
    let generation = h.next();
    batch(|| {
        h.file.set(Some((path.clone(), rel.to_string())));
        h.versions.set(Loaded::Loading);
        h.selected.set(None);
        h.comparison.set(None);
    });
    let asked = daemon.call::<Vec<FileVersionInfo>>(Call::FileVersions { path });
    let wb2 = wb.clone();
    wb.task(async move {
        let result = asked.await;
        if h.generation.get() != generation {
            return;
        }
        match result {
            Ok(versions) => {
                let newest = versions.first().map(|v| v.id);
                h.versions.set(Loaded::Ready(versions));
                if let Some(id) = newest {
                    select(&wb2, id);
                }
            }
            Err(err) if format!("{err:#}").contains("unknown") => h.versions.set(Loaded::Failed(
                "File history needs a newer Sandhill on this server.".into(),
            )),
            Err(err) => h.versions.set(Loaded::Failed(format!(
                "Could not load file history: {err:#}"
            ))),
        }
    });
}

/// Shows version `id` compared with the file now.
pub fn select(wb: &Workbench, id: i64) {
    let h = wb.history.clone();
    let (Some(daemon), Some((path, _))) = (wb.daemon(), h.file.get_untracked()) else {
        return;
    };
    let generation = h.next();
    batch(|| {
        h.selected.set(Some(id));
        h.comparison.set(Some(Loaded::Loading));
        h.picked.set(None);
        h.expanded.set(false);
        h.all.set(false);
    });
    h.anchor.set(None);
    let is_notebook = notebook::format_of(&path) == Some(Format::Ipynb);
    let current = current_text(wb, &path);
    let asked = daemon.call::<String>(Call::FileVersion {
        path: path.to_string(),
        id,
    });
    let path = path.to_string();
    wb.task(async move {
        let result = match asked.await {
            Err(err) => Err(err),
            Ok(text) => {
                let now = match current {
                    Some(now) => Ok(now),
                    None if is_notebook => daemon
                        .call::<FileText>(Call::ReadNotebook { path })
                        .await
                        .and_then(|f| {
                            Ok(serde_json::from_str::<NotebookHistory>(&f.text)?.readable_text())
                        }),
                    None => daemon
                        .call::<FileText>(Call::ReadFile { path })
                        .await
                        .map(|f| f.text),
                };
                let job = crate::daemon::runtime()
                    .spawn_blocking(move || Comparison::new(text, now, is_notebook));
                job.await.map_err(anyhow::Error::from).and_then(|r| r)
            }
        };
        if h.generation.get() != generation {
            return;
        }
        h.comparison.set(Some(match result {
            Ok(c) => Loaded::Ready(c),
            Err(err) => Loaded::Failed(format!("Could not read this version: {err:#}")),
        }));
    });
}

/// Restore This Version: the open document becomes the version, as an edit
/// (a script's ⌘Z takes it back); a notebook keeps the outputs of the cells
/// the version left as they are. The file opens first if it isn't open.
pub fn restore(wb: &Workbench) {
    let h = wb.history.clone();
    let (Some((path, rel)), Some(Loaded::Ready(comparison))) =
        (h.file.get_untracked(), h.comparison.get_untracked())
    else {
        return;
    };
    let open_now = wb
        .notebook
        .with_untracked(|n| n.as_ref().is_some_and(|n| n.path == path));
    if !open_now {
        wb.open_file(rel);
        let wb = wb.clone();
        wb.clone().task(async move {
            // The file opens; then the restore goes on (at most 10 s).
            for _ in 0..100 {
                timer(std::time::Duration::from_millis(100)).await;
                if wb
                    .notebook
                    .with_untracked(|n| n.as_ref().is_some_and(|n| n.path == path))
                {
                    restore_into(&wb, &comparison);
                    return;
                }
            }
            wb.notice
                .problem("Could not open this history's file in the current project.");
        });
        return;
    }
    restore_into(wb, &comparison);
}

fn restore_into(wb: &Workbench, comparison: &Comparison) {
    let Some(nb) = wb.notebook.get_untracked() else {
        return;
    };
    if nb.truncated {
        wb.notice
            .problem("Could not restore this version: only a preview of this file is open.");
        return;
    }
    if nb.single_editor() {
        // One edit in the script's editor, over whatever it holds (⌘Z
        // takes it back). A document that was behind another tab has its
        // editor first, holding its text (at most 2 s).
        wb.history.close();
        let (wb, text) = (wb.clone(), comparison.text.clone());
        let Some(id) = nb.cells.first().map(|cell| cell.id.clone()) else {
            return;
        };
        wb.clone().task(async move {
            for _ in 0..40 {
                if let Some(api) = crate::on_disk::holding(&wb, 0) {
                    // The version with its own line ends, which the editor
                    // doesn't hold.
                    let shown = shown(&text).into_owned();
                    wb.edited(&id, &text);
                    if api.value() != shown {
                        api.set_value(shown);
                    }
                    return;
                }
                timer(std::time::Duration::from_millis(50)).await;
            }
            wb.notice
                .problem("Could not restore this version: the editor did not open.");
        });
        return;
    }
    let sources: Vec<String> = nb
        .cells
        .iter()
        .map(|c| wb.source_text(&c.id).unwrap_or_else(|| c.source.clone()))
        .collect();
    let version = comparison
        .snapshot
        .clone()
        .unwrap_or_else(|| comparison.text.clone());
    // What the restore replaces, for ⌘Z (today's undo of a restore).
    let before = wb.before_restore();
    let (restored, kept) = match nb.history_edit(&sources, &version) {
        Ok(r) => r,
        Err(err) => {
            wb.notice
                .problem(format!("Could not restore this version: {err:#}"));
            return;
        }
    };
    // Cells that changed lose their outputs; the others keep theirs.
    let kept_ids: std::collections::HashSet<String> = kept
        .iter()
        .filter_map(|(new, _)| restored.cells.get(*new).map(|c| c.id.clone()))
        .collect();
    wb.cell_runs
        .update(|runs| runs.retain(|id, _| kept_ids.contains(id)));
    for cell in &restored.cells {
        wb.edited(&cell.id, &cell.source);
    }
    wb.dirty.set(true);
    if let Some(before) = before {
        wb.restored(
            before,
            restored.cells.iter().map(|c| c.source.clone()).collect(),
        );
    }
    wb.history.close();
    // The cells are made again from the restored notebook.
    let target = wb.notebook;
    target.set(None);
    // The project's owner: the history list that asked has closed and the
    // notebook was emptied, both drawn again (`crate::tasks`).
    wb.task(async move {
        timer(std::time::Duration::ZERO).await;
        target.set(Some(restored));
    });
}

/// A version's date as today's list writes it: "Nov 24, 2026 14:05".
fn when(ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|t| t.format("%b %-d, %Y %H:%M").to_string())
        .unwrap_or_default()
}

/// A labelled outlined button of the controls row.
fn button(label: &str, enabled: impl Fn() -> bool + 'static) -> View {
    let p = palette();
    view()
        .flex_row()
        .items_center()
        .h(move || px(look::control_row()))
        .px(px(look::TAB_PAD))
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .opacity(move || if enabled() { 1.0_f32 } else { 0.45 })
        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
        .child(
            text(label.to_string())
                .text_size(move || px(look::small()))
                .text_color(p.text),
        )
}

/// The history view, in the editor pane in place of the document.
pub fn history_view(wb: &Workbench) -> AnyElement {
    let p = palette();
    let h = wb.history.clone();
    let file = h.file;
    let comparison = h.comparison;
    let ready = move || comparison.with(|c| matches!(c, Some(Loaded::Ready(_))));
    let (copy_h, restore_wb, close_h) = (h.clone(), wb.clone(), h.clone());
    let controls = view()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .h(px(look::control_row() + 2.0 * look::GAP_6))
        .px(px(look::PANE_PAD_X))
        .gap(px(look::GAP_8))
        .border_b(px(0.5))
        .border_b_color(p.line)
        .child(icon("history", look::icon, p.muted))
        .child(
            text(move || {
                file.with(|f| {
                    f.as_ref()
                        .map(|(_, rel)| {
                            format!("History: {}", rel.rsplit('/').next().unwrap_or(rel))
                        })
                        .unwrap_or_default()
                })
            })
            .text_size(move || px(look::small()))
            .number_of_lines(1)
            .flex_1(),
        )
        .child(
            button("Copy", ready)
                .test_id("history-copy")
                .on_press(move || {
                    if let Some(Loaded::Ready(c)) = copy_h.comparison.get_untracked() {
                        drop(set_clipboard_text(
                            c.copy_text(copy_h.picked.get_untracked().as_ref()),
                        ));
                    }
                }),
        )
        .child(
            button("Restore This Version", ready)
                .test_id("history-restore")
                .on_press(move || restore(&restore_wb)),
        )
        .child(
            look::close_button()
                .tooltip(look::tip("Close the file's history"))
                .test_id("history-close")
                .on_press(move || close_h.close()),
        );
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(controls)
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .child(version_list(wb))
                .child(comparison_view(wb)),
        )
        .into_element()
}

/// The versions, newest first: their date, then Saved or Opened and the
/// lines added and removed.
fn version_list(wb: &Workbench) -> View {
    let p = palette();
    let h = wb.history.clone();
    let (versions, selected) = (h.versions, h.selected);
    let wb = wb.clone();
    view()
        .w(relative(0.34))
        .h_full()
        .border_r(px(0.5))
        .border_r_color(p.line)
        .child(
            scroll()
                .size_full()
                .child(dynamic(move || match versions.get() {
                    Loaded::Loading => note("Loading file history…", p.muted),
                    Loaded::Failed(e) => note(&e, p.err),
                    // Why there are none, and when one will be kept
                    // (idea D).
                    Loaded::Ready(v) if v.is_empty() => note(
                        "No versions kept for this file yet. Sandhill keeps one when the file is opened and each time it is saved, for 30 days.",
                        p.muted,
                    ),
                    Loaded::Ready(v) => {
                        let mut list = view().py(px(4.0));
                        for version in v {
                            let (id, wb) = (version.id, wb.clone());
                            list = list.child(
                                view()
                                    .px(px(look::PANE_PAD_X))
                                    .py(px(4.0))
                                    .gap(px(2.0))
                                    .bg(move || {
                                        if selected.get() == Some(id) {
                                            crate::look::accent_a(0.16)
                                        } else {
                                            p.ink(0.0)
                                        }
                                    })
                                    .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
                                    .test_id(&format!("version-{id}"))
                                    .on_press(move || select(&wb, id))
                                    .child(
                                        text(when(version.time_ms))
                                            .text_size(move || px(look::small())),
                                    )
                                    .child(
                                        view()
                                            .flex_row()
                                            .gap(px(look::GAP_6))
                                            .child(
                                                text(match version.reason {
                                                    FileVersionReason::Saved => "Saved",
                                                    FileVersionReason::Opened => "Opened",
                                                })
                                                .text_size(move || px(look::small()))
                                                .text_color(p.muted),
                                            )
                                            .child(
                                                text(format!("+{}", version.added))
                                                    .text_size(move || px(look::small()))
                                                    .text_color(p.ok),
                                            )
                                            .child(
                                                text(format!("-{}", version.removed))
                                                    .text_size(move || px(look::small()))
                                                    .text_color(p.err),
                                            ),
                                    ),
                            );
                        }
                        list.into_element()
                    }
                })),
        )
}

fn note(s: &str, color: AdaptiveColor) -> AnyElement {
    view()
        .p(px(look::PANE_PAD_X))
        .child(
            text(s.to_string())
                .text_size(move || px(look::small()))
                .text_color(color),
        )
        .into_element()
}

/// The comparison: version (old) against the file now (new), line numbers
/// of both, removed lines red, added green; old lines pick for Copy.
fn comparison_view(wb: &Workbench) -> View {
    let p = palette();
    let h = wb.history.clone();
    let (comparison, expanded, all, picked) = (h.comparison, h.expanded, h.all, h.picked);
    let anchor = h.anchor.clone();
    view().flex_1().min_w(px(0.0)).h_full().child(
        scroll()
            .size_full()
            .test_id("history-diff")
            .child(dynamic(move || {
                let anchor = anchor.clone();
                let Some(loaded) = comparison.get() else {
                    return view().into_element();
                };
                let c = match loaded {
                    Loaded::Loading => return note("Loading version…", p.muted),
                    Loaded::Failed(e) => return note(&e, p.err),
                    Loaded::Ready(c) => c,
                };
                let lines = if expanded.get() {
                    every_line(&c.text, &c.now)
                } else {
                    diff(&c.text, &c.now)
                };
                let gaps = lines.iter().any(|l| matches!(l, DiffLine::Gap(_)));
                let mut out = view().pb(px(look::GAP_12));
                if let Some(n) = &c.notice {
                    out = out.child(note(n, p.muted));
                }
                if gaps {
                    out = out.child(
                        view()
                            .px(px(look::PANE_PAD_X))
                            .py(px(4.0))
                            .flex_row()
                            .child(
                                button("Show unchanged lines", || true)
                                    .test_id("history-expand")
                                    .on_press(move || expanded.set(true)),
                            ),
                    );
                }
                let (mut old, mut new) = (1usize, 1usize);
                let shown = if all.get() { usize::MAX } else { FIRST_ROWS };
                let mut rows = view()
                    .font_family(look::mono_family)
                    .text_size(move || px(look::code()));
                for line in lines.iter().take(shown) {
                    let (o, n, mark, body, bg) = match line {
                        DiffLine::Same(t) => {
                            let r = (Some(old), Some(new), " ", t.clone(), None);
                            old += 1;
                            new += 1;
                            r
                        }
                        DiffLine::Removed(t) => {
                            let r = (Some(old), None, "-", t.clone(), Some(p.err.opacity(0.12)));
                            old += 1;
                            r
                        }
                        DiffLine::Added(t) => {
                            let r = (None, Some(new), "+", t.clone(), Some(p.ok.opacity(0.12)));
                            new += 1;
                            r
                        }
                        DiffLine::Gap(k) => {
                            old += k;
                            new += k;
                            rows = rows.child(
                                view()
                                    .h(move || px(look::row()))
                                    .px(px(look::PANE_PAD_X))
                                    .justify_center()
                                    .bg(p.chunk)
                                    .child(
                                        text(if *k == 1 {
                                            "1 unchanged line".to_string()
                                        } else {
                                            format!("{k} unchanged lines")
                                        })
                                        .font_family(look::UI_FONT)
                                        .text_size(move || px(look::small()))
                                        .text_color(p.muted),
                                    ),
                            );
                            continue;
                        }
                    };
                    let number = |v: Option<usize>| {
                        text(v.map(|v| v.to_string()).unwrap_or_default())
                            .w(px(look::row() * 2.0))
                            .flex_none()
                            .text_right()
                            .text_color(p.muted)
                    };
                    let pick = o.map(|o| {
                        let anchor = anchor.clone();
                        move |e: &nsh_core::PressEvent| {
                            let from = if e.modifiers.shift {
                                anchor.get()
                            } else {
                                None
                            };
                            let range = match from {
                                Some(a) => a.min(o)..=a.max(o),
                                None => o..=o,
                            };
                            if !e.modifiers.shift {
                                anchor.set(Some(o));
                            }
                            picked.set(Some(range));
                        }
                    });
                    let is_picked = move || {
                        o.is_some_and(|o| {
                            picked.with(|r| r.as_ref().is_some_and(|r| r.contains(&o)))
                        })
                    };
                    let mut row = view()
                        .flex_row()
                        .items_center()
                        .min_h(move || px(look::row()))
                        .gap(px(look::GAP_6))
                        .px(px(4.0))
                        .bg(move || {
                            if is_picked() {
                                crate::look::accent_a(0.28)
                            } else {
                                bg.unwrap_or(p.ink(0.0))
                            }
                        })
                        .child(number(o))
                        .child(number(n))
                        .child(
                            text(mark)
                                .w(move || px(look::icon()))
                                .flex_none()
                                .text_color(p.muted),
                        )
                        .child(text(body).number_of_lines(1));
                    if let Some(pick) = pick {
                        row = row.on_press(pick);
                    }
                    rows = rows.child(row);
                }
                out = out.child(rows);
                if lines.len() > shown {
                    out = out.child(
                        view()
                            .px(px(look::PANE_PAD_X))
                            .py(px(4.0))
                            .flex_row()
                            .child(
                                button("Show all", || true)
                                    .test_id("history-all")
                                    .on_press(move || all.set(true)),
                            ),
                    );
                }
                out.into_element()
            })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_like_the_file_says_so() {
        let same = Comparison::new("a\nb\n".into(), Ok("a\nb\n".into()), false).unwrap();
        assert_eq!(same.notice.as_deref(), Some("Same as the current file."));
        let endings = Comparison::new("a\r\nb\r\n".into(), Ok("a\nb\n".into()), false).unwrap();
        assert_eq!(endings.notice.as_deref(), Some("Only line endings differ."));
        let changed = Comparison::new("a\nb\n".into(), Ok("a\nc\n".into()), false).unwrap();
        assert_eq!(changed.notice, None);
    }

    #[test]
    fn copy_takes_the_picked_lines_or_all() {
        let c = Comparison::new("one\ntwo\nthree\n".into(), Ok(String::new()), false).unwrap();
        assert_eq!(c.copy_text(None), "one\ntwo\nthree\n");
        assert_eq!(c.copy_text(Some(&(2..=3))), "two\nthree\n");
    }
}
