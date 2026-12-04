//! The one main window (`docs/decisions/window.md`, Juanjose, 2026-11-12): it
//! holds every open project, each a capsule in the title bar, as today's
//! `app/src/shell/app_window.rs` does. One device at a time (Juanjose,
//! 2026-11-23; `docs/design/device-switch-plan.md`): the title bar shows
//! the current project's device capsule, then only that device's projects.
//! Welcome is a window of its own.
//!
//! Each project keeps its own `Workbench` and its own body (`window.rs`'s
//! `project_view`): all are drawn in the window and only the current one
//! shows, so a project's kernels, terminals and editors carry on while
//! another is in front.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use nsh_core::desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes, WindowPosition};
use nsh_core::element::desktop::{self, WindowRef};
use nsh_core::prelude::*;

use crate::icons::{icon, picture};
use crate::look::{self, palette};
use crate::welcome::{self, host_label};
use crate::workbench::{Link, Workbench};

mod rules;
pub use rules::Opening;

/// An open project: its device, and the folder it was opened with (`None`
/// for the Start page, until a project opens in it).
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: u64,
    pub host: String,
    pub folder: Option<String>,
}

/// Something to do once a project has closed (today's `AfterClose`).
type AfterClose = Box<dyn FnOnce()>;

/// The main window's state. Cheap to copy.
#[derive(Clone)]
pub struct Shell {
    pub entries: Signal<Vec<Entry>>,
    /// The project in front.
    pub current: Signal<Option<u64>>,
    /// Bumped when a project's workbench is made, so what lists them draws
    /// again.
    pub tick: Signal<u64>,
    /// The device capsule's menu is open.
    pub device_menu: Signal<bool>,
    /// The device menu was opened from the ☰ menu's device row, so it
    /// shows under the ☰ button rather than the device capsule (Juanjose,
    /// 2026-11-29: another way in, the capsule being hidden with the left
    /// column).
    pub device_menu_at_main: Signal<bool>,
    /// The title bar's `+` list is open (stage 3 of
    /// `docs/design/done/welcome-to-main-window-plan.md`).
    pub plus: Signal<bool>,
    workbenches: Rc<RefCell<HashMap<u64, Workbench>>>,
    last_used: Rc<RefCell<HashMap<u64, u64>>>,
    clock: Rc<Cell<u64>>,
    window: Rc<RefCell<Option<WindowRef>>>,
    /// Projects whose close question was answered: closing goes ahead.
    close_answered: Rc<RefCell<std::collections::HashSet<u64>>>,
    /// What to do once a project has closed after its question (Welcome's
    /// Remove from Recent and Delete Folder…, today's `AfterClose`).
    close_after: Rc<RefCell<HashMap<u64, AfterClose>>>,
    /// Projects whose close question is showing.
    close_asking: Rc<RefCell<std::collections::HashSet<u64>>>,
    /// Server projects reopened at start, not connected, while their
    /// device's Connect automatically is off (question 435): they connect
    /// when the device is chosen, a project on it opens, or its Connect is
    /// pressed ([`Shell::wake`]).
    waiting: Rc<RefCell<std::collections::HashSet<u64>>>,
}

thread_local! {
    static SHELL: RefCell<Option<Shell>> = const { RefCell::new(None) };
    /// Projects asked for before the main window was made.
    static PENDING: RefCell<Vec<(String, Option<String>)>> = const { RefCell::new(Vec::new()) };
    /// The projects open at the last quit left out of the reopen, on a
    /// server Sandhill was uninstalled from or under maintenance (question
    /// 445): kept in the saved list until one opens here.
    static LEFT_OUT: RefCell<Vec<crate::settings::Place>> = const { RefCell::new(Vec::new()) };
}

fn next_id() -> u64 {
    thread_local! {
        static NEXT: Cell<u64> = const { Cell::new(1) };
    }
    NEXT.with(|n| {
        let id = n.get();
        n.set(id + 1);
        id
    })
}

impl Shell {
    /// The main window's, while it is open.
    pub fn current_shell() -> Option<Shell> {
        SHELL.with(|s| s.borrow().clone())
    }

    /// The workbench of project `id`, once its body has made it.
    pub fn workbench(&self, id: u64) -> Option<Workbench> {
        self.workbenches.borrow().get(&id).cloned()
    }

    /// The project in front's workbench.
    pub fn front(&self) -> Option<Workbench> {
        self.current
            .get_untracked()
            .and_then(|id| self.workbench(id))
    }

    pub fn id_of(&self, wb: &Workbench) -> Option<u64> {
        self.workbenches
            .borrow()
            .iter()
            .find(|(_, w)| Rc::ptr_eq(&w.window, &wb.window))
            .map(|(id, _)| *id)
    }

    /// The device of the project in front.
    pub fn device(&self) -> Option<String> {
        let current = self.current.get()?;
        self.entries
            .with(|e| e.iter().find(|e| e.id == current).map(|e| e.host.clone()))
    }

    /// Brings project `id` to the front.
    pub fn show(&self, id: u64) {
        let t = self.clock.get() + 1;
        self.clock.set(t);
        self.last_used.borrow_mut().insert(id, t);
        self.device_menu.set(false);
        self.plus.set(false);
        self.current.set(Some(id));
    }

    /// A device chosen in the This Mac menu: its entry used last comes back,
    /// else its Start page (stage 3 of
    /// `docs/design/done/welcome-to-main-window-plan.md`).
    pub fn show_device(&self, host: &str) {
        let (list, front) = {
            let used = self.last_used.borrow();
            self.entries
                .with_untracked(|e| rules::choose_device(e, &used, host, next_id()))
        };
        self.set_entries(list);
        self.show(front);
        self.wake(host);
    }

