//! What the Files pane does besides opening files, as today's
//! `app/src/panes/tree_actions.rs`, `app/src/view/side.rs` (`files_tools`),
//! `app/src/shell/archive_tasks.rs` and `app/src/shell/download.rs` have
//! it: New items (from the + menu, the right-click menu, File → New File…
//! ⌘N and New Folder… ⌥⌘N), naming them in a field in the tree, the sort
//! menu, Refresh, and the right-click menu with Open, Open with Default App
//! (Download and Open for a server's file), Run as job, New in…, Rename,
//! Duplicate, Compress and Extract, Reveal in Finder (Download for a
//! server's file), Copy path and Move to Trash (Delete… on a server, asked
//! in the row).

pub mod archive;
pub mod download;
pub mod menus;
pub mod names;
mod updates;

pub(crate) use updates::watch;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{Call, Deleted, DirEntry, FileWritten};

use crate::tree::{SortBy, join};
use crate::workbench::Workbench;
use names::{
    NewKind, base_name, copy_name, join_path, name_problem, new_notebook, parent_of, template,
    within,
};

/// What the name field in the tree is for.
#[derive(Clone, Debug, PartialEq)]
pub enum Naming {
    /// A new item in a folder ("" is the project's).
    New { dir: String, kind: NewKind },
    /// Renaming a file or folder.
    Rename { rel: String, dir: bool },
}

/// The right-click menu: on a file or folder, at a point of the window.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeMenu {
    pub rel: String,
    pub dir: bool,
    pub at: Point<Points>,
}

/// The Files pane's state, kept in the project's workbench.
#[derive(Clone)]
pub struct Files {
    /// The file or folder clicked last, which New makes things next to.
    pub selected: Signal<Option<(String, bool)>>,
    pub naming: Signal<Option<Naming>>,
    /// What the name field holds.
    pub name: Signal<String>,
    pub name_field: ElementRef,
    /// Why the name typed can't be used.
    pub error: Signal<Option<String>>,
    pub menu: Signal<Option<TreeMenu>>,
    /// The + menu over the files.
    pub new_menu: Signal<bool>,
    /// The sort menu over the files.
    pub sort_menu: Signal<bool>,
    pub sort: Signal<SortBy>,
    /// A server's file or folder whose deletion is being asked in its row.
    pub asking_delete: Signal<Option<String>>,
    /// The strip's sort and + buttons, which their menus open under.
    pub sort_button: ElementRef,
    pub new_button: ElementRef,
    pub(crate) reads: Rc<FolderReads>,
}

/// The most recent request for each folder. A late reply must not replace
/// the listing for another project or the result of a newer request.
#[derive(Default)]
pub(crate) struct FolderReads {
    serial: Cell<u64>,
    pending: RefCell<HashMap<String, u64>>,
}

impl FolderReads {
    pub(crate) fn begin(&self, rel: &str) -> u64 {
        let serial = self.serial.get() + 1;
        self.serial.set(serial);
        self.pending.borrow_mut().insert(rel.to_owned(), serial);
        serial
    }

    pub(crate) fn finish(&self, rel: &str, serial: u64) -> bool {
        let mut pending = self.pending.borrow_mut();
        if pending.get(rel) != Some(&serial) {
            return false;
        }
        pending.remove(rel);
        true
    }
}

impl Files {
    pub fn new() -> Self {
        Self {
            selected: signal(None),
            naming: signal(None),
            name: signal(String::new()),
            name_field: element_ref(),
            error: signal(None),
            menu: signal(None),
            new_menu: signal(false),
            sort_menu: signal(false),
            sort: signal(SortBy::from_key(&crate::settings::general().tree_sort)),
            asking_delete: signal(None),
            sort_button: element_ref(),
            new_button: element_ref(),
            reads: Rc::default(),
        }
    }

    /// Closes every menu of the pane.
    pub fn close_menus(&self) {
        batch(|| {
            self.menu.set(None);
            self.new_menu.set(false);
            self.sort_menu.set(false);
        });
    }

