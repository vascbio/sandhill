//! The Files pane: the project's folders and files as a tree, a straight
//! port of `app/src/view/side.rs` and `app/src/panes/tree.rs` under the
//! pane's floating strip (rows 28 high, 8 + 16 per level, one guide line
//! per level, a chevron and folder icon, file icons and sizes, a tooltip
//! with when it changed), sorted by name, size or date modified, with the
//! name field and the right-click menu of `panes/files`.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use nsh_core::prelude::*;
use sandhill_proto::{DirEntry, EntryKind};

use crate::icons::{file_icon, folder_icon, icon, picture};
use crate::look::{self, palette};
use crate::panes::files::{self, Naming, names::NewKind};
use crate::workbench::{Folder, Session, Workbench};

/// How the files are sorted; folders always come first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortBy {
    #[default]
    Name,
    Size,
    Modified,
}

impl SortBy {
    pub const ALL: [SortBy; 3] = [SortBy::Name, SortBy::Size, SortBy::Modified];

    pub fn key(self) -> &'static str {
        match self {
            SortBy::Name => "name",
            SortBy::Size => "size",
            SortBy::Modified => "modified",
        }
    }

    pub fn from_key(key: &str) -> SortBy {
        SortBy::ALL
            .into_iter()
            .find(|s| s.key() == key)
            .unwrap_or_default()
    }

    pub fn label(self) -> &'static str {
        match self {
            SortBy::Name => "Name",
            SortBy::Size => "Size",
            SortBy::Modified => "Date modified",
        }
    }

    pub fn order(self) -> &'static str {
        match self {
            SortBy::Name => "A to Z",
            SortBy::Size => "largest first",
            SortBy::Modified => "newest first",
        }
    }
}

/// A folder's entries in the order chosen, folders first.
pub fn sorted(entries: &[DirEntry], by: SortBy) -> Vec<&DirEntry> {
    let mut list: Vec<&DirEntry> = entries.iter().collect();
    list.sort_by(|a, b| {
        let dirs = (b.kind == EntryKind::Dir).cmp(&(a.kind == EntryKind::Dir));
        let key = match by {
            SortBy::Name => Ordering::Equal,
            SortBy::Size => b.size.cmp(&a.size),
            SortBy::Modified => b.mtime_ms.cmp(&a.mtime_ms),
        };
        dirs.then(key)
            .then_with(|| crate::workbench::natural(&a.name, &b.name))
    });
    list
}

/// "4 min ago", "3 h ago", "yesterday", "12 days ago".
pub fn modified_ago(mtime_ms: i64, now_ms: i64) -> String {
    let minutes = ((now_ms - mtime_ms).max(0) as f64 / 60_000.).round() as i64;
    match minutes {
        ..1 => "just now".into(),
        1..60 => format!("{minutes} min ago"),
        60..1440 => format!("{} h ago", (minutes as f64 / 60.).round()),
        1440..2880 => "yesterday".into(),
        _ => format!("{} days ago", (minutes as f64 / 1440.).round()),
    }
}

/// A row's tooltip: its name, its size (for files, and folders when sorted
/// by size) and when it changed.
pub fn row_tip(row: &Row, sized: bool, now_ms: i64) -> String {
    let mut parts = vec![row.name.clone()];
    if sized {
        parts.push(crate::units::file_size(row.size));
    }
    parts.push(format!("modified {}", modified_ago(row.mtime_ms, now_ms)));
    parts.join(" · ")
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// One line of the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// The path in the project, with `/`.
    pub rel: String,
    pub name: String,
    pub depth: usize,
    pub dir: bool,
    pub open: bool,
    pub size: u64,
    pub mtime_ms: i64,
    /// A note in place of a folder's files: still reading, or why it
    /// couldn't be read.
    pub note: Option<String>,
    /// The name field, in place of this row or as a new item's line.
    pub field: bool,
}