    /// Whether entry `id` was reopened waiting and still waits.
    pub fn waits(&self, id: u64) -> bool {
        self.waiting.borrow().contains(&id)
    }

    /// Whether `wb`'s project was reopened waiting and still waits.
    pub fn is_waiting(&self, wb: &Workbench) -> bool {
        self.id_of(wb).is_some_and(|id| self.waits(id))
    }

    /// Connects the projects reopened waiting on `host` (question 435):
    /// its device was chosen, a project on it opened, or its Connect was
    /// pressed. Each opens its folder as Connect does after Disconnect.
    pub fn wake(&self, host: &str) {
        let ids: Vec<u64> = self
            .entries
            .with_untracked(|e| e.iter().filter(|e| e.host == host).map(|e| e.id).collect());
        let woken: Vec<Workbench> = {
            let mut waiting = self.waiting.borrow_mut();
            ids.into_iter()
                .filter(|id| waiting.remove(id))
                .filter_map(|id| self.workbench(id))
                .collect()
        };
        for wb in woken {
            crate::device_menu::reconnect(&wb);
        }
    }

    /// The device's Start page: a Start tab after its projects (the `+`
    /// list's Start an Analysis…), or the page alone when it has none.
    pub fn open_start(&self, host: &str) {
        let (list, front) = self
            .entries
            .with_untracked(|e| rules::start(e, host, next_id()));
        self.set_entries(list);
        self.show(front);
    }

    /// Replaces the list, when it changed.
    fn set_entries(&self, list: Vec<Entry>) {
        if self.entries.with_untracked(|e| *e != list) {
            self.entries.set(list);
        }
    }