    /// A new project: nothing selected, named or asked.
    pub fn reset(&self) {
        self.reads.pending.borrow_mut().clear();
        batch(|| {
            self.close_menus();
            self.selected.set(None);
            self.naming.set(None);
            self.error.set(None);
            self.asking_delete.set(None);
        });
    }
}

impl Default for Files {
    fn default() -> Self {
        Self::new()
    }
}

/// The Files tab's sort, new and refresh buttons, in its pane's strip.
pub fn tools(wb: &Workbench) -> View {
    // General's Files sort, or another project's sort menu: every open
    // project follows at once (window.md, 2026-11-15).
    let follow = wb.clone();
    effect(move || {
        let _ = crate::settings::changed();
        let by = SortBy::from_key(&crate::settings::general().tree_sort);
        if untracked(|| follow.files.sort.get()) != by {
            set_sort(&follow, by);
        }
    });
    menus::tools(wb)
}

// ---- What the actions do ------------------------------------------------

/// Reads again every folder read so far and still shown.
pub fn refresh(wb: &Workbench) {
    for dir in crate::tree::loaded(wb) {
        wb.read_folder(dir);
    }
}

/// Sorts the tree by `by`, remembered for every project; folder sizes are
/// only worked out when sorting by size.
pub fn set_sort(wb: &Workbench, by: SortBy) {
    wb.files.sort_menu.set(false);
    let was = wb.files.sort.get_untracked();
    if was == by {
        return;
    }
    crate::settings::save_tree_sort(by.key());
    wb.files.sort.set(by);
    if by == SortBy::Size || was == SortBy::Size {
        refresh(wb);
    }
}

/// Where New makes things: the selected folder, the selected file's folder,
/// or the project's.
pub fn target_dir(wb: &Workbench) -> String {
    match wb.files.selected.get_untracked() {
        Some((rel, true)) => rel,
        Some((rel, false)) => match rel.rsplit_once('/') {
            Some((dir, _)) => dir.to_string(),
            None => String::new(),
        },
        None => String::new(),
    }
}

/// Opens a folder and every folder above it in the tree.
pub fn open_to(wb: &Workbench, dir: &str) {
    let mut at = String::new();
    for part in dir.split('/').filter(|p| !p.is_empty()) {
        at = join(&at, part);
        if !wb.open_folders.with_untracked(|o| o.contains(&at)) {
            wb.toggle_folder(&at);
        }
    }
}

/// Puts the keyboard in the name field with `range` selected, once it is
/// drawn.
fn focus_name(wb: &Workbench, range: (u32, u32)) {
    let field = wb.files.name_field;
    request_animation_frame(move |_| {
        field.focus();
        field.set_selection(range.0, range.1);
    });
}

/// The part of a name before its extension, ready to type over (all of it
/// for a folder or a name without one).
fn stem_range(name: &str, whole: bool) -> (u32, u32) {
    let end = match name.rfind('.') {
        Some(dot) if dot > 0 && !whole => dot,
        _ => name.len(),
    };
    (0, name[..end].encode_utf16().count() as u32)
}

/// Starts naming a new item, in the selected folder unless one is given.
pub fn start_new(wb: &Workbench, kind: NewKind, dir: Option<String>) {
    if wb.project.with_untracked(Option::is_none) {
        return;
    }
    let dir = dir.unwrap_or_else(|| target_dir(wb));
    wb.layout.pick(crate::layout::LeftTab::Files);
    open_to(wb, &dir);
    let start = kind.start_name();
    batch(|| {
        wb.files.close_menus();
        wb.files.error.set(None);
        wb.files.name.set(start.to_string());
        wb.files.naming.set(Some(Naming::New { dir, kind }));
    });
    focus_name(wb, stem_range(start, false));
}

/// Starts renaming a file or folder in its row.
pub fn start_rename(wb: &Workbench, rel: String, dir: bool) {
    let name = base_name(&rel).to_string();
    batch(|| {
        wb.files.close_menus();
        wb.files.error.set(None);
        wb.files.selected.set(Some((rel.clone(), dir)));
        wb.files.name.set(name.clone());
        wb.files.naming.set(Some(Naming::Rename { rel, dir }));
    });
    focus_name(wb, stem_range(&name, dir));
}