/// How far in a row at `depth` starts: `n + 2` per level, as every
/// tree's (the look refresh; it was 16 at every Interface size).
fn indent(depth: usize) -> f32 {
    look::GAP_8 + look::icon_large() * depth as f32
}

/// The rows to show (tracked): open folders' contents under them, sorted
/// as chosen.
pub fn visible_rows(wb: &Workbench) -> Vec<Row> {
    let by = wb.files.sort.get();
    wb.folders.with(|folders| {
        wb.open_folders.with(|open| {
            let mut out = Vec::new();
            fn walk(
                rel: &str,
                depth: usize,
                by: SortBy,
                folders: &std::collections::HashMap<String, Folder>,
                open: &std::collections::HashSet<String>,
                out: &mut Vec<Row>,
            ) {
                let note = |text: String| Row {
                    rel: format!("{rel}/\u{0}note"),
                    name: String::new(),
                    depth,
                    dir: false,
                    open: false,
                    size: 0,
                    mtime_ms: 0,
                    note: Some(text),
                    field: false,
                };
                match folders.get(rel) {
                    None | Some(Folder::Loading) => {
                        if !rel.is_empty() {
                            out.push(note("Reading…".into()));
                        }
                    }
                    Some(Folder::Failed(err)) => {
                        if !rel.is_empty() {
                            out.push(note(err.clone()));
                        }
                    }
                    Some(Folder::Ready(entries)) => {
                        for e in sorted(entries, by) {
                            let child = join(rel, &e.name);
                            let dir = e.kind == EntryKind::Dir;
                            let is_open = dir && open.contains(&child);
                            out.push(Row {
                                rel: child.clone(),
                                name: e.name.clone(),
                                depth,
                                dir,
                                size: e.size,
                                mtime_ms: e.mtime_ms,
                                open: is_open,
                                note: None,
                                field: false,
                            });
                            if is_open {
                                walk(&child, depth + 1, by, folders, open, out);
                            }
                        }
                    }
                }
            }
            walk("", 0, by, folders, open, &mut out);
            out
        })
    })
}

/// The tree's rows with the name field where it goes: in place of the row
/// being renamed, or first in the folder a new item goes in.
fn lines(wb: &Workbench) -> Vec<Row> {
    let rows = visible_rows(wb);
    let field = |depth: usize| Row {
        rel: "\u{0}field".into(),
        name: String::new(),
        depth,
        dir: false,
        open: false,
        size: 0,
        mtime_ms: 0,
        note: None,
        field: true,
    };
    let mut out = Vec::with_capacity(rows.len() + 1);
    match wb.files.naming.get() {
        Some(Naming::New { dir, .. }) if dir.is_empty() => {
            out.push(field(0));
            out.extend(rows);
        }
        Some(Naming::New { dir, .. }) => {
            for row in rows {
                let here = row.dir && row.rel == dir;
                let depth = row.depth + 1;
                out.push(row);
                if here {
                    out.push(field(depth));
                }
            }
        }
        Some(Naming::Rename { rel, .. }) => {
            for row in rows {
                if row.rel == rel {
                    out.push(field(row.depth));
                } else {
                    out.push(row);
                }
            }
        }
        None => out.extend(rows),
    }
    out
}

/// The folders to check on disk: those read and still shown.
pub fn loaded(wb: &Workbench) -> Vec<String> {
    let open = wb.open_folders.get_untracked();
    wb.folders
        .with_untracked(|folders| loaded_dirs(folders, &open))
}

fn loaded_dirs(folders: &HashMap<String, Folder>, open: &HashSet<String>) -> Vec<String> {
    fn walk(
        rel: String,
        folders: &HashMap<String, Folder>,
        open: &HashSet<String>,
        dirs: &mut Vec<String>,
    ) {
        if let Some(folder) = folders.get(&rel) {
            if let Folder::Ready(entries) = folder
                && !open.is_empty()
            {
                for entry in entries.iter().filter(|e| e.kind == EntryKind::Dir) {
                    let child = join(&rel, &entry.name);
                    if open.contains(&child) {
                        walk(child, folders, open, dirs);
                    }
                }
            }
            dirs.push(rel);
        }
    }
    let mut dirs = Vec::new();
    walk(String::new(), folders, open, &mut dirs);
    dirs.sort();
    dirs
}

