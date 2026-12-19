//! The folder chooser for servers, read through the server's daemon
//! (`app/src/welcome/folder_dialog.rs`). This Mac uses the system's own
//! window instead (Juanjose, 2026-11-14).
//!
//! Places (Home, `/`, then folders the device's projects are in), a
//! clickable path, a field that filters or takes a typed path, the
//! keyboard (↑ ↓, Return, ⌘Return, ⌘↑, ⌘↓, Escape, ⌥⌘N), New Folder, the
//! hidden-names toggle, faded files, and Git and Sandhill marks.

use std::cell::Cell;
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{Call, DirEntry, EntryKind, FileWritten, PingReply};

use super::widgets::{self, Kind, Size, Tip as _, wp};
use super::{Welcome, parent_of};
use crate::daemon::Daemon;
use crate::icons::{file_icon, folder_icon, icon, picture};
use crate::look;

/// A shortcut in the chooser's sidebar, below Home and `/`.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub label: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    name: String,
    dir: bool,
    regular: bool,
    mtime_ms: i64,
    git: bool,
    sandhill: bool,
}

/// Which file names a file chooser takes (today's `Accepts`).
type Accepts = Rc<dyn Fn(&str) -> bool>;
type FileName = fn(&str) -> Result<String, String>;

#[derive(Clone)]
struct SaveFile {
    name: Signal<String>,
    replace: Signal<Option<Entry>>,
    writing: Signal<bool>,
    call: Rc<dyn Fn(String, Option<i64>) -> Call>,
    file_name: FileName,
}

fn file_name(typed: &str) -> Result<String, String> {
    let name = typed.trim();
    match crate::panes::files::names::name_problem(name, false) {
        Some(problem) => Err(problem.into()),
        None if name.contains('\0') => Err("The file name contains a NUL character.".into()),
        None => Ok(name.into()),
    }
}

/// An open chooser. Cheap to copy: its state is signals.
#[derive(Clone)]
pub struct FolderDialog {
    daemon: Rc<Daemon>,
    title: String,
    confirm: String,
    places: Vec<Place>,
    home: Signal<Option<String>>,
    path: Signal<Option<String>>,
    entries: Signal<Option<Result<Vec<Entry>, String>>>,
    problem: Signal<Option<String>>,
    hidden: Signal<bool>,
    /// Filters the list, or takes a path starting with `/` or `~`.
    field: Signal<String>,
    /// A folder is being made, and its name as typed.
    naming: Signal<bool>,
    naming_text: Signal<String>,
    /// The picked entry's name in the folder shown.
    selected: Signal<Option<String>>,
    /// The folder the last single click entered: a double click opens it.
    entered: Signal<Option<String>>,
    generation: Rc<Cell<u64>>,
    done: Rc<dyn Fn(Option<String>)>,
    /// Choosing a file: the names it takes (today's `files`); none
    /// chooses a folder.
    files: Option<Accepts>,
    save: Option<SaveFile>,
    /// A folder can still be the answer (always when choosing folders).
    folders: bool,
}

impl PartialEq for FolderDialog {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.generation, &other.generation)
    }
}