/// Leaves the name field as things were (Escape, or a click away).
pub fn cancel_name(wb: &Workbench) {
    batch(|| {
        wb.files.naming.set(None);
        wb.files.error.set(None);
    });
}

/// "x already exists in y" for a name that is taken, else the error.
fn problem(err: &anyhow::Error, name: &str, dir: &str) -> String {
    let text = format!("{err:#}");
    if text.contains("exists:") || text.contains("already exists") {
        let place = if dir.is_empty() {
            "this folder".to_string()
        } else {
            base_name(dir).to_string()
        };
        format!("“{name}” already exists in {place}")
    } else {
        text
    }
}

/// The text a new file starts with: an empty notebook for the kernel of
/// the open notebook's language (else the first kernel), a template for
/// the first kernel's language otherwise.
fn new_text(wb: &Workbench, name: &str) -> String {
    let kernels = wb.kernels.get_untracked();
    if name.to_ascii_lowercase().ends_with(".ipynb") {
        let language = wb
            .notebook
            .with_untracked(|n| n.as_ref().and_then(|n| n.language.clone()))
            .unwrap_or_else(|| "python".into());
        let spec = kernels
            .iter()
            .find(|k| k.language.eq_ignore_ascii_case(&language))
            .or_else(|| kernels.first());
        return new_notebook(spec);
    }
    template(
        base_name(name),
        kernels.first().map(|spec| spec.language.as_str()),
    )
}

/// Makes or renames what the field names; a problem keeps it open.
pub fn commit_name(wb: &Workbench) {
    let (Some(naming), Some(daemon), Some(project)) = (
        wb.files.naming.get_untracked(),
        wb.daemon(),
        wb.project_path(),
    ) else {
        return;
    };
    let value = wb.files.name.get_untracked().trim().to_string();
    match naming {
        Naming::New { dir, kind } => {
            if let Some(bad) = name_problem(&value, true) {
                wb.files.error.set(Some(bad.into()));
                return;
            }
            let rel = join(&dir, &value);
            let path = join_path(&project, &rel);
            let call = if kind == NewKind::Folder {
                Call::MakeDir { path }
            } else {
                Call::WriteFile {
                    path,
                    text: new_text(wb, &value),
                    expected_mtime_ms: None,
                    base64: false,
                    create: true,
                }
            };
            let written = daemon.call::<FileWritten>(call);
            let wb = wb.clone();
            wb.clone().task(async move {
                match written.await {
                    Ok(_) => {
                        let folder = kind == NewKind::Folder;
                        let parent = match rel.rsplit_once('/') {
                            Some((dir, _)) => dir.to_string(),
                            None => String::new(),
                        };
                        batch(|| {
                            wb.files.naming.set(None);
                            wb.files.error.set(None);
                            wb.files.selected.set(Some((rel.clone(), folder)));
                        });
                        open_to(&wb, if folder { &rel } else { &parent });
                        refresh(&wb);
                        if !folder && crate::notebook::format_of(&rel).is_some() {
                            wb.open_file(rel);
                        }
                    }
                    Err(err) => wb.files.error.set(Some(problem(&err, &value, &dir))),
                }
            });
        }
        Naming::Rename { rel, dir } => {
            if value.is_empty() || value == base_name(&rel) {
                wb.files.naming.set(None);
                return;
            }
            if let Some(bad) = name_problem(&value, false) {
                wb.files.error.set(Some(bad.into()));
                return;
            }
            let from = join_path(&project, &rel);
            let to = join_path(&parent_of(&from), &value);
            // Also a tab of that name whose file was deleted.
            let unsaved = wb.unsaved_within(&from).or_else(|| wb.unsaved_within(&to));
            if let Some(name) = unsaved {
                wb.files.error.set(Some(save_first(&name)));
                return;
            }
            // After what its page told the daemon of its results.
            let moved = daemon.call_in_order::<FileWritten>(Call::MovePath {
                from: from.clone(),
                to: to.clone(),
            });
            let wb = wb.clone();
            wb.clone().task(async move {
                let moved = moved.await;
                crate::checks::hold_rename().await;
                match moved {
                    Ok(written) => {
                        // Its open files go with it, as they are.
                        wb.moved(&from, &to);
                        if let Some(earlier) = &written.earlier {
                            wb.notice.notice(earlier_results(&value, earlier));
                        }
                        let new_rel = to[project.len()..].trim_start_matches('/').to_string();
                        let old = rel.clone();
                        batch(|| {
                            wb.files.naming.set(None);
                            wb.files.error.set(None);
                            wb.files.selected.set(Some((new_rel.clone(), dir)));
                            // Open folders move with it.
                            wb.open_folders.update(|open| {
                                *open = open
                                    .drain()
                                    .map(|p| {
                                        if within(&p, &old) {
                                            format!("{new_rel}{}", &p[old.len()..])
                                        } else {
                                            p
                                        }
                                    })
                                    .collect();
                            });
                            wb.folders.update(|f| f.retain(|k, _| !within(k, &old)));
                        });
                        refresh(&wb);
                        for p in wb.open_folders.get_untracked() {
                            wb.read_folder(p);
                        }
                    }
                    Err(err) => {
                        wb.files
                            .error
                            .set(Some(problem(&err, &value, &parent_of(&rel))));
                    }
                }
            });
        }
    }
}