/// Whether a row of the tree is a folder, if it shows.
pub fn row_kind(wb: &Workbench, rel: &str) -> Option<bool> {
    untracked(|| visible_rows(wb))
        .into_iter()
        .find(|r| r.rel == rel && r.note.is_none())
        .map(|r| r.dir)
}

/// A click on a row: it is selected (New makes things next to it), and a
/// folder opens or closes, a file opens.
pub fn press_row(wb: &Workbench, rel: &str, dir: bool) {
    wb.files.selected.set(Some((rel.to_string(), dir)));
    if dir {
        wb.toggle_folder(rel);
    } else {
        wb.open_file(rel.to_string());
    }
}

pub fn files_pane(wb: &Workbench) -> View {
    files::watch(wb);
    let p = palette();
    let list_wb = wb.clone();
    let rows_wb = wb.clone();
    let rows = computed(move || lines(&rows_wb));
    let root = wb.folders;
    let error = wb.files.error;
    view().flex_1().relative().child(
        scroll().test_id("files-scroll").flex_1().child(
            view()
                .px(px(look::GAP_4))
                .pt(px(bar_over() + look::PANE_PAD_Y))
                .pb(px(look::PANE_PAD_Y))
                // Why the typed name can't be used, under the strip.
                .child(when(
                    move || error.with(Option::is_some),
                    move || {
                        view()
                            .mx(px(look::PANE_PAD_X - look::GAP_4))
                            .mb(px(look::GAP_4))
                            .px(px(look::GAP_8))
                            .py(px(look::GAP_4))
                            .rounded(px(look::CONTROL_RADIUS))
                            .bg(p.err.opacity(0.12))
                            .test_id("files-problem")
                            .child(
                                text(move || error.get().unwrap_or_default())
                                    .text_color(p.err)
                                    .text_size(move || px(look::small())),
                            )
                    },
                ))
                .child(
                    list(
                        move || rows.with(Vec::len),
                        move |at| {
                            let wb = list_wb.clone();
                            let item = computed(move || rows.with(|r| r.get(at.index()).cloned()));
                            let key = computed(move || {
                                item.with(|r| r.as_ref().map(|r| (r.rel.clone(), r.dir)))
                            });
                            dynamic(move || {
                                key.get()?;
                                let initial = item.get_untracked()?;
                                let row =
                                    computed(move || item.get().unwrap_or_else(|| initial.clone()));
                                Some(if row.with_untracked(|r| r.field) {
                                    name_field(&wb, row)
                                } else if row.with_untracked(|r| r.note.is_some()) {
                                    note_row(row)
                                } else {
                                    tree_row(&wb, row)
                                })
                            })
                        },
                    )
                    .keys(move || {
                        rows.with(|rs| {
                            rs.iter()
                                .map(|r| (r.rel.clone(), r.dir))
                                .collect::<Vec<_>>()
                        })
                    })
                    .viewport(ListViewport::Parent)
                    .estimated_item_size(move || px(look::row())),
                )
                .child(dynamic(move || {
                    let message = root.with(|f| match f.get("") {
                        Some(Folder::Loading) => Some("Loading…".to_string()),
                        Some(Folder::Failed(e)) => Some(e.clone()),
                        Some(Folder::Ready(e)) if e.is_empty() => {
                            Some("This folder is empty".into())
                        }
                        _ => None,
                    });
                    message.map(|m| {
                        text(m)
                            .px(px(look::GAP_8))
                            .text_size(move || px(look::small()))
                            .text_color(p.faint)
                    })
                })),
        ),
    )
}