    /// How many projects (not Start pages) are open on each device, with
    /// whether one needs attention (the device menu). Tracked.
    pub fn open_devices(&self) -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> = Vec::new();
        for e in self.entries.get().iter().filter(|e| !rules::is_start(e)) {
            match out.iter_mut().find(|(h, _)| *h == e.host) {
                Some((_, n)) => *n += 1,
                None => out.push((e.host.clone(), 1)),
            }
        }
        out
    }

    /// The open project `id`, as listed.
    fn entry(&self, id: u64) -> Option<Entry> {
        self.entries
            .with_untracked(|e| e.iter().find(|e| e.id == id).cloned())
    }

    /// Whether entry `id` is a Start page (or tab): opened with no folder
    /// (`crate::welcome::start_page`).
    pub fn is_start_entry(&self, id: u64) -> bool {
        self.entry(id).is_some_and(|e| rules::is_start(&e))
    }

    /// Whether `host` has projects open besides its Start page (tracked).
    pub fn has_projects(&self, host: &str) -> bool {
        self.entries.with(|e| rules::projects_on(e, host) > 0)
    }

    /// Opens `folder` on `host` as a project, or brings it forward when it
    /// is open; on a device showing its Start page, the project takes the
    /// page's place.
    pub fn open(&self, host: &str, folder: &str) {
        let opened = |e: &Entry| {
            e.folder.as_deref() == Some(folder)
                || self
                    .workbench(e.id)
                    .and_then(|w| w.project_path())
                    .as_deref()
                    == Some(folder)
        };
        // A project not open yet on a server Sandhill was uninstalled from
        // (or one under maintenance) would connect, and install Sandhill
        // there again: its page instead, where Connect does that on purpose
        // (question 445).
        let open_already = self
            .entries
            .with_untracked(|e| e.iter().any(|e| e.host == host && opened(e)));
        if !open_already && blocked(host) {
            welcome::show_device(host);
            return;
        }
        // Opened here, it is saved as any open project is, and no longer
        // kept once it closes.
        LEFT_OUT.with(|left| {
            left.borrow_mut()
                .retain(|p| !(p.host == host && p.path == folder))
        });
        let (list, front) = self
            .entries
            .with_untracked(|e| rules::open(e, host, folder, opened, next_id()));
        self.set_entries(list);
        self.show(front);
        self.wake(host);
    }

    /// The projects and the one in front, as saved for the next start
    /// (today's `places`): each project's folder, explored tables still
    /// only in Sandhill's storage left out. Tracked.
    fn places(&self) -> crate::settings::Places {
        let current = self.current.get();
        let mut places = crate::settings::Places::default();
        for entry in self.entries.get() {
            let wb = self.workbench(entry.id);
            let path = wb
                .as_ref()
                .and_then(|wb| wb.project.with(|p| p.as_ref().map(|p| p.path.clone())))
                .or_else(|| entry.folder.clone())
                .unwrap_or_default();
            if path.is_empty() || wb.as_ref().is_some_and(|wb| wb.quick_unkept()) {
                continue;
            }
            let place = crate::settings::Place {
                host: entry.host.clone(),
                path,
            };
            if current == Some(entry.id) {
                places.current = Some(place.clone());
            }
            places.tabs.push(place);
        }
        // Those left out at start on a server Sandhill was uninstalled from
        // (or under maintenance) stay saved, in their order, while the
        // server is still in the list (question 445): Recent lists them
        // first, and they reopen once Sandhill is back there, also when it
        // is put back during this session.
        let servers = crate::devices::devices().hosts();
        LEFT_OUT.with(|left| {
            for place in left.borrow().iter() {
                if servers.contains(&place.host) && !places.tabs.contains(place) {
                    places.tabs.push(place.clone());
                }
            }
        });
        places
    }

    /// Closes project `id`. With unsaved changes it doesn't: the project
    /// comes to the front with its save question. The last project closing
    /// leaves the window on the Start page. Whether it closed. Closing the
    /// window never closes projects one by one: it asks the quit question
    /// ([`close_pressed`]).
    pub fn close(&self, id: u64) -> bool {
        // A Start page alone on its device stays: there is nothing to close
        // (⌘W does nothing on it).
        if !self.entries.with_untracked(|e| rules::closes(e, id)) {
            return false;
        }
        // Unsaved files or running kernels: asked once (window.md, as
        // today's `close_tab`).
        let answered = self.close_answered.borrow_mut().remove(&id);
        if !answered
            && let Some(wb) = self.workbench(id)
            && let kernels = wb.project_kernels()
            && (wb.any_unsaved() || !kernels.is_empty())
        {
            self.show(id);
            self.ask_close(id, &wb, kernels);
            return false;
        }
        if let Some(wb) = self.workbench(id)
            && wb.any_unsaved()
        {
            self.show(id);
            // The first file with unsaved changes asks about them.
            if let Some(rel) = wb.unsaved_tabs().into_iter().next() {
                wb.show_tab(rel);
            }
            wb.close_file();
            return false;
        }
        // An explored table with something made asks whether to keep it.
        if let Some(wb) = self.workbench(id)
            && wb.quick_close_requested()
        {
            self.show(id);
            return false;
        }
        if let Some(wb) = self.workbench(id) {
            wb.side.data.close_all();
        }
        // In front: another project on its device comes forward, else one on
        // another device (question 441), else its device's Start page; the
        // last project closing leaves the window on the Start page (Welcome
        // came back before stage 2).
        let front = self.current.get_untracked() == Some(id);
        let (list, next) = {
            let used = self.last_used.borrow();
            self.entries.with_untracked(|e| {
                if front {
                    let (list, next) = rules::close(e, &used, id, next_id());
                    (list, Some(next))
                } else {
                    (e.iter().filter(|e| e.id != id).cloned().collect(), None)
                }
            })
        };
        self.set_entries(list);
        self.last_used.borrow_mut().remove(&id);
        self.waiting.borrow_mut().remove(&id);
        if let Some(next) = next {
            self.show(next);
        }
        true
    }

    /// "Close x?": Save and Close (or Close; kernels keep running), Save,
    /// Stop Kernels and Close (or Stop Kernels and Close) when kernels
    /// run, and Cancel (Juanjose's window.md; today's `close_tab`).
    fn ask_close(&self, id: u64, wb: &Workbench, kernels: Vec<String>) {
        let name = wb
            .project_path()
            .map(|p| crate::panes::files::names::base_name(&p).to_string())
            .unwrap_or_else(|| "project".into());
        let unsaved_files = wb.unsaved_tabs().len();
        let unsaved = unsaved_files > 0;
        let detail = [
            match unsaved_files {
                0 => None,
                1 => Some("1 unsaved file will be saved.".to_string()),
                n => Some(format!("{n} unsaved files will be saved.")),
            },
            match kernels.len() {
                0 => None,
                1 => Some("1 kernel is running.".to_string()),
                n => Some(format!("{n} kernels are running.")),
            },
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
        let (keep, stop) = if unsaved {
            ("Save and Close", "Save, Stop Kernels and Close")
        } else {
            ("Close", "Stop Kernels and Close")
        };
        let mut dialog = nsh_base::alert_dialog()
            .title(format!("Close {name}?"))
            .description(detail)
            .action("keep", keep);
        if !kernels.is_empty() {
            dialog = dialog.action("stop", stop);
        }
        let dialog = dialog.cancel("cancel", "Cancel");
        let (shell, project) = (self.clone(), wb.clone());
        self.close_asking.borrow_mut().insert(id);
        // The close request can come from a Welcome row that redraws
        // while the question is open.
        wb.task(async move {
            let wb = project;
            let answer = dialog.show().await.ok().and_then(|a| a.action);
            shell.close_asking.borrow_mut().remove(&id);
            let stop = match answer.as_deref() {
                Some("keep") => false,
                Some("stop") => true,
                _ => {
                    shell.close_after.borrow_mut().remove(&id);
                    return;
                }
            };
            let go_on = move |shell: Shell, wb: Workbench| {
                if stop && let Some(daemon) = wb.daemon() {
                    for session in kernels {
                        daemon.fire(sandhill_proto::Call::Shutdown { session });
                    }
                }
                shell.close_answered.borrow_mut().insert(id);
                let closed = shell.close(id);
                let after = shell.close_after.borrow_mut().remove(&id);
                if closed && let Some(after) = after {
                    after();
                }
            };
            if wb.any_unsaved() {
                let (s, w) = (shell.clone(), wb.clone());
                // Written: close; not written: the project stays, with
                // what the save said.
                wb.save_all_then(move |written| {
                    if written {
                        go_on(s, w);
                    }
                });
            } else {
                go_on(shell, wb);
            }
        });
    }
}

/// Closing the main window (its red button, File → Close Window ⇧⌘W): the
/// quit question at once, as ⌘Q asks it (stage 4 of
/// `docs/design/done/welcome-to-main-window-plan.md`). Its projects stay open
/// behind it, so the list saved for the next start is kept; Cancel leaves
/// everything as it was. Closing them one by one would rewrite that list
/// until it was empty.
pub fn close_pressed() {
    crate::quit::request();
}

/// What the main window opens with as Sandhill starts, and which is in
/// front ([`rules::reopen`]): the projects `saved` at the last quit (no
/// server Sandhill was uninstalled from or that is under maintenance;
/// waiting on one whose Connect automatically is off), then `folder`.
pub fn at_start(saved: &crate::settings::Places, folder: Option<&str>) -> (Vec<Opening>, usize) {
    let devices = crate::devices::devices();
    let auto = devices.auto_connect.get_untracked();
    // Those left out stay saved for the next start (question 445).
    let left: Vec<crate::settings::Place> = saved
        .tabs
        .iter()
        .filter(|p| blocked(&p.host))
        .cloned()
        .collect();
    LEFT_OUT.with(|l| *l.borrow_mut() = left);
    rules::reopen(saved, folder, &auto, blocked)
}