/// Said when an earlier file `name` had left its results folder, which is at
/// `kept` now.
fn earlier_results(name: &str, kept: &str) -> String {
    let kept = base_name(kept);
    format!("An earlier {name} had left its results here. They are kept apart, in {kept}")
}

/// Why the file `name`, open in a tab, isn't renamed or deleted, nor the
/// folder it is in.
fn save_first(name: &str) -> String {
    format!("{name} has unsaved changes: save or close it first")
}

/// Duplicate: a copy beside it, "name copy" (then "name copy 2"…).
pub fn duplicate(wb: &Workbench, rel: String, dir: bool) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let from = join_path(&project, &rel);
    let parent = parent_of(&from);
    let listed = daemon.call::<Vec<DirEntry>>(Call::ListDir {
        path: parent.clone(),
        sizes: false,
        marks: false,
    });
    let wb = wb.clone();
    wb.clone().task(async move {
        let done = async {
            let taken: HashSet<String> = listed.await?.into_iter().map(|e| e.name).collect();
            let to = join_path(&parent, &copy_name(base_name(&from), dir, &taken));
            daemon
                .call::<FileWritten>(Call::CopyPath {
                    from: from.clone(),
                    to: to.clone(),
                })
                .await?;
            anyhow::Ok(to)
        }
        .await;
        match done {
            Ok(to) => {
                let rel = to[project.len()..].trim_start_matches('/').to_string();
                wb.files.selected.set(Some((rel, dir)));
                refresh(&wb);
            }
            Err(err) => wb
                .notice
                .problem(format!("Could not duplicate {}: {err:#}", base_name(&from))),
        }
    });
}

/// Moves it to the Trash on this Mac; on a server, asks in its row first,
/// as nothing there can be put back.
pub fn remove(wb: &Workbench, rel: String) {
    wb.files.close_menus();
    if wb.host == sandhill_link::LOCAL {
        delete_path(wb, rel, false);
    } else {
        wb.files.asking_delete.set(Some(rel));
    }
}

/// The row's answer to "Delete name?".
pub fn answer_delete(wb: &Workbench, delete: bool) {
    let Some(rel) = wb.files.asking_delete.get_untracked() else {
        return;
    };
    wb.files.asking_delete.set(None);
    if delete {
        delete_path(wb, rel, true);
    }
}