/// One guide line per ancestor level, down from each folder above.
fn guides(mut line: View, depth: usize) -> View {
    let p = palette();
    for level in 0..depth {
        line = line.child(
            view()
                .absolute()
                .top(px(0.0))
                .bottom(px(0.0))
                .left(move || px(indent(level) + (look::icon() - 1.0) / 2.0))
                .w(px(1.0))
                .bg(p.ink(12.0)),
        );
    }
    line
}

fn line_box(depth: usize) -> View {
    guides(
        view()
            .relative()
            .flex_row()
            .items_center()
            .h(move || px(look::row()))
            .pl(move || px(indent(depth)))
            .pr(px(look::GAP_8))
            .gap(move || px(look::icon_gap()))
            .rounded(px(look::CONTROL_RADIUS))
            .overflow_hidden(),
        depth,
    )
}

/// "Reading…", or why a folder couldn't be read, in place of its files.
fn note_row(row: Memo<Row>) -> View {
    let r = row.get_untracked();
    line_box(r.depth)
        .pl({
            let depth = r.depth;
            move || px(indent(depth) + look::icon() + look::icon_gap())
        })
        .child(
            text(move || row.with(|r| r.note.clone().unwrap_or_default()))
                .flex_1()
                .number_of_lines(1)
                .text_color(palette().faint),
        )
}

/// The name field's line: the icon of what is being named, and the field.
/// Return makes it, Escape (or a click away) leaves things as they were.
fn name_field(wb: &Workbench, row: Memo<Row>) -> View {
    let p = palette();
    let depth = row.get_untracked().depth;
    let files_state = wb.files.clone();
    let naming = files_state.naming;
    let name = files_state.name;
    let shown = computed(move || {
        let dir = match naming.get() {
            Some(Naming::New { kind, .. }) => kind == NewKind::Folder,
            Some(Naming::Rename { dir, .. }) => dir,
            None => false,
        };
        let typed = name.get();
        if dir {
            folder_icon(&typed)
        } else {
            file_icon(if typed.is_empty() { "file" } else { &typed })
        }
    });
    let (submit, escape, blur) = (wb.clone(), wb.clone(), wb.clone());
    let errors = files_state.error;
    // A click away leaves things as they were, once the field has had the
    // keyboard.
    let focused = signal(false);
    line_box(depth)
        .pl(move || px(indent(depth) + look::icon() + look::icon_gap()))
        .child(dynamic(move || picture(&shown.get(), look::icon)))
        .child(
            nsh_core::element::input()
                .element_ref(&files_state.name_field)
                .test_id("name-field")
                .value(move || name.get())
                .on_change(move |t: &str| {
                    name.set(t.to_string());
                    if errors.with_untracked(Option::is_some) {
                        errors.set(None);
                    }
                })
                // Return keeps the keyboard here, so a name that can't be
                // used can be typed again.
                .submit_behavior(nsh_core::SubmitBehavior::Submit)
                .on_submit(move |_: &str| files::commit_name(&submit))
                .on_key_press(move |key: &str| {
                    if key == "Escape" {
                        files::cancel_name(&escape);
                    }
                })
                .on_focus(move || focused.set(true))
                .on_blur(move || {
                    if focused.get_untracked() && blur.files.naming.with_untracked(Option::is_some)
                    {
                        files::cancel_name(&blur);
                    }
                })
                .auto_correct(false)
                .auto_capitalize(nsh_core::AutoCapitalize::None)
                .flex_1()
                .min_w(px(0.0))
                .h(move || px(look::control_row()))
                .px(px(look::GAP_4))
                .rounded(px(look::CONTROL_RADIUS))
                .border(px(look::HAIRLINE))
                .border_color(p.control_edge)
                // The one focus ring shows it is being typed in (it had
                // an accent edge of its own; Juanjose, 2026-12-08, Q961).
                .focus_visible(look::focus_ring)
                .bg(p.bg)
                .text_size(move || px(look::small()))
                .text_color(p.text),
        )
}