/// `dir/name`, without doubling the slash at the root.
pub fn join_path(dir: &str, name: &str) -> String {
    if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

impl FolderDialog {
    /// Opens on `start` (the device's home when none), once the daemon has
    /// said where home is.
    pub fn new(
        daemon: Rc<Daemon>,
        title: String,
        confirm: String,
        start: Option<String>,
        places: Vec<Place>,
        done: Rc<dyn Fn(Option<String>)>,
    ) -> Self {
        // Its signals live as long as the chooser is shown, outside any
        // one view.
        let dialog = Owner::detached().run(|| FolderDialog {
            daemon,
            title,
            confirm,
            places,
            home: signal(None),
            path: signal(None),
            entries: signal(None),
            problem: signal(None),
            hidden: signal(false),
            field: signal(String::new()),
            naming: signal(false),
            naming_text: signal(String::new()),
            selected: signal(None),
            entered: signal(None),
            generation: Rc::new(Cell::new(0)),
            done,
            files: None,
            save: None,
            folders: true,
        });
        let ping = dialog.daemon.call::<PingReply>(Call::Ping);
        let d = dialog.clone();
        crate::tasks::lasting(async move {
            match ping.await {
                Ok(ping) => {
                    d.home.set(Some(ping.home.clone()));
                    // A path typed while Ping was pending stays.
                    if d.path.get_untracked().is_none() {
                        d.go_to_folder(start.unwrap_or(ping.home), true, None);
                    }
                }
                Err(err) => d.entries.set(Some(Err(format!("{err:#}")))),
            }
        });
        dialog
    }

    /// Chooses a file `accepts` takes instead of a folder; with `folders`,
    /// a folder can still be the answer (today's `files`, Juanjose,
    /// 2026-11-18: files are chosen the same way on servers).
    pub fn files(mut self, accepts: impl Fn(&str) -> bool + 'static, folders: bool) -> Self {
        self.files = Some(Rc::new(accepts));
        self.folders = folders;
        self
    }

    pub(crate) fn save_file(
        mut self,
        name: String,
        normalize: Option<FileName>,
        call: impl Fn(String, Option<i64>) -> Call + 'static,
    ) -> Self {
        self.save = Some(Owner::detached().run(|| SaveFile {
            name: signal(name),
            replace: signal(None),
            writing: signal(false),
            call: Rc::new(call),
            file_name: normalize.unwrap_or(file_name),
        }));
        self
    }

    fn saving(&self) -> bool {
        self.save
            .as_ref()
            .is_some_and(|save| save.writing.get_untracked())
    }

    fn pickable_file(&self, entry: &Entry) -> bool {
        !entry.dir
            && self
                .files
                .as_ref()
                .is_some_and(|accepts| accepts(&entry.name))
    }

    /// The text in the field when it filters rather than names a path.
    fn filter(&self) -> Option<String> {
        let text = self.field.get().trim().to_lowercase();
        (!text.is_empty() && !text.starts_with('/') && !text.starts_with('~')).then_some(text)
    }

    /// The listed entries after the hidden and filter settings.
    fn shown(&self) -> Vec<Entry> {
        let Some(Ok(entries)) = self.entries.get() else {
            return Vec::new();
        };
        let filter = self.filter();
        let hidden = self.hidden.get();
        let replace = self.save.as_ref().and_then(|save| save.replace.get());
        entries
            .into_iter()
            .filter(|e| {
                replace.as_ref() == Some(e)
                    || (hidden || !e.name.starts_with('.'))
                        && filter
                            .as_ref()
                            .is_none_or(|f| e.name.to_lowercase().contains(f))
            })
            .collect()
    }

    /// What ↑/↓ and a click can pick: folders, and files that can be
    /// chosen.
    fn choices(&self) -> Vec<String> {
        self.shown()
            .into_iter()
            .filter(|e| e.dir || self.pickable_file(e))
            .map(|e| e.name)
            .collect()
    }

    fn picked(&self) -> Option<Entry> {
        let name = self.selected.get()?;
        self.shown().into_iter().find(|e| e.name == name)
    }

    /// What the confirm button hands back: the picked file, else the
    /// picked folder or the one shown, when a folder can be the answer.
    fn target(&self) -> Option<String> {
        let path = self.path.get()?;
        if !matches!(self.entries.get(), Some(Ok(_))) {
            return None;
        }
        if let Some(save) = &self.save {
            let name = save.name.get();
            let name = name.trim();
            return (!name.is_empty()).then(|| {
                let file = (save.file_name)(name).unwrap_or_else(|_| name.into());
                join_path(&path, &file)
            });
        }
        match self.picked() {
            Some(entry) if self.pickable_file(&entry) => Some(join_path(&path, &entry.name)),
            Some(entry) if entry.dir && self.folders => Some(join_path(&path, &entry.name)),
            _ => self.folders.then_some(path),
        }
    }

    fn go_to_folder(&self, typed: String, climb: bool, select: Option<String>) {
        if self.saving() {
            return;
        }
        let typed = typed.trim();
        let path = if let Some(rest) = typed.strip_prefix('~')
            && (rest.is_empty() || rest.starts_with('/'))
        {
            let Some(home) = self.home.get_untracked() else {
                self.problem
                    .set(Some("The home folder is not available yet.".into()));
                return;
            };
            format!("{home}{rest}")
        } else if typed.starts_with('/') {
            typed.to_string()
        } else {
            join_path(
                &self.path.get_untracked().unwrap_or_else(|| "/".into()),
                typed,
            )
        };
        let path = path.trim_end_matches('/');
        let path = if path.is_empty() { "/" } else { path }.to_string();
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        batch(|| {
            self.path.set(Some(path.clone()));
            self.entries.set(None);
            self.problem.set(None);
            self.selected.set(select);
            self.entered.set(None);
            self.naming.set(false);
            self.field.set(String::new());
            if let Some(save) = &self.save {
                save.replace.set(None);
            }
        });
        let listed = self.daemon.call::<Vec<DirEntry>>(Call::ListDir {
            path,
            sizes: false,
            marks: true,
        });
        let d = self.clone();
        crate::tasks::lasting(async move {
            let listed = listed.await;
            if d.generation.get() != generation {
                return;
            }
            if climb
                && listed.is_err()
                && let Some(path) = d.path.get_untracked().filter(|p| p != "/")
            {
                d.go_to_folder(parent_of(&path), true, None);
                return;
            }
            d.entries.set(Some(
                listed
                    .map(|entries| {
                        entries
                            .into_iter()
                            .map(|e| Entry {
                                dir: e.kind == EntryKind::Dir,
                                regular: e.kind == EntryKind::File,
                                mtime_ms: e.mtime_ms,
                                name: e.name,
                                git: e.git,
                                sandhill: e.sandhill,
                            })
                            .collect()
                    })
                    .map_err(|err| format!("{err:#}")),
            ));
        });
    }

    fn enter(&self, name: &str) {
        if let Some(path) = self.path.get_untracked() {
            self.go_to_folder(join_path(&path, name), false, None);
        }
    }

    fn go_up(&self) {
        if let Some(path) = self.path.get_untracked().filter(|p| p != "/") {
            let child = path.rsplit('/').next().map(str::to_string);
            self.go_to_folder(parent_of(&path), false, child);
        }
    }

    fn move_selection(&self, down: bool) {
        let choices = untracked(|| self.choices());
        if choices.is_empty() {
            return;
        }
        let at = self
            .selected
            .get_untracked()
            .and_then(|name| choices.iter().position(|n| *n == name));
        let next = match (at, down) {
            (None, true) => 0,
            (None, false) => choices.len() - 1,
            (Some(i), true) => (i + 1).min(choices.len() - 1),
            (Some(i), false) => i.saturating_sub(1),
        };
        self.selected.set(Some(choices[next].clone()));
    }

    fn start_naming(&self) {
        if self.saving()
            || self.path.get_untracked().is_none()
            || !matches!(self.entries.get_untracked(), Some(Ok(_)))
        {
            return;
        }
        batch(|| {
            self.naming_text.set("untitled folder".into());
            self.naming.set(true);
            self.problem.set(None);
        });
    }

    /// New Folder with `name` typed (the check aid's `chooser-new`).
    pub fn make_folder(&self, name: String) {
        self.naming_text.set(name);
        self.naming.set(true);
        self.finish_naming();
    }

    fn finish_naming(&self) {
        let Some(path) = self.path.get_untracked() else {
            return;
        };
        if !self.naming.get_untracked() {
            return;
        }
        let name = self.naming_text.get_untracked();
        let name = name.trim().to_string();
        if name.is_empty() || name.contains('/') || name == "." || name == ".." {
            self.problem
                .set(Some("A folder name can't be empty or contain /.".into()));
            return;
        }
        let made = self.daemon.call::<FileWritten>(Call::MakeDir {
            path: join_path(&path, &name),
        });
        let d = self.clone();
        crate::tasks::lasting(async move {
            let made = made.await;
            if d.path.get_untracked().as_ref() != Some(&path) {
                return;
            }
            match made {
                Ok(_) => {
                    if name.starts_with('.') {
                        d.hidden.set(true);
                    }
                    d.go_to_folder(path, false, Some(name));
                }
                Err(err) => d.problem.set(Some(format!("{err:#}"))),
            }
        });
    }

    fn cancel_naming(&self) {
        batch(|| {
            self.naming.set(false);
            self.problem.set(None);
        });
    }

    /// An entry clicked once, as a row's press: a folder is entered, a file
    /// that can be chosen is picked (the check aid's `chooser-select`).
    pub fn click(&self, name: &str) {
        let entry = untracked(|| self.shown().into_iter().find(|e| e.name == name));
        match entry {
            Some(e) if e.dir => self.enter(&e.name),
            Some(e) if self.pickable_file(&e) => self.selected.set(Some(e.name)),
            _ => {}
        }
    }

    /// For checks: the folder shown, the picked entry, what Open hands back
    /// and whether New Folder shows.
    pub fn state(&self) -> String {
        untracked(|| {
            format!(
                "folder {:?}, picked {:?}, open {:?}, new folder {}",
                self.path.get(),
                self.selected.get(),
                self.target(),
                self.files.is_none()
            )
        })
    }

    /// Open (or ⌘Return): hands back the target.
    pub fn choose(&self) {
        if let Some(save) = &self.save {
            self.confirm_save(save);
            return;
        }
        if let Some(target) = untracked(|| self.target()) {
            (self.done)(Some(target));
        }
    }

    pub fn cancel(&self) {
        if !self.saving() {
            (self.done)(None);
        }
    }

    /// Save or confirm a replacement from the check aid, using the same
    /// name field as the window.
    pub(crate) fn check_save(&self, action: &str) {
        if let Some(save) = &self.save {
            if action == "replace" {
                if let Some(entry) = save.replace.get_untracked() {
                    self.replace_file(save, &entry);
                }
                return;
            }
            if !action.is_empty() {
                save.name.set(action.into());
            }
        }
        self.choose();
    }

    fn confirm_save(&self, save: &SaveFile) {
        if self.saving() || self.naming.get_untracked() || save.replace.get_untracked().is_some() {
            return;
        }
        let name = match (save.file_name)(&save.name.get_untracked()) {
            Ok(name) => name,
            Err(problem) => {
                self.problem.set(Some(problem));
                return;
            }
        };
        let (Some(path), Some(Ok(entries))) =
            (self.path.get_untracked(), self.entries.get_untracked())
        else {
            return;
        };
        match entries.into_iter().find(|entry| entry.name == name) {
            Some(entry) if entry.dir => self.problem.set(Some(format!("{name} is a folder."))),
            Some(entry) if !entry.regular => self
                .problem
                .set(Some(format!("{name} is not a regular file."))),
            Some(entry) => batch(|| {
                self.problem.set(None);
                self.field.set(String::new());
                if entry.name.starts_with('.') {
                    self.hidden.set(true);
                }
                save.replace.set(Some(entry));
            }),
            None => self.write_file(save, path, &name, None),
        }
    }

    fn replace_file(&self, save: &SaveFile, entry: &Entry) {
        if save.replace.get_untracked().as_ref() == Some(entry)
            && let Some(path) = self.path.get_untracked()
        {
            self.write_file(save, path, &entry.name, Some(entry.mtime_ms));
        }
    }

    fn write_file(&self, save: &SaveFile, path: String, name: &str, replace: Option<i64>) {
        if self.saving() {
            return;
        }
        save.writing.set(true);
        self.problem.set(None);
        let target = join_path(&path, name);
        let written = self
            .daemon
            .call::<FileWritten>((save.call)(target.clone(), replace));
        let d = self.clone();
        let save = save.clone();
        crate::tasks::lasting(async move {
            let result = written.await;
            save.writing.set(false);
            match result {
                Ok(_) => (d.done)(Some(target)),
                Err(err) => {
                    if let Some(sandhill_proto::client::ClientError::Remote(message)) =
                        err.downcast_ref::<sandhill_proto::client::ClientError>()
                        && [sandhill_proto::EXISTS_ERROR, sandhill_proto::CONFLICT_ERROR]
                            .iter()
                            .any(|prefix| message.starts_with(prefix))
                    {
                        d.go_to_folder(path, false, None);
                    }
                    d.problem
                        .set(Some(format!("Could not save the file: {err:#}")));
                }
            }
        });
    }

    fn dismiss(&self) {
        if let Some(save) = &self.save
            && save.replace.get_untracked().is_some()
        {
            if !self.saving() {
                save.replace.set(None);
            }
        } else {
            self.cancel();
        }
    }

    pub fn toggle_hidden(&self) {
        self.hidden.update(|h| *h = !*h);
    }

    /// Return in the field: goes to a typed path, or enters the picked
    /// folder.
    pub fn go_typed(&self, text: &str) {
        let text = text.trim().to_string();
        if text.starts_with('/') || text.starts_with('~') {
            self.go_to_folder(text, false, None);
        } else if let Some(entry) = untracked(|| self.picked()) {
            if entry.dir {
                self.enter(&entry.name);
            } else if self.pickable_file(&entry) {
                self.choose();
            }
        } else if !text.is_empty() {
            self.field.set(text);
        }
    }

    /// Escape: clears a filter or typed path, else cancels.
    fn escape(&self) {
        if self
            .save
            .as_ref()
            .is_some_and(|s| s.replace.get_untracked().is_some())
            || self.field.get_untracked().is_empty()
        {
            self.dismiss();
        } else {
            batch(|| {
                self.field.set(String::new());
                self.selected.set(None);
            });
        }
    }

    fn key_down(&self, e: &KeyEvent) {
        let naming = self.naming.get_untracked();
        match e.key.as_ref() {
            "Escape" if naming => self.cancel_naming(),
            "Escape" if self.save.is_none() => self.escape(),
            "ArrowUp" if e.modifiers.cmd && !naming => self.go_up(),
            "ArrowDown" if e.modifiers.cmd && !naming => {
                if let Some(entry) = untracked(|| self.picked()).filter(|e| e.dir) {
                    self.enter(&entry.name);
                }
            }
            "ArrowUp" | "ArrowDown" if !naming && !e.modifiers.alt && !e.modifiers.shift => {
                self.move_selection(e.key.as_ref() == "ArrowDown")
            }
            "Enter" if e.modifiers.cmd => self.choose(),
            "n" | "N" if e.modifiers.cmd && e.modifiers.alt && self.files.is_none() => {
                self.start_naming()
            }
            _ => {}
        }
    }
}

/// The clickable segments of `path` (from `~` when under `home`), with an
/// ellipsis segment standing for what is left out of a long path.
fn crumbs(path: &str, home: Option<&str>) -> Vec<(String, String)> {
    const KEEP: usize = 4;
    let (first, rest) = match home {
        Some(home) if path == home => (("~".to_string(), home.to_string()), ""),
        Some(home) if home != "/" && path.starts_with(&format!("{home}/")) => {
            (("~".to_string(), home.to_string()), &path[home.len() + 1..])
        }
        _ => (
            ("/".to_string(), "/".to_string()),
            path.trim_start_matches('/'),
        ),
    };
    let mut at = first.1.clone();
    let mut all = Vec::new();
    for name in rest.split('/').filter(|n| !n.is_empty()) {
        at = join_path(&at, name);
        all.push((name.to_string(), at.clone()));
    }
    let mut crumbs = vec![first];
    if all.len() > KEEP {
        let cut = all.len() - KEEP;
        crumbs.push(("…".to_string(), all[cut - 1].1.clone()));
        crumbs.extend(all.drain(cut..));
    } else {
        crumbs.extend(all);
    }
    crumbs
}

/// `path` with the home folder written `~`.
fn tilde(path: &str, home: Option<&str>) -> String {
    match home {
        Some(home) if path == home => "~".into(),
        Some(home) if home != "/" && path.starts_with(&format!("{home}/")) => {
            format!("~{}", &path[home.len()..])
        }
        _ => path.into(),
    }
}

/// Welcome's chooser, when one is open.
pub fn render(w: &Welcome) -> AnyElement {
    render_open(w.folder)
}

pub(crate) fn render_open(folder: Signal<Option<FolderDialog>>) -> AnyElement {
    dynamic(move || folder.get().map(|d| card(&d)))
}

/// A server chooser tied to the workbench's project and connection.
fn project_dialog(
    wb: &crate::workbench::Workbench,
    chooser: Signal<Option<FolderDialog>>,
    title: &str,
    confirm: &str,
    start: Option<String>,
    picked: impl Fn(&crate::workbench::Workbench, String) + 'static,
) -> Option<FolderDialog> {
    let (daemon, project) = (wb.daemon()?, wb.project_path()?);
    let places = vec![Place {
        label: project
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty())
            .unwrap_or("Project Folder")
            .into(),
        path: project.clone(),
    }];
    let wb = wb.clone();
    let done_daemon = daemon.clone();
    let done = Rc::new(move |file: Option<String>| {
        if !wb.is_current_daemon(&done_daemon) || wb.project_path().as_ref() != Some(&project) {
            return;
        }
        chooser.set(None);
        if let Some(file) = file {
            picked(&wb, file);
        }
    });
    Some(FolderDialog::new(
        daemon,
        title.into(),
        confirm.into(),
        start,
        places,
        done,
    ))
}