fn delete_path(wb: &Workbench, rel: String, remote: bool) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let path = join_path(&project, &rel);
    if let Some(name) = wb.unsaved_within(&path) {
        wb.notice.problem(save_first(&name));
        return;
    }
    let deleted = daemon.call::<Deleted>(Call::DeletePath {
        path: path.clone(),
        trash: !remote,
    });
    let wb = wb.clone();
    wb.clone().task(async move {
        match deleted.await {
            Ok(_) => {
                if wb
                    .files
                    .selected
                    .with_untracked(|s| s.as_ref().is_some_and(|(s, _)| within(s, &rel)))
                {
                    wb.files.selected.set(None);
                }
                wb.open_folders.update(|o| o.retain(|p| !within(p, &rel)));
                refresh(&wb);
                let shown = wb.open_file.get_untracked();
                if shown.is_some_and(|open| within(&open, &rel)) {
                    wb.close_file();
                }
                if wb
                    .history
                    .file
                    .with_untracked(|h| h.as_ref().is_some_and(|(_, file)| within(file, &rel)))
                {
                    wb.history.close();
                }
            }
            Err(err) => {
                let verb = if remote {
                    "delete"
                } else {
                    "move to the Trash"
                };
                wb.notice
                    .problem(format!("Could not {verb} {}: {err:#}", base_name(&path)));
            }
        }
    });
}

/// Shows it in Finder.
pub fn reveal(wb: &Workbench, path: String) {
    let wb2 = wb.clone();
    wb.task(async move {
        if let Err(err) = reveal_path(std::path::PathBuf::from(&path)).await {
            wb2.notice
                .problem(format!("Could not show it in Finder: {err}"));
        }
    });
}

/// What [`open_external`] is called, in a file's menu and wherever else it is
/// offered.
pub fn external_label(wb: &Workbench) -> &'static str {
    if wb.host == sandhill_link::LOCAL {
        "Open with Default App"
    } else {
        "Download to This Mac and Open"
    }
}

/// Opens a file with its default app: on a server, a copy downloaded to
/// this Mac first.
pub fn open_external(wb: &Workbench, path: String) {
    if wb.host == sandhill_link::LOCAL {
        wb.open_external(path);
    } else {
        download::download(wb, path, true);
    }
}

/// Selects a row (New makes things next to it) and opens its menu where
/// the pointer is.
pub fn open_menu(wb: &Workbench, rel: String, dir: bool, at: Point<Points>) {
    batch(|| {
        wb.files.new_menu.set(false);
        wb.files.sort_menu.set(false);
        wb.files.selected.set(Some((rel.clone(), dir)));
        wb.files.menu.set(Some(TreeMenu { rel, dir, at }));
    });
}

// ---- The check aid's commands -------------------------------------------