/// "Delete name?" in the row, with Cancel before the red Delete (a
/// server's file, which can't be put back).
fn delete_ask(wb: &Workbench, r: &Row) -> View {
    use crate::welcome::widgets::{Kind, Size, button};
    let p = palette();
    let (no, yes, escape) = (wb.clone(), wb.clone(), wb.clone());
    // Escape is Cancel; the light neutral tint (the shared rules; it was
    // the error colour's).
    look::on_escape(move || files::answer_delete(&escape, false));
    line_box(r.depth)
        .pl({
            let depth = r.depth;
            move || px(indent(depth) + look::icon() + look::icon_gap())
        })
        .bg(p.ink(look::ROW_HOVER))
        .test_id("files-delete-ask")
        .child(
            text(format!("Delete {}? It can't be put back.", r.name))
                .flex_1()
                .min_w(px(0.0))
                .number_of_lines(1)
                .text_size(move || px(look::small())),
        )
        .child(
            button("Cancel", None, Kind::Plain, Size::Row)
                .test_id("files-delete-cancel")
                .on_press(move || files::answer_delete(&no, false)),
        )
        .child(
            button("Delete", None, Kind::Danger, Size::Row)
                .test_id("files-delete-confirm")
                .on_press(move || files::answer_delete(&yes, true)),
        )
}

fn tree_row(wb: &Workbench, row: Memo<Row>) -> View {
    let r = row.get_untracked();
    let asking = wb.files.asking_delete;
    let rel = r.rel.clone();
    let wb = wb.clone();
    view().child(dynamic(move || {
        if asking.with(|a| a.as_deref() == Some(rel.as_str())) {
            delete_ask(&wb, &row.get_untracked())
        } else {
            plain_row(&wb, row)
        }
    }))
}