pub(crate) fn choose_project_folder(
    wb: &crate::workbench::Workbench,
    title: &str,
    confirm: &str,
    start: Option<String>,
    picked: impl Fn(&crate::workbench::Workbench, String) + 'static,
) {
    let chooser = wb.project_chooser;
    chooser.set(project_dialog(wb, chooser, title, confirm, start, picked));
}

/// The server save window refreshes Files after the daemon confirms the write.
pub(crate) fn save_project_file(
    wb: &crate::workbench::Workbench,
    chooser: Signal<Option<FolderDialog>>,
    title: &str,
    start: Option<String>,
    name: String,
    normalize: Option<FileName>,
    write: impl Fn(String, Option<i64>) -> Call + 'static,
) {
    chooser.set(
        project_dialog(wb, chooser, title, "Save", start, |wb, file| {
            if let Some(project) = wb.project_path()
                && let Some(rel) = file.strip_prefix(&join_path(&project, ""))
            {
                let dir = rel.rsplit_once('/').map_or("", |(dir, _)| dir);
                crate::panes::files::open_to(wb, dir);
                wb.read_folder(dir.into());
                wb.layout.pick(crate::layout::LeftTab::Files);
            }
            wb.notice.notice(format!("Saved {file}"));
        })
        .map(|d| d.save_file(name, normalize, write)),
    );
}