/// The check aid's commands for the Files pane (`src/checks.rs`):
///
/// - `files-select REL`: click a row (selects it; opens a folder);
/// - `files-menu REL`: right-click a row (its menu, at the row);
/// - `files-new KIND [DIR]`: New (file, folder, quarto, r, python,
///   notebook), in DIR (`.` for the project) or the selected folder;
/// - `files-name TEXT`: type into the name field (replacing it);
///   `files-commit`: Return in it; `files-cancel`: Escape;
/// - `files-rename REL`, `files-duplicate REL`, `files-delete REL`,
///   `files-delete-answer yes|no` (a server's row question);
///   `files-ask-delete REL`: that row question, as a server's file asks it
///   (for pictures on this Mac);
/// - `files-compress REL zip|gzip|bgzip`, `files-extract REL`,
///   `files-archive-cancel`;
/// - `files-sort name|size|modified`, `files-sort-menu`, `files-new-menu`,
///   `files-refresh`, `files-copy-path REL`;
/// - `files-rows`: log the tree's rows.
pub(crate) fn checks(
    wb: &Workbench,
    command: &str,
    arg: &str,
) -> Option<Result<Option<String>, String>> {
    let is_dir = |rel: &str| {
        crate::tree::row_kind(wb, rel).ok_or_else(|| format!("no row {rel:?} in the tree"))
    };
    let run = || -> Result<Option<String>, String> {
        match command {
            "files-select" => {
                let dir = is_dir(arg)?;
                crate::tree::press_row(wb, arg, dir);
            }
            "files-menu" => {
                let dir = is_dir(arg)?;
                open_menu(wb, arg.to_string(), dir, point(px(120.0), px(300.0)));
            }
            "files-new" => {
                let mut parts = arg.split_whitespace();
                let kind = match parts.next().unwrap_or("file") {
                    "folder" => NewKind::Folder,
                    "quarto" => NewKind::Quarto,
                    "r" => NewKind::RScript,
                    "python" => NewKind::PythonScript,
                    "notebook" => NewKind::Notebook,
                    _ => NewKind::File,
                };
                let dir = parts.next().map(|d| {
                    if d == "." {
                        String::new()
                    } else {
                        d.to_string()
                    }
                });
                start_new(wb, kind, dir);
            }
            // As typing does: the problem shown goes.
            "files-name" => batch(|| {
                wb.files.name.set(arg.to_string());
                wb.files.error.set(None);
            }),
            "files-commit" => commit_name(wb),
            "files-cancel" => cancel_name(wb),
            "files-rename" => {
                let dir = is_dir(arg)?;
                start_rename(wb, arg.to_string(), dir);
            }
            "files-duplicate" => {
                let dir = is_dir(arg)?;
                duplicate(wb, arg.to_string(), dir);
            }
            "files-delete" => {
                is_dir(arg)?;
                remove(wb, arg.to_string());
            }
            "files-delete-answer" => answer_delete(wb, arg == "yes"),
            "files-ask-delete" => {
                is_dir(arg)?;
                wb.files.asking_delete.set(Some(arg.to_string()));
            }
            "files-compress" => {
                let (rel, format) = arg.rsplit_once(' ').unwrap_or((arg, "zip"));
                let format = match format {
                    "gzip" => sandhill_proto::ArchiveFormat::Gzip,
                    "bgzip" => sandhill_proto::ArchiveFormat::Bgzip,
                    _ => sandhill_proto::ArchiveFormat::Zip,
                };
                archive::archive(wb, rel.to_string(), Some(format));
            }
            "files-extract" => archive::archive(wb, arg.to_string(), None),
            "files-archive-cancel" => match wb.notice.first_archive() {
                Some(id) => archive::cancel(wb, id),
                None => return Err("nothing is being compressed or extracted".into()),
            },
            "files-sort" => set_sort(wb, SortBy::from_key(arg)),
            "files-sort-menu" => {
                wb.files.new_menu.set(false);
                wb.files.sort_menu.update(|o| *o = !*o);
            }
            "files-new-menu" => {
                wb.files.sort_menu.set(false);
                wb.files.new_menu.update(|o| *o = !*o);
            }
            "files-refresh" => refresh(wb),
            "files-copy-path" => {
                let project = wb.project_path().ok_or("no project")?;
                drop(set_clipboard_text(join_path(&project, arg)));
            }
            "files-rows" => {
                let rows = crate::tree::visible_rows(wb)
                    .into_iter()
                    .map(|r| {
                        format!(
                            "{}{}{}",
                            "  ".repeat(r.depth),
                            r.name,
                            if r.dir { "/" } else { "" }
                        )
                    })
                    .collect::<Vec<_>>();
                let problem = wb.files.error.get_untracked();
                return Ok(Some(format!(
                    "files-rows: {}{}",
                    rows.join(" | "),
                    problem
                        .map(|p| format!(" (problem: {p})"))
                        .unwrap_or_default()
                )));
            }
            _ => unreachable!(),
        }
        Ok(None)
    };
    command.starts_with("files-").then(|| {
        if !matches!(
            command,
            "files-select"
                | "files-menu"
                | "files-new"
                | "files-name"
                | "files-commit"
                | "files-cancel"
                | "files-rename"
                | "files-duplicate"
                | "files-delete"
                | "files-delete-answer"
                | "files-ask-delete"
                | "files-compress"
                | "files-extract"
                | "files-archive-cancel"
                | "files-sort"
                | "files-sort-menu"
                | "files-new-menu"
                | "files-refresh"
                | "files-copy-path"
                | "files-rows"
        ) {
            return Err(format!("unknown command {command:?}"));
        }
        run()
    })
}

#[cfg(test)]
mod tests {
    use super::stem_range;

    #[test]
    fn the_name_field_selects_the_name_before_its_extension() {
        assert_eq!(stem_range("untitled.qmd", false), (0, 8));
        assert_eq!(stem_range("data", true), (0, 4));
        assert_eq!(stem_range("a.b.c", true), (0, 5));
        assert_eq!(stem_range(".env", false), (0, 4));
        assert_eq!(stem_range("", false), (0, 0));
    }
}