/// A server not to be connected by itself: Sandhill was uninstalled from
/// it, or it is under maintenance. This Mac never is.
fn blocked(host: &str) -> bool {
    host != sandhill_link::LOCAL && crate::devices::devices().resources.blocked(host)
}

/// Opens a project in the main window, opening the window when it isn't
/// (`open_in_main`).
pub fn open_project(host: &str, folder: &str) {
    match Shell::current_shell() {
        Some(shell) => {
            shell.open(host, folder);
            let window = shell.window.borrow().clone();
            if let Some(window) = window {
                window.focus();
            }
        }
        None => {
            PENDING.with(|p| {
                p.borrow_mut()
                    .push((host.to_string(), Some(folder.to_string())))
            });
            desktop::open_window(window_spec(Vec::new(), 0));
        }
    }
}

/// The main window as it opens: at launch (`lib.rs`), and whenever a
/// project opens while it isn't open. `tabs` are what it opens with, `front`
/// the one in front (`main_window`). nsh 0.7 shows only windows the app
/// opens itself, so the launch window is opened this way too, with the
/// glass the app's options gave it before. The first time, it opens at a
/// 13-inch MacBook Air's screen size, centred and never larger than the
/// screen; after that where it was left, as big as it was (Juanjose,
/// 2026-11-28, question 357; it opened maximized before). nsh keeps the
/// place in its storage, under the window's id.
pub fn window_spec(tabs: Vec<Opening>, front: usize) -> desktop::Window {
    let mut attributes = WindowAttributes::default();
    attributes.transparent = Some(crate::look::glass_on());
    let (width, height) = crate::screens::preferred()
        .map(|d| {
            crate::layout::opening_size((
                d.visible_bounds.size.width.0,
                d.visible_bounds.size.height.0,
            ))
        })
        .unwrap_or(crate::layout::FIRST_WINDOW);
    crate::screens::place(
        desktop::window()
            .id("main")
            .title("Sandhill")
            .default_size(size(px(width), px(height)))
            .default_position(WindowPosition::Center)
            .restore_bounds(true)
            .attributes(attributes)
            .content(move || main_window(tabs.clone(), front)),
    )
}

/// Brings the main window forward, un-minimized, when it is open (a Dock
/// click, `lib.rs`). Whether it was.
pub fn focus_main() -> bool {
    let window = Shell::current_shell().and_then(|shell| shell.window.borrow().clone());
    match window {
        Some(window) => {
            // `show` restores it when minimized; `focus` brings it in front.
            window.show();
            window.focus();
            true
        }
        None => false,
    }
}

/// Closes `wb`'s project (Close Project, the capsule's ×, the check aid).
pub fn close_project(wb: &Workbench) -> bool {
    match Shell::current_shell() {
        Some(shell) => match shell.id_of(wb) {
            Some(id) => shell.close(id),
            None => true,
        },
        None => true,
    }
}

/// Closes `wb`'s project, then does `after` once it has closed: at once,
/// or after the close question was answered (today's `ask_close_tab_then`).
/// Whether it closed at once.
pub fn close_project_then(wb: &Workbench, after: impl FnOnce() + 'static) -> bool {
    let Some(shell) = Shell::current_shell() else {
        after();
        return true;
    };
    let Some(id) = shell.id_of(wb) else {
        after();
        return true;
    };
    shell.close_after.borrow_mut().insert(id, Box::new(after));
    let closed = shell.close(id);
    let after = shell.close_after.borrow_mut().remove(&id);
    match after {
        Some(after) if closed => after(),
        // Resumed once the close question is answered; any other question
        // (an explored table's Keep) has nothing to resume from.
        Some(after) if shell.close_asking.borrow().contains(&id) => {
            shell.close_after.borrow_mut().insert(id, after);
        }
        _ => {}
    }
    closed
}

/// Closes `wb`'s project without the close question, as today's
/// `close_tab` (an explored table that has just asked whether to keep its
/// work); unsaved files still ask.
pub fn close_project_unasked(wb: &Workbench) -> bool {
    match Shell::current_shell() {
        Some(shell) => match shell.id_of(wb) {
            Some(id) => {
                shell.close_answered.borrow_mut().insert(id);
                shell.close(id)
            }
            None => true,
        },
        None => true,
    }
}