pub(crate) fn save_csv(
    wb: &crate::workbench::Workbench,
    chooser: Signal<Option<FolderDialog>>,
    name: String,
    write: impl Fn(String, Option<i64>) -> Call + 'static,
) {
    save_project_file(
        wb,
        chooser,
        "Save as CSV",
        wb.project_path(),
        name,
        None,
        write,
    );
}

fn replace_row(d: &FolderDialog, save: &SaveFile, entry: Entry) -> View {
    let replace = (d.clone(), save.clone());
    let cancel = d.clone();
    let writing = save.writing;
    view()
        .test_id("chooser-replace-row")
        .flex_row()
        .items_center()
        .h(move || px(look::row()))
        .px(px(look::GAP_8))
        .gap(px(look::GAP_4))
        .child(
            widgets::line(format!("Replace {}?", entry.name))
                .flex_1()
                .min_w(px(0.0)),
        )
        .child(
            widgets::button("Cancel", None, Kind::Plain, Size::Row)
                .test_id("chooser-replace-cancel")
                .on_press(move || cancel.dismiss()),
        )
        .child(dynamic(move || {
            let (d, save, entry) = (replace.0.clone(), replace.1.clone(), entry.clone());
            widgets::enabled(
                widgets::button("Replace", None, Kind::Danger, Size::Row),
                !writing.get(),
            )
            .test_id("chooser-replace")
            .on_press(move || d.replace_file(&save, &entry))
        }))
}