fn plain_row(wb: &Workbench, row: Memo<Row>) -> View {
    let p = palette();
    let r = row.get_untracked();
    let (press, menu) = (wb.clone(), wb.clone());
    let selected = wb.files.selected;
    let sort = wb.files.sort;
    let rel = r.rel.clone();
    let is_selected = computed(move || selected.with(|s| s.as_ref().map(|s| &s.0) == Some(&rel)));
    let tip = move || {
        let by_size = sort.get() == SortBy::Size;
        row.with(|r| row_tip(r, !r.dir || by_size, crate::workbench::now_ms()))
    };
    let line = line_box(r.depth)
        .test_id(&format!("file-{}", r.rel))
        .tooltip(dynamic(move || look::tip(&tip())))
        .on_press(move || {
            let r = row.get_untracked();
            press.files.close_menus();
            press_row(&press, &r.rel, r.dir);
        })
        .on_context_menu(move |e: &nsh_core::ContextMenuEvent| {
            let r = row.get_untracked();
            files::open_menu(&menu, r.rel.clone(), r.dir, e.page_position);
        });
    let name = text(r.name.clone())
        .flex_1()
        .min_w(px(0.0))
        .number_of_lines(1)
        .text_overflow(nsh_core::EllipsizeMode::Tail);
    if r.dir {
        return line
            .bg(move || {
                if is_selected.get() {
                    p.ink(9.0)
                } else {
                    clear()
                }
            })
            .hover(move |s| s.bg(p.ink(7.0)))
            // The chevron, small and muted, in a slot as wide as an icon,
            // so names line up whether a row opens or not.
            .child(dynamic(move || {
                let open = row.with(|r| r.open);
                view()
                    .w(move || px(look::icon()))
                    .flex_none()
                    .items_center()
                    .child(icon(
                        if open {
                            "chevron.down"
                        } else {
                            "chevron.right"
                        },
                        look::icon_small,
                        p.muted,
                    ))
            }))
            .child(picture(&folder_icon(&r.name), look::icon))
            .child(name)
            .child(when(
                move || sort.get() == SortBy::Size,
                move || size_text(row.with(|r| r.size)),
            ));
    }
    let open_file = wb.open_file;
    let rel = r.rel.clone();
    let is_open = computed(move || open_file.with(|f| f.as_deref() == Some(rel.as_str())));
    // Open in a tab, shown or not (today's `tabs.contains`).
    let (tabs, parked_dirty) = (wb.tabs, wb.parked_dirty);
    let tab_rel = r.rel.clone();
    let in_tab = computed(move || tabs.with(|t| t.contains(&tab_rel)));
    let dirty_rel = r.rel.clone();
    let parked_unsaved = computed(move || parked_dirty.with(|d| d.contains(&dirty_rel)));
    let openable = !crate::notebook::is_binary(&r.rel);
    let dirty = wb.dirty;
    let session = wb.session;
    // Only a `.bed` file's icon depends on what is beside it (PLINK's
    // `.bim` and `.fam`); every other row's is its name's, made once.
    let rel = r.rel.clone();
    let file_picture: Memo<String> = if rel.to_ascii_lowercase().ends_with(".bed") {
        let rows_now = wb.clone();
        computed(move || {
            let rows = visible_rows(&rows_now);
            file_icon_beside(&rel, |path| rows.iter().any(|r| r.rel == path))
        })
    } else {
        let icon = file_icon(&rel);
        computed(move || icon.clone())
    };
    line.pl({
        let depth = r.depth;
        move || px(indent(depth) + look::icon() + look::icon_gap())
    })
    .text_color(if openable { p.text } else { p.muted })
    .bg(move || {
        if is_open.get() {
            p.accent_a(0.2)
        } else if is_selected.get() {
            p.ink(9.0)
        } else {
            clear()
        }
    })
    .hover(move |s| {
        if is_open.get_untracked() {
            s
        } else {
            s.bg(p.ink(7.0))
        }
    })
    .child(dynamic(move || picture(&file_picture.get(), look::icon)))
    .child(
        view()
            .flex_row()
            .items_center()
            .flex_1()
            .min_w(px(0.0))
            .gap(px(look::GAP_4))
            .child(
                text(r.name.clone())
                    .min_w(px(0.0))
                    .flex_shrink(1.0)
                    .number_of_lines(1)
                    .text_overflow(nsh_core::EllipsizeMode::Tail),
            )
            // Unsaved changes: a small dot after the name.
            .child(when(
                move || (is_open.get() && dirty.get()) || parked_unsaved.get(),
                move || view().size(px(4.0)).rounded_full().bg(p.muted),
            )),
    )
    // Read from the row, so a save or a refresh shows the new size.
    .child(
        text(move || crate::units::file_size(row.with(|r| r.size)))
            .tabular_nums()
            .flex_none()
            .text_size(move || px(look::caption()))
            .text_color(p.faint),
    )
    // Open in a tab: a hollow ring, or the shown one's kernel dot
    // (green once it runs).
    .child(when(
        move || in_tab.get(),
        move || {
            dynamic(move || {
                match if is_open.get() {
                    session.get()
                } else {
                    Session::None
                } {
                    Session::None => view()
                        .size(px(7.0))
                        .flex_none()
                        .rounded_full()
                        .border_1()
                        .border_color(p.faint),
                    Session::Starting => look::motion::running_dot(look::BUSY_DOT),
                    Session::Ready(_) => look::dot(p.ok).flex_none(),
                    Session::Failed(_) => look::dot(p.err).flex_none(),
                }
            })
        },
    ))
}

fn size_text(bytes: u64) -> Text {
    text(crate::units::file_size(bytes))
        .tabular_nums()
        .flex_none()
        .text_size(move || px(look::small()))
        .text_color(palette().faint)
}

fn clear() -> AdaptiveColor {
    AdaptiveColor::new(transparent_black(), transparent_black())
}