/// The main window's root. `tabs` are what it opens with ([`at_start`]),
/// `front` the one in front, then the projects asked for while it wasn't
/// open, the last of them in front; with none, This Mac's Start page
/// (`crate::welcome::start_page`), where Open Folder… and Recent open one.
pub fn main_window(tabs: Vec<Opening>, front: usize) -> impl IntoElement {
    let shell = Shell {
        entries: signal(Vec::new()),
        current: signal(None),
        tick: signal(0),
        device_menu: signal(false),
        device_menu_at_main: signal(false),
        plus: signal(false),
        workbenches: Rc::default(),
        last_used: Rc::default(),
        clock: Rc::default(),
        window: Rc::default(),
        close_answered: Rc::default(),
        close_after: Rc::default(),
        close_asking: Rc::default(),
        waiting: Rc::default(),
    };
    let (mut tabs, mut front) = (tabs, front);
    for (host, folder) in PENDING.with(|p| p.take()) {
        front = tabs.len();
        tabs.push(Opening {
            host,
            folder,
            waiting: false,
        });
    }
    if tabs.is_empty() {
        tabs.push(Opening::start_page());
    }
    let mut entries = Vec::new();
    let mut front_id = None;
    for (at, tab) in tabs.into_iter().enumerate() {
        let id = next_id();
        if tab.waiting {
            shell.waiting.borrow_mut().insert(id);
        }
        if at == front {
            front_id = Some(id);
        }
        entries.push(Entry {
            id,
            host: tab.host,
            folder: tab.folder,
        });
    }
    let front_id = front_id.unwrap_or(entries[0].id);
    shell.entries.set(entries);
    // Only the one in front is shown: the others keep their order, as
    // used before it.
    shell.show(front_id);
    SHELL.with(|s| *s.borrow_mut() = Some(shell.clone()));
    // Keep the saved list current, and keep the last open projects when
    // quitting (the windows closing don't rewrite it): they reopen at the
    // next start, first in Recent.
    let saver = shell.clone();
    let saved: Rc<RefCell<Option<crate::settings::Places>>> = Rc::default();
    effect(move || {
        let _ = saver.tick.get();
        let places = saver.places();
        if crate::quit::quitting() || saved.borrow().as_ref() == Some(&places) {
            return;
        }
        crate::settings::save_windows(std::slice::from_ref(&places));
        *saved.borrow_mut() = Some(places);
    });
    provide_context(shell.clone());
    // Code blocks in rendered Markdown take the editor's colours.
    provide_context(crate::editor::code_highlighter());
    // Find's keys act on the project in front.
    let front = shell.clone();
    crate::editor::find::bind_keys(move || front.front().map(|wb| wb.find.clone()));

    // The title bar is Sandhill's own: AppKit's is hidden, the traffic
    // lights 12 from the left and centred on the title bar's capsules, as
    // much room above as below (Juanjose, 2026-11-28).
    let mut bar = TitleBarOptions::default();
    bar.style = TitleBarStyle::Hidden;
    bar.height = Some(px(look::TITLE_BAR));
    // The buttons are 14 points high: their middle on the bar's.
    bar.controls_offset = Some(point(px(12.0), px(look::TITLE_AREA / 2.0 - 7.0)));
    let mut attributes = WindowAttributes::default();
    attributes.title_bar = Some(bar);
    attributes.min_size = Some(Some(size(px(720.0), px(480.0))));
    // Closing the window asks the quit question at once; it stays open
    // behind it ([`close_pressed`]).
    attributes.close_on_press = Some(false);
    let this_window = desktop::current_window();
    crate::screens::follow(&this_window);
    this_window.set(attributes);
    *shell.window.borrow_mut() = Some(this_window.clone());
    this_window.on_close_press(|_| close_pressed());
    cleanup(|| SHELL.with(|s| *s.borrow_mut() = None));

    // The menus act on the project in front.
    crate::menus::bind_main_keys(&shell);
    crate::glass::follow();
    crate::quit::install();

    let p = palette();
    // The app's list of devices: the Start page's Recent, the `+` list and
    // the This Mac menu's devices read it.
    crate::devices::devices().start();
    let body_shell = shell.clone();
    let [row_menu, cards, chooser] = crate::welcome::start_page::overlays();
    // Where the keyboard focus is, for the data explorer's Edit menu items.
    let root = element_ref();
    crate::panes::side::data::follow_window_focus(root);
    view()
        .element_ref(&root)
        .size_full()
        .bg(look::wall)
        .text_color(p.text)
        .font_family(look::UI_FONT)
        // General's Ligatures, which every code text inherits.
        .inline_style(look::code_ligatures_style)
        .text_size(move || px(look::body()))
        .line_height(look::interface_line())
        // Folders dragged from Finder anywhere on the window open as
        // projects on this Mac (the Start page also takes tables).
        .on_file_drop(|e: &FileDropEvent| crate::welcome::start_page::dropped_on_window(&e.uris))
        .child(crate::screens::title_drag_owner())
        .child(each(
            move || body_shell.entries.get(),
            |e: &Entry| e.id,
            move |entry, _| project_body(&shell, entry.get_untracked()),
        ))
        // The Start page's menus, cards and chooser, from wherever asked.
        .child(row_menu)
        .child(cards)
        .child(chooser)
        .child(crate::quit::card())
}

/// One project's body, made once and kept while it is open; shown while
/// it is in front.
fn project_body(shell: &Shell, entry: Entry) -> View {
    let wb = Workbench::new(entry.host.clone());
    provide_context(wb.clone());
    *wb.window.borrow_mut() = shell.window.borrow().clone();
    shell.workbenches.borrow_mut().insert(entry.id, wb.clone());
    let gone = (shell.clone(), entry.id);
    cleanup(move || {
        gone.0.workbenches.borrow_mut().remove(&gone.1);
    });
    welcome::project_window_opened(&wb);
    let current = shell.current;
    let id = entry.id;
    let body = view()
        .absolute()
        .inset_0()
        .style_when(move || current.get() != Some(id), |s| s.hidden())
        // Projects behind the one in front are not read out either.
        .accessibility_elements_hidden(move || current.get() != Some(id));
    if rules::is_start(&entry) {
        // A device's Start page (or tab): no project and no link of its
        // own; its workbench follows the app's list of devices' link to the
        // device, which its This Mac menu acts on (stage 3 of
        // `docs/design/done/welcome-to-main-window-plan.md`). Drawn while in
        // front: the Start page's view is one for the app.
        wb.follow_list();
        crate::checks::start(&wb);
        shell.tick.update(|t| *t += 1);
        let (start_shell, start_wb) = (shell.clone(), wb.clone());
        return body.child(when(
            move || current.get() == Some(id),
            move || crate::welcome::start_page::page(&start_shell, &start_wb),
        ));
    }
    wb.bottom.bind(&wb);
    wb.side.bind(&wb);
    // The editor: Tab's completion, and the completion list's badges and
    // documentation panel for this project's editors.
    crate::editor::keys::bind(&wb);
    provide_context(crate::editor::popups::completion_look(&wb));
    // A template's blanks: Tab, Shift+Tab and Escape while they are walked.
    provide_context(crate::editor::language::blanks::walk_keys(
        wb.language.signature.clone(),
    ));
    // Reopened at start on a server whose Connect automatically is off: it
    // waits, not connected (question 435).
    match entry.folder.clone() {
        Some(folder) if shell.waiting.borrow().contains(&entry.id) => wb.wait(folder),
        folder => wb.connect(folder),
    }
    crate::checks::start(&wb);
    shell.tick.update(|t| *t += 1);
    body.child(crate::window::project_view(&wb).absolute().inset_0())
}