pub fn card(d: &FolderDialog) -> AnyElement {
    let p = wp();
    let picked_bg = p.ink(12.0);
    let hover = p.ink(look::ROW_HOVER);
    let (up_d, new_d, hidden_d, list_d, trail_d, sidebar_d, foot_d, field_d, key_d) = (
        d.clone(),
        d.clone(),
        d.clone(),
        d.clone(),
        d.clone(),
        d.clone(),
        d.clone(),
        d.clone(),
        d.clone(),
    );
    let hidden = d.hidden;
    let directory_list = element_ref();
    let tools = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .child(
            widgets::icon_button("arrow.up", false)
                .tip("Enclosing folder  ⌘↑")
                .on_press(move || up_d.go_up()),
        )
        .child(dynamic(move || {
            let Some(path) = trail_d.path.get() else {
                return view().flex_1();
            };
            let home = trail_d.home.get();
            let mut trail = view()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .gap(px(look::GAP_2));
            for (i, (label, to)) in crumbs(&path, home.as_deref()).into_iter().enumerate() {
                if i > 0 {
                    trail = trail.child(icon("chevron.right", look::icon_small, p.muted));
                }
                let last = to == path;
                let go = trail_d.clone();
                let mut crumb = text(label)
                    .text_color(if last { p.text } else { p.muted })
                    .number_of_lines(1);
                if last {
                    crumb = crumb.font_weight(FontWeight::SEMIBOLD);
                }
                trail = trail.child(
                    view()
                        .min_h(move || px(look::control_row()))
                        .px(px(look::GAP_4))
                        .justify_center()
                        .flex_shrink_0()
                        .rounded(px(look::CONTROL_RADIUS))
                        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
                        .child(crumb)
                        .on_press(move || go.go_to_folder(to.clone(), false, None)),
                );
            }
            trail
        }))
        // No New Folder while choosing a file, as today's.
        .child(new_d.files.is_none().then(|| {
            widgets::icon_button("folder.new", false)
                .tip("New Folder  ⌥⌘N")
                .on_press(move || new_d.start_naming())
        }))
        .child(dynamic(move || {
            let on = hidden.get();
            let d = hidden_d.clone();
            // On is the one button's on state (it painted its own wash).
            look::icon_button("files.hidden", false, move || on)
                .test_id("chooser-hidden")
                .tip(if on {
                    "Hide names starting with a dot"
                } else {
                    "Show names starting with a dot"
                })
                .on_press(move || d.toggle_hidden())
        }));
    let esc_d = d.clone();
    let field = widgets::field(d.field, "Filter, or type a path such as ~/data")
        // Escape in the field: clear the filter, else cancel.
        .on_key_press(move |key: &str| {
            if key == "Escape" {
                esc_d.escape();
            }
        })
        .auto_focus(d.save.is_none())
        .test_id("chooser-field")
        .submit_behavior(SubmitBehavior::Submit)
        .on_submit(move |t: &str| field_d.go_typed(t));
    let sidebar = dynamic(move || {
        let d = sidebar_d.clone();
        let path = d.path.get().unwrap_or_default();
        let mut side = view().w(px(150.0)).flex_shrink_0().gap(px(look::GAP_2));
        let place_row = |label: String, to: String, mark: AnyElement| {
            let current = to == path;
            let go = d.clone();
            let mut row = view()
                .flex_row()
                .items_center()
                .h(move || px(look::row()))
                .px(px(look::GAP_8))
                .gap(px(look::GAP_4))
                .rounded(px(look::CONTROL_RADIUS))
                .tip(to.clone())
                .child(mark)
                .child(widgets::line(label).flex_1().min_w(px(0.0)))
                .on_press(move || go.go_to_folder(to.clone(), false, None));
            row = if current {
                row.bg(picked_bg)
            } else {
                row.hover(move |s| s.bg(hover))
            };
            row
        };
        if let Some(home) = d.home.get() {
            side = side.child(place_row(
                "Home".into(),
                home,
                icon("welcome", look::icon, p.muted).into_element(),
            ));
        }
        side = side.child(place_row(
            "/".into(),
            "/".into(),
            icon("disk", look::icon, p.muted).into_element(),
        ));
        if !d.places.is_empty() {
            side = side.child(widgets::menu_separator());
        }
        for place in &d.places {
            let name = place.path.rsplit('/').next().unwrap_or(&place.path);
            side = side.child(place_row(
                place.label.clone(),
                place.path.clone(),
                picture(&folder_icon(name), look::icon).into_element(),
            ));
        }
        side
    });
    let list = dynamic(move || {
        let d = list_d.clone();
        let mut rows = view().gap(px(0.0));
        if d.naming.get() {
            let submit = d.clone();
            rows = rows.child(
                view()
                    .flex_row()
                    .items_center()
                    .h(move || px(look::row()))
                    .px(px(look::GAP_8))
                    .gap(px(look::GAP_4))
                    .child(picture(&folder_icon(""), look::icon))
                    .child(
                        widgets::on_escape(widgets::field(d.naming_text, ""), {
                            let d = d.clone();
                            move || d.cancel_naming()
                        })
                        .auto_focus(true)
                        .flex_1()
                        .test_id("chooser-new-name")
                        .on_submit(move |_: &str| submit.finish_naming()),
                    ),
            );
        }
        let note = |s: String, color: AdaptiveColor| {
            view().p(px(look::GAP_8)).child(text(s).text_color(color))
        };
        match d.entries.get() {
            None => rows = rows.child(note("Loading…".into(), p.muted)),
            Some(Err(err)) => rows = rows.child(note(err, p.err)),
            Some(Ok(_)) => {
                let shown = d.shown();
                if shown.is_empty() && !d.naming.get() {
                    if d.filter().is_some() {
                        rows = rows.child(note("Nothing here matches".into(), p.muted));
                    } else if d.files.is_none() {
                        // An empty folder offers its next step (idea D).
                        let make = d.clone();
                        rows = rows.child(
                            view()
                                .flex_row()
                                .items_center()
                                .p(px(look::GAP_8))
                                .gap(px(look::GAP_8))
                                .test_id("chooser-empty")
                                .child(text("This folder is empty").text_color(p.muted))
                                .child(
                                    widgets::button("New Folder", None, Kind::Plain, Size::Row)
                                        .test_id("chooser-empty-new")
                                        .on_press(move || make.start_naming()),
                                ),
                        );
                    } else {
                        rows = rows.child(note("This folder is empty".into(), p.muted));
                    }
                }
                let selected = d.selected.get();
                for (index, entry) in shown.into_iter().enumerate() {
                    if let Some(save) = &d.save
                        && save.replace.get().as_ref() == Some(&entry)
                    {
                        request_animation_frame(move |_| {
                            directory_list.scroll_to_offset(px(index as f32 * look::row()), false);
                        });
                        rows = rows.child(replace_row(&d, save, entry));
                        continue;
                    }
                    let mark = if entry.sandhill {
                        "folders/project".to_string()
                    } else if entry.dir {
                        folder_icon(&entry.name)
                    } else {
                        file_icon(&entry.name)
                    };
                    let mut row = view()
                        .flex_row()
                        .items_center()
                        .h(move || px(look::row()))
                        .px(px(look::GAP_8))
                        .gap(px(look::GAP_4))
                        .rounded(px(look::CONTROL_RADIUS))
                        .test_id(&format!("chooser-{}", entry.name))
                        .child(picture(&mark, look::icon))
                        .child(widgets::line(entry.name.clone()).flex_1().min_w(px(0.0)))
                        .child(entry.git.then(|| {
                            view()
                                .tip("Git repository")
                                .child(icon("git", look::icon, p.muted))
                        }));
                    if entry.dir {
                        let go = d.clone();
                        let name = entry.name.clone();
                        row = row.on_press(move |e: &PressEvent| {
                            // The second click of a double click lands
                            // on the folder just entered: it is chosen.
                            if e.clicks > 1 {
                                if go.entered.get_untracked().is_some()
                                    && go.entered.get_untracked() == go.path.get_untracked()
                                {
                                    go.choose();
                                }
                                return;
                            }
                            go.enter(&name);
                            go.entered.set(go.path.get_untracked());
                        });
                        if entry.sandhill {
                            row = row.tip("Sandhill project");
                        }
                        row = if selected.as_deref() == Some(entry.name.as_str()) {
                            row.bg(picked_bg)
                        } else {
                            row.hover(move |s| s.bg(hover))
                        };
                    } else if d.pickable_file(&entry) {
                        // A file that can be chosen: a click picks it, a
                        // double click chooses it.
                        let pick = d.clone();
                        let name = entry.name.clone();
                        row = row.on_press(move |e: &PressEvent| {
                            pick.selected.set(Some(name.clone()));
                            if e.clicks > 1 {
                                pick.choose();
                            }
                        });
                        row = if selected.as_deref() == Some(entry.name.as_str()) {
                            row.bg(picked_bg)
                        } else {
                            row.hover(move |s| s.bg(hover))
                        };
                    } else {
                        row = row.opacity(0.45);
                    }
                    rows = rows.child(row);
                }
            }
        }
        rows
    });
    let problem = d.problem;
    let foot = dynamic(move || {
        let d = foot_d.clone();
        let target = d.target();
        let ready = target.is_some()
            && d.save
                .as_ref()
                .is_none_or(|s| !s.writing.get() && s.replace.get().is_none() && !d.naming.get());
        let home = d.home.get();
        let (cancel, choose) = (d.clone(), d.clone());
        let mut shown = view()
            .flex_row()
            .items_center()
            .flex_1()
            .min_w(px(0.0))
            .gap(px(look::GAP_4));
        if let Some(target) = &target {
            let name = target.rsplit('/').next().unwrap_or("");
            let is_file = d.save.is_some() || d.picked().is_some_and(|e| d.pickable_file(&e));
            let mark = if is_file {
                file_icon(name)
            } else {
                folder_icon(name)
            };
            shown = shown.child(picture(&mark, look::icon)).child(
                widgets::line(tilde(target, home.as_deref()))
                    .text_color(p.muted)
                    .font_family(look::mono_family)
                    .min_w(px(0.0)),
            );
        }
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(shown)
            .child(
                widgets::button("Cancel", None, Kind::Plain, Size::Card)
                    .on_press(move || cancel.cancel()),
            )
            .child(
                widgets::enabled(
                    widgets::button(&d.confirm, None, Kind::Primary, Size::Card),
                    ready,
                )
                .tip("⌘↩")
                .test_id("chooser-open")
                .on_press(move || choose.choose()),
            )
    });
    let filename = d.save.as_ref().map(|save| {
        let submit = d.clone();
        let escape = d.clone();
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(text("File name").flex_none())
            .child(
                widgets::on_escape(widgets::field(save.name, "File name"), move || {
                    escape.dismiss()
                })
                .flex_1()
                .min_w(px(0.0))
                .auto_focus(true)
                .test_id("chooser-save-name")
                .submit_behavior(SubmitBehavior::Submit)
                .on_submit(move |_: &str| submit.choose()),
            )
    });
    let body = view()
        .on_key_down(move |e: &KeyEvent| key_d.key_down(e))
        .child(widgets::dialog_title(d.title.clone()))
        .child(filename)
        .child(tools)
        .child(field)
        .child(
            view()
                .flex_row()
                .items_start()
                .gap(px(look::GAP_8))
                .child(sidebar)
                .child(
                    scroll()
                        .element_ref(&directory_list)
                        .flex_1()
                        .min_w(px(0.0))
                        .h(px(300.0))
                        .bg(p.bg)
                        .border(px(look::HAIRLINE))
                        .border_color(p.line)
                        .rounded(px(look::RADIUS))
                        .child(view().p(px(look::GAP_4)).child(list)),
                ),
        )
        .child(dynamic(move || {
            problem.get().map(|m| text(m).text_color(p.err))
        }))
        .child(foot);
    let close = d.clone();
    widgets::dialog_of_width(body, 720.0, move || close.dismiss())
}