/// A file's icon, by its name and what is beside it: a `.bed` with a
/// `.bim` or `.fam` beside it is PLINK genotypes (`look::file_icon_beside`).
fn file_icon_beside(path: &str, beside: impl Fn(&str) -> bool) -> String {
    let stem = path
        .get(path.len().saturating_sub(4)..)
        .filter(|end| end.eq_ignore_ascii_case(".bed"))
        .map(|_| &path[..path.len() - 4]);
    if let Some(stem) = stem
        && [".bim", ".fam"]
            .iter()
            .any(|ext| beside(&format!("{stem}{ext}")))
    {
        return file_icon("genotypes.bim");
    }
    file_icon(path)
}

/// What floats over this pane: its column's icon tabs (and the row naming
/// it, when it has tools).
fn bar_over() -> f32 {
    crate::panes::bar_over(crate::panes::Tab::Left(crate::layout::LeftTab::Files))
}

#[cfg(test)]
mod tests {
    use super::{Folder, SortBy, join, loaded_dirs, modified_ago, sorted};
    use proptest::prelude::*;
    use sandhill_proto::{DirEntry, EntryKind};

    fn entry(name: &str, dir: bool, size: u64, mtime_ms: i64) -> DirEntry {
        DirEntry {
            name: name.into(),
            kind: if dir { EntryKind::Dir } else { EntryKind::File },
            size,
            mtime_ms,
            git: false,
            sandhill: false,
        }
    }

    #[test]
    fn sorts_folders_first_then_as_chosen() {
        let list = [
            entry("b.txt", false, 10, 3),
            entry("a.txt", false, 30, 1),
            entry("z", true, 5, 2),
        ];
        let names = |by| {
            sorted(&list, by)
                .into_iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(SortBy::Name), ["z", "a.txt", "b.txt"]);
        assert_eq!(names(SortBy::Size), ["z", "a.txt", "b.txt"]);
        assert_eq!(names(SortBy::Modified), ["z", "b.txt", "a.txt"]);
        assert_eq!(SortBy::from_key("size"), SortBy::Size);
        assert_eq!(SortBy::from_key("other"), SortBy::Name);
    }

    #[test]
    fn says_when_a_file_changed() {
        let now = 10 * 86_400_000;
        assert_eq!(modified_ago(now, now), "just now");
        assert_eq!(modified_ago(now - 4 * 60_000, now), "4 min ago");
        assert_eq!(modified_ago(now - 3 * 3_600_000, now), "3 h ago");
        assert_eq!(modified_ago(now - 30 * 3_600_000, now), "yesterday");
        assert_eq!(modified_ago(now - 5 * 86_400_000, now), "5 days ago");
    }

    proptest! {
        #[test]
        fn only_reachable_open_folders_are_checked(
            levels in prop::collection::vec(("[a-z é0-9]{1,10}", any::<bool>(), any::<bool>()), 1..12),
        ) {
            let mut folders = std::collections::HashMap::new();
            let mut open = std::collections::HashSet::new();
            let mut expected = vec![String::new()];
            let mut parent = String::new();
            let mut reachable = true;
            for (name, present, expanded) in levels {
                let child = join(&parent, &name);
                let sibling = format!("{name}-other");
                let mut entries = vec![entry(&sibling, true, 0, 0)];
                if present {
                    entries.push(entry(&name, true, 0, 0));
                }
                // Closed siblings and missing folders can still have a cache.
                folders.insert(join(&parent, &sibling), Folder::Ready(Vec::new()));
                folders.insert(parent, Folder::Ready(entries));
                if expanded {
                    open.insert(child.clone());
                }
                reachable &= present && expanded;
                if reachable {
                    expected.push(child.clone());
                }
                parent = child;
            }
            folders.insert(parent, Folder::Ready(Vec::new()));
            prop_assert_eq!(loaded_dirs(&folders, &open), expected);
        }
    }
}