/// Whether `wb` is a Start page's (or tab's): its entry was opened with no
/// folder.
pub fn is_start(wb: &Workbench) -> bool {
    Shell::current_shell()
        .and_then(|shell| shell.id_of(wb).and_then(|id| shell.entry(id)))
        .is_some_and(|e| rules::is_start(&e))
}

/// Closes `wb`'s Start tab, when it stands beside its device's projects
/// (⌘W); alone, the Start page stays.
pub fn close_start(wb: &Workbench) {
    if let Some(shell) = Shell::current_shell()
        && let Some(id) = shell.id_of(wb)
        && shell.is_start_entry(id)
    {
        shell.close(id);
    }
}

// ---- The title bar's middle ---------------------------------------------

/// The device capsule's fixed parts, besides its name: its padding, the
/// logo, the connection dot and the gap between them.
fn device_capsule_parts() -> f32 {
    2.0 * look::GAP_8 + look::icon() + look::icon_gap() + DEVICE_DOT
}

/// The connection dot's size.
const DEVICE_DOT: f32 = 7.0;

/// The room the device capsule has in the title bar's part over a left
/// column `over_left` wide: what its window buttons, the sidebar button,
/// the gap after it and the room before the column's edge leave
/// (`window::title_left_block`).
fn device_room(over_left: f32) -> f32 {
    over_left
        - (look::TITLE_BAR_LEFT
            + look::control_card()
            + look::GAP_6
            + crate::window::DEVICE_TO_LINE)
}

/// Whether the device's name fits beside its logo and dot: room for a few
/// letters. Narrower, only the logo and the dot show; the tooltip still
/// names the device.
pub fn device_name_fits(over_left: f32) -> bool {
    device_room(over_left) - device_capsule_parts() - look::icon_gap() >= 2.0 * look::small()
}

/// Whether the device capsule fits at all, its logo and dot whole, between
/// the sidebar button and the column's edge. Only a window at its narrowest with both side columns
/// shown makes the left column narrower than that (154 points in a
/// 720-point window, the sides giving way together): the capsule then
/// steps aside rather than be cut off, as it does with the left column
/// hidden.
pub fn device_fits(over_left: f32) -> bool {
    device_room(over_left) >= device_capsule_parts()
}

/// The device capsule: the device's logo, its name and the connection dot,
/// with a dot when a project on another device needs attention; its menu
/// switches devices and lists the device's kernels. It stands over the
/// left column, `over_left` wide (`window::title_left`), at its end against
/// the column's edge: short of room it cuts its name short, then leaves it
/// out, then steps aside when even its logo and dot don't fit
/// ([`device_fits`]); hidden so, or with the left column, its menu and a
/// resource's details close, unless the ☰ menu opened them.
pub fn device_capsule(wb: &Workbench, over_left: Memo<Option<f32>>) -> AnyElement {
    let p = palette();
    let Some(shell) = Shell::current_shell() else {
        return view().into_element();
    };
    {
        let (shell, wb) = (shell.clone(), wb.clone());
        effect(move || {
            if over_left.get().is_some_and(device_fits) {
                return;
            }
            untracked(|| {
                if shell.current.get() != shell.id_of(&wb) || shell.device_menu_at_main.get() {
                    return;
                }
                if shell.device_menu.get() {
                    shell.device_menu.set(false);
                }
                if wb.device.resource.get().is_some() {
                    wb.device.resource.set(None);
                }
            });
        });
    }
    let name_shown = move || over_left.get().is_some_and(device_name_fits);
    let fits = move || over_left.get().is_some_and(device_fits);
    let link = wb.link;
    let host = wb.host.clone();
    let name = host_label(&host);
    // The system the daemon reports, as today's `DeviceSystem::icon`: a
    // drawn Mac, Tux, else this Mac's own system or a server.
    let system = wb.system;
    let mark_host = host.clone();
    let mark = move || device_mark(&mark_host, &system.get());
    let toggle = shell.clone();
    let menu_shell = shell.clone();
    let menu_wb = wb.clone();
    let anchor = element_ref();
    let menu_anchor = anchor;
    view()
        .relative()
        .flex_row()
        .flex_shrink(1.0)
        .min_w(px(0.0))
        .style_when(move || !fits(), |s| s.hidden())
        .child(
            look::capsule(look::title_capsule())
                .element_ref(&anchor)
                .max_w(px(180.0))
                .min_w(px(0.0))
                .flex_shrink(1.0)
                .overflow_hidden()
                .px(px(look::GAP_8))
                .gap(move || px(look::icon_gap()))
                .cursor_pointer()
                .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
                .test_id("device-capsule")
                .tooltip(look::tip(&format!("{name}: {host}")))
                .on_press(move || {
                    toggle.device_menu_at_main.set(false);
                    toggle.device_menu.update(|o| *o = !*o)
                })
                .child(
                    view()
                        .flex_none()
                        .child(dynamic(move || icon(mark(), look::icon, p.text))),
                )
                .child(
                    text(name)
                        .text_size(move || px(look::small()))
                        .number_of_lines(1)
                        .flex_shrink(1.0)
                        .min_w(px(0.0))
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .test_id("device-name")
                        .style_when(move || !name_shown(), |s| s.hidden()),
                )
                .child(
                    view()
                        .size(px(DEVICE_DOT))
                        .flex_none()
                        .rounded_full()
                        .bg(move || match link.get() {
                            Link::Ready => p.ok,
                            Link::Connecting => p.busy,
                            Link::Failed(_) => p.err,
                        }),
                )
                .relative()
                .child(crate::device_menu::attention_dot(&shell, &host)),
        )
        .child(device_menu_overlay(
            &menu_shell,
            &menu_wb,
            menu_anchor,
            Align::Start,
            false,
        ))
        .into_element()
}