#[cfg(test)]
mod tests {
    use super::{crumbs, join_path, tilde};

    fn labels(path: &str, home: Option<&str>) -> Vec<String> {
        crumbs(path, home).into_iter().map(|(l, _)| l).collect()
    }

    #[test]
    fn crumbs_start_at_home_and_shorten_long_paths() {
        let home = Some("/home/juanjose");
        assert_eq!(labels("/home/juanjose", home), ["~"]);
        assert_eq!(
            labels("/home/juanjose/data/rna", home),
            ["~", "data", "rna"]
        );
        // A sibling whose name starts like home is not under it.
        assert_eq!(labels("/home/juanjosex", home), ["/", "home", "juanjosex"]);
        assert_eq!(labels("/", home), ["/"]);
        let long = crumbs("/a/b/c/d/e/f", None);
        assert_eq!(
            long,
            [
                ("/".into(), "/".into()),
                ("…".into(), "/a/b".into()),
                ("c".into(), "/a/b/c".into()),
                ("d".into(), "/a/b/c/d".into()),
                ("e".into(), "/a/b/c/d/e".into()),
                ("f".into(), "/a/b/c/d/e/f".into()),
            ]
        );
    }

    #[test]
    fn tilde_shortens_only_paths_under_home() {
        let home = Some("/home/juanjose");
        assert_eq!(tilde("/home/juanjose", home), "~");
        assert_eq!(tilde("/home/juanjose/data", home), "~/data");
        assert_eq!(tilde("/home/juanjosex", home), "/home/juanjosex");
        assert_eq!(tilde("/srv", None), "/srv");
        assert_eq!(join_path("/", "a"), "/a");
        assert_eq!(join_path("/a", "b"), "/a/b");
    }
}