/// The device menu over the panes, below `anchor` (the device capsule, or
/// with `at_main` the ☰ button, which the ☰ menu's device row opens it
/// under), closed by a press outside it or Escape; and a resource's
/// details in its place. Each shows only where it was opened from.
pub fn device_menu_overlay(
    shell: &Shell,
    wb: &Workbench,
    anchor: ElementRef,
    align: Align,
    at_main: bool,
) -> AnyElement {
    let (open, from) = (shell.device_menu, shell.device_menu_at_main);
    let here = move || from.get() == at_main;
    let (menu_shell, menu_wb) = (shell.clone(), wb.clone());
    // Takes no room where it is: the menu and details float over the panes.
    view()
        .absolute()
        .child(crate::device_menu::details(wb, anchor, align, here))
        .child(when(
            move || open.get() && here(),
            move || {
                let close = menu_shell.device_menu;
                overlay()
                    .anchor(&anchor)
                    .placement(Placement::Bottom)
                    .align(align)
                    .offset(px(look::GAP_4))
                    .on_press_outside(move |_: &Point<Points>| close.set(false))
                    .child(device_menu(&menu_shell, &menu_wb))
            },
        ))
        .into_element()
}

/// Opens the device menu as the ☰ menu's device row does: under the ☰
/// button.
pub fn open_device_menu_at_main(shell: &Shell) {
    batch(|| {
        shell.device_menu_at_main.set(true);
        shell.device_menu.set(true);
    });
}

/// The device capsule's logo for the system `kind` its daemon reports
/// (today's `DeviceSystem::icon`, Juanjose, 2026-11-23): never Apple's logo.
pub(crate) fn device_mark(host: &str, kind: &str) -> &'static str {
    let kind = if kind.is_empty() && host == sandhill_link::LOCAL {
        std::env::consts::OS
    } else {
        kind
    };
    match kind {
        "macos" => "device.mac",
        "linux" => "device.linux",
        _ if host == sandhill_link::LOCAL => "device.mac",
        _ => "device.server",
    }
}

/// The device capsule's menu (`device_menu.rs`): the devices with open
/// projects, Open on Another Device…, this device's usage, connection and
/// kernels, and its actions.
fn device_menu(shell: &Shell, wb: &Workbench) -> View {
    crate::device_menu::menu(shell, wb)
}

/// The capsules of `wb`'s device: its projects and its Start tab (stage 3
/// of `docs/design/done/welcome-to-main-window-plan.md`), then the `+` that opens
/// the `+` list (`render_project_tabs`).
pub fn project_capsules(wb: &Workbench) -> AnyElement {
    let Some(shell) = Shell::current_shell() else {
        return view().into_element();
    };
    let host = wb.host.clone();
    let row_shell = shell.clone();
    let (plus, anchor) = (shell.plus, element_ref());
    // The list shows under the `+` of the title bar in front only.
    let here = {
        let (shell, wb) = (shell.clone(), wb.clone());
        move || shell.current.get().is_some() && shell.current.get() == shell.id_of(&wb)
    };
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_4))
        .min_w(px(0.0))
        // The open files give way first when the title bar is crowded
        // (`window::document_tabs`); the capsules and + keep their size.
        .flex_shrink(1.0)
        .child(dynamic(move || {
            let _ = row_shell.tick.get();
            let current = row_shell.current.get();
            let entries: Vec<Entry> = row_shell
                .entries
                .get()
                .into_iter()
                .filter(|e| e.host == host)
                .collect();
            let mut row = view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .flex_shrink(1.0);
            for entry in entries {
                let picked = current == Some(entry.id);
                if rules::is_start(&entry) {
                    row = row.child(start_capsule(&row_shell, entry.id, picked));
                    continue;
                }
                row = row.child(project_capsule(&row_shell, &entry, picked));
                // The project in front's open files are tabs of their own
                // after its capsule (Juanjose's design for the window,
                // 2026-11-28; they were inside it).
                if picked && let Some(wb) = row_shell.workbench(entry.id) {
                    row = row.child(crate::window::document_tabs(&wb, true));
                }
            }
            row
        }))
        // A round title-bar button like the others (it was 22 wide).
        .child(
            look::icon_button("add", true, move || plus.get())
                .element_ref(&anchor)
                .test_id("new-project")
                .tooltip(look::tip("Open a project"))
                .on_press(move || plus.update(|o| *o = !*o)),
        )
        .child(crate::welcome::plus_list::list(
            &shell, &wb.host, anchor, here,
        ))
        .into_element()
}

/// The Start tab beside the device's projects (question 433): the house and
/// "Start", picked while in front, with its × (which goes back to the
/// project used last).
fn start_capsule(shell: &Shell, id: u64, picked: bool) -> View {
    let p = palette();
    let (show, close) = (shell.clone(), shell.clone());
    let mut pill = look::capsule(look::title_capsule())
        .flex_none()
        .gap(px(look::GAP_2))
        .pl(px(look::EDGE))
        .pr(px(look::GAP))
        .cursor_pointer()
        .test_id("start-capsule")
        .tooltip(look::tip("Start an Analysis, Recent and Open Folder…"))
        .on_press(move || show.show(id))
        .child(
            view()
                .size(move || px(look::icon()))
                .flex_none()
                .items_center()
                .justify_center()
                .child(icon(
                    "welcome",
                    look::icon,
                    if picked { p.text } else { p.muted },
                )),
        )
        .child(
            text("Start")
                .text_size(move || px(look::small()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if picked { p.text } else { p.muted })
                .ml(move || px(look::icon_gap() - look::GAP_2))
                .number_of_lines(1),
        );
    if picked {
        pill = pill.child(
            tab_close_circle()
                .test_id("close-start")
                .tooltip(look::tip("Close"))
                .on_press(move || {
                    close.close(id);
                }),
        );
    }
    pill
}

/// One project's capsule: its icon, its name, and for the project in front
/// its close button (its files follow as tabs of their own); others show
/// their files as small icons, and their close button takes the icon's
/// place under the pointer.
fn project_capsule(shell: &Shell, entry: &Entry, picked: bool) -> View {
    let p = palette();
    let wb = shell.workbench(entry.id);
    let path = wb
        .as_ref()
        .and_then(|w| w.project_path())
        .or_else(|| entry.folder.clone())
        .unwrap_or_default();
    let name = wb
        .as_ref()
        .and_then(|w| w.project.with(|p| p.as_ref().map(|p| p.name.clone())))
        .unwrap_or_else(|| {
            if path.is_empty() {
                host_label(&entry.host)
            } else {
                welcome::base_name(&path).to_string()
            }
        });
    let tip = format!("{}: {path}", host_label(&entry.host));
    let project_icon = crate::welcome::project_icon(&entry.host, &path);
    let id = entry.id;
    let (show, close) = (shell.clone(), shell.clone());
    let close_button = tab_close_circle()
        .test_id(&format!("close-project-{}", welcome::base_name(&path)))
        .tooltip(look::tip("Close project"))
        .on_press(move || {
            close.close(id);
        });
    let mut picture_el = picture(&project_icon, look::icon);
    if !picked {
        picture_el = picture_el.group_hover_named("capsule", |s| s.opacity(0.0));
    }
    let lead = view()
        .relative()
        .test_id("capsule-picture")
        .size(move || px(look::icon()))
        .flex_none()
        .items_center()
        .justify_center()
        .child(picture_el);
    // Named, so the close circle (a group of its own, for its cross)
    // still shows under the pointer anywhere on the capsule.
    let mut pill = look::capsule(look::title_capsule())
        .group_named("capsule")
        .flex_none()
        .gap(px(look::GAP_2))
        .pl(px(look::EDGE))
        .pr(px(look::GAP))
        .cursor_pointer()
        .test_id(&format!("project-capsule-{}", welcome::base_name(&path)))
        .tooltip(look::tip(&tip))
        .on_press(move || show.show(id));
    if picked {
        pill = pill.child(lead);
    } else {
        // Under the pointer the close button takes the icon's place.
        pill = pill.child(
            lead.child(
                close_button
                    .clone()
                    .absolute()
                    .top(move || px((look::icon() - 16.0) / 2.0))
                    .left(move || px((look::icon() - 16.0) / 2.0))
                    .opacity(0.0)
                    .group_hover_named("capsule", |s| s.opacity(1.0)),
            ),
        );
    }
    pill = pill.child(
        text(name)
            .text_size(move || px(look::small()))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if picked { p.text } else { p.muted })
            // The icon gap from its picture, with the capsule's own gap.
            .ml(move || px(look::icon_gap() - look::GAP_2))
            .max_w(px(180.0))
            .number_of_lines(1),
    );
    if picked {
        pill = pill.child(close_button);
    } else if let Some(wb) = wb {
        // Another project's files, as small icons inside its capsule.
        pill = pill.child(crate::window::document_tabs(&wb, false));
    }
    pill
}

/// A 16 px round close button with a muted cross.
fn tab_close_circle() -> View {
    let p = palette();
    view()
        .size(px(16.0))
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .group()
        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
        .child(look::close_cross())
}

#[cfg(test)]
mod tests {
    use super::{Entry, device_fits, device_mark, device_name_fits};
    use crate::layout::{LEFT_MIN, LEFT_SHARE, RIGHT_SHARE, column_widths};

    #[test]
    fn the_device_capsule_fits_before_the_divider_or_steps_aside() {
        // At whatever Interface size the settings hold (the exact points
        // at the default size are the window test's): the name shows only
        // where the logo and dot fit too; once it fits, it fits wider; at
        // the left column's narrowest the logo and dot always fit, and at
        // its first width the name does.
        let mut fitted = false;
        for x in 0..600 {
            let x = x as f32;
            assert!(!device_name_fits(x) || device_fits(x), "{x}");
            assert!(!fitted || device_fits(x), "{x}");
            fitted = device_fits(x);
        }
        assert!(device_fits(LEFT_MIN));
        let (first, _, _) = column_widths(1470.0, true, true, true, LEFT_SHARE, RIGHT_SHARE);
        assert!(device_name_fits(first));
        // A window at its narrowest, 720 points, with both side columns:
        // the sides give way together, the left column below its
        // narrowest (154 points), where at the default size even the logo
        // and dot don't fit (`tests/window_frame.rs`).
        let (narrow, _, _) = column_widths(720.0, true, true, true, LEFT_SHARE, RIGHT_SHARE);
        assert_eq!(narrow, 154.0);
        assert!(narrow < LEFT_MIN);
    }

    #[test]
    fn entries_compare_by_value() {
        let a = Entry {
            id: 1,
            host: "local".into(),
            folder: Some("/a".into()),
        };
        assert_eq!(a.clone(), a);
    }

    #[test]
    fn device_marks_follow_the_reported_system_as_todays() {
        assert_eq!(device_mark("lab", "linux"), "device.linux");
        assert_eq!(device_mark("lab", "macos"), "device.mac");
        assert_eq!(device_mark("lab", ""), "device.server");
        assert_eq!(device_mark(sandhill_link::LOCAL, ""), "device.mac");
    }
}
