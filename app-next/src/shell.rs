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

use nsh_core::desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes, WindowMode};
use nsh_core::element::desktop::{self, WindowRef};
use nsh_core::prelude::*;

use crate::icons::{icon, picture};
use crate::look::{self, palette};
use crate::welcome::{self, host_label};
use crate::workbench::{Link, Workbench};

/// An open project: its device, and the folder it was opened with (`None`
/// for an empty project, as a launch without a folder makes).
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
}

thread_local! {
    static SHELL: RefCell<Option<Shell>> = const { RefCell::new(None) };
    /// Projects asked for before the main window was made.
    static PENDING: RefCell<Vec<(String, Option<String>)>> = const { RefCell::new(Vec::new()) };
    /// The project to bring to the front once the projects of the last
    /// quit have opened (`restore_spec`).
    static RESTORE_FRONT: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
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
        self.current.set(Some(id));
    }

    /// The project last in front on `host`, or any open there.
    fn recent_on(&self, host: Option<&str>) -> Option<u64> {
        let used = self.last_used.borrow();
        self.entries.with_untracked(|e| {
            e.iter()
                .filter(|e| host.is_none_or(|h| e.host == h))
                .max_by_key(|e| used.get(&e.id).copied().unwrap_or(0))
                .map(|e| e.id)
        })
    }

    /// Choosing a device in its menu: its project used last comes back.
    pub fn show_device(&self, host: &str) {
        if let Some(id) = self.recent_on(Some(host)) {
            self.show(id);
        }
    }

    /// The devices with open projects, with how many (the device menu).
    pub fn open_devices(&self) -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> = Vec::new();
        for e in self.entries.get() {
            match out.iter_mut().find(|(h, _)| *h == e.host) {
                Some((_, n)) => *n += 1,
                None => out.push((e.host, 1)),
            }
        }
        out
    }

    /// Opens `folder` on `host` as a project, or brings it forward when it
    /// is open. An empty project in front takes the folder instead.
    pub fn open(&self, host: &str, folder: &str) {
        let existing = self.entries.with_untracked(|e| {
            e.iter()
                .find(|e| {
                    e.host == host
                        && (e.folder.as_deref() == Some(folder)
                            || self
                                .workbench(e.id)
                                .and_then(|w| w.project_path())
                                .as_deref()
                                == Some(folder))
                })
                .map(|e| e.id)
        });
        if let Some(id) = existing {
            self.show(id);
            return;
        }
        let id = next_id();
        self.entries.update(|e| {
            e.push(Entry {
                id,
                host: host.to_string(),
                folder: Some(folder.to_string()),
            })
        });
        self.show(id);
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
        places
    }

    /// Closes project `id`. With unsaved changes it doesn't: the project
    /// comes to the front with its save question. The last project closing
    /// closes the window and brings Welcome back. Whether it closed.
    pub fn close(&self, id: u64) -> bool {
        self.close_then(id, false)
    }

    /// [`Shell::close`]; `all` goes on closing the others once this one's
    /// question is answered (closing the window).
    fn close_then(&self, id: u64, all: bool) -> bool {
        // Unsaved files or running kernels: asked once (window.md, as
        // today's `close_tab`).
        let answered = self.close_answered.borrow_mut().remove(&id);
        if !answered
            && let Some(wb) = self.workbench(id)
            && let kernels = wb.project_kernels()
            && (wb.dirty.get_untracked() || !kernels.is_empty())
        {
            self.show(id);
            self.ask_close(id, &wb, kernels, all);
            return false;
        }
        if let Some(wb) = self.workbench(id)
            && wb.dirty.get_untracked()
        {
            self.show(id);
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
        let host = self
            .entries
            .with_untracked(|e| e.iter().find(|e| e.id == id).map(|e| e.host.clone()));
        self.entries.update(|e| e.retain(|e| e.id != id));
        self.last_used.borrow_mut().remove(&id);
        if self.current.get_untracked() == Some(id) {
            // Another project on the same device, else on any.
            let next = self
                .recent_on(host.as_deref())
                .or_else(|| self.recent_on(None));
            match next {
                Some(next) => self.show(next),
                None => self.current.set(None),
            }
        }
        if self.entries.with_untracked(Vec::is_empty) {
            self.close_window();
        }
        true
    }

    /// Closing the window: every project closes, asking first about
    /// unsaved changes; then Welcome comes back.
    pub fn close_all(&self) -> bool {
        let ids: Vec<u64> = self
            .entries
            .with_untracked(|e| e.iter().map(|e| e.id).collect());
        for id in ids {
            if !self.close_then(id, true) {
                return false;
            }
        }
        true
    }

    /// "Close x?": Save and Close (or Close; kernels keep running), Save,
    /// Stop Kernels and Close (or Stop Kernels and Close) when kernels
    /// run, and Cancel (Juanjose's window.md; today's `close_tab`).
    fn ask_close(&self, id: u64, wb: &Workbench, kernels: Vec<String>, all: bool) {
        let name = wb
            .project_path()
            .map(|p| crate::panes::files::names::base_name(&p).to_string())
            .unwrap_or_else(|| "project".into());
        let unsaved = wb.dirty.get_untracked();
        let detail = [
            unsaved.then(|| "1 unsaved file will be saved.".to_string()),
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
        let (shell, wb) = (self.clone(), wb.clone());
        self.close_asking.borrow_mut().insert(id);
        spawn(async move {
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
                let closed = shell.close_then(id, all);
                let after = shell.close_after.borrow_mut().remove(&id);
                if closed && let Some(after) = after {
                    after();
                }
                if closed && all {
                    shell.close_all();
                }
            };
            if wb.dirty.get_untracked() {
                let (s, w) = (shell.clone(), wb.clone());
                // Written: close; not written: the project stays, with
                // what the save said.
                wb.save_then(move |written| {
                    if written {
                        go_on(s, w);
                    }
                });
            } else {
                go_on(shell, wb);
            }
        });
    }

    fn close_window(&self) {
        let window = self.window.borrow().clone();
        SHELL.with(|s| *s.borrow_mut() = None);
        welcome::show();
        if let Some(window) = window {
            window.close();
        }
    }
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
            desktop::open_window(window_spec(None));
        }
    }
}

/// The main window as it opens: at launch with a folder (`lib.rs`) and
/// whenever a project opens while it isn't open. `first` is the project it
/// opens with (`main_window`). nsh 0.7 shows only windows the app opens
/// itself, so the launch window is opened this way too, with the glass the
/// app's options gave it before.
pub fn window_spec(first: Option<(String, Option<String>)>) -> desktop::Window {
    let mut attributes = WindowAttributes::default();
    attributes.transparent = Some(crate::look::glass_on());
    crate::screens::place(
        desktop::window()
            .id("main")
            .title("Sandhill Next")
            .default_size(size(px(1200.0), px(800.0)))
            .attributes(attributes)
            .content(move || main_window(first.clone())),
    )
}

/// The main window at launch with the projects open at the last quit
/// (`gpui-windows.json`, either app's), the one in front last shown.
pub fn restore_spec(places: crate::settings::Places) -> desktop::Window {
    PENDING.with(|p| {
        p.borrow_mut().extend(
            places
                .tabs
                .into_iter()
                .map(|place| (place.host, Some(place.path))),
        )
    });
    RESTORE_FRONT.with(|f| *f.borrow_mut() = places.current.map(|p| (p.host, p.path)));
    window_spec(None)
}

/// Brings the main window forward, un-minimized, when it is open (a Dock
/// click, `lib.rs`). Whether it was.
pub fn focus_main() -> bool {
    let window = Shell::current_shell().and_then(|shell| shell.window.borrow().clone());
    match window {
        Some(window) => {
            window.focus();
            true
        }
        None => false,
    }
}

/// File → Open Folder…'s answer: into the empty project in front, else a
/// new project.
pub fn open_from_menu(wb: &Workbench, folder: String) {
    if wb.project.with_untracked(Option::is_none) {
        wb.open_project(folder);
        return;
    }
    open_project(&wb.host, &folder);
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

/// The main window's root. `first` is the project it opens with (the
/// folder on the command line); without one, an empty project, so File →
/// Open Folder… has somewhere to open (as phase 1's window had).
pub fn main_window(first: Option<(String, Option<String>)>) -> impl IntoElement {
    let shell = Shell {
        entries: signal(Vec::new()),
        current: signal(None),
        tick: signal(0),
        device_menu: signal(false),
        workbenches: Rc::default(),
        last_used: Rc::default(),
        clock: Rc::default(),
        window: Rc::default(),
        close_answered: Rc::default(),
        close_after: Rc::default(),
        close_asking: Rc::default(),
    };
    let mut pending: Vec<(String, Option<String>)> = PENDING.with(|p| p.take());
    if let Some(first) = first {
        pending.insert(0, first);
    }
    if pending.is_empty() {
        pending.push((sandhill_link::LOCAL.to_string(), None));
    }
    let front = RESTORE_FRONT.with(|f| f.borrow_mut().take());
    let mut front_id = None;
    for (host, folder) in pending {
        let id = next_id();
        if front
            .as_ref()
            .is_some_and(|(h, p)| *h == host && Some(p) == folder.as_ref())
        {
            front_id = Some(id);
        }
        shell.entries.update(|e| e.push(Entry { id, host, folder }));
        shell.show(id);
    }
    if let Some(id) = front_id {
        shell.show(id);
    }
    SHELL.with(|s| *s.borrow_mut() = Some(shell.clone()));
    // The projects are saved as they change, for the next start (today's
    // `Windows::save`, shared with today's app); not while quitting, so the
    // projects open at the quit reopen.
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
    // lights placed as today's (12 from the left, 10 from the top).
    let mut bar = TitleBarOptions::default();
    bar.style = TitleBarStyle::Hidden;
    bar.height = Some(px(look::TITLE_BAR));
    bar.controls_offset = Some(point(px(12.0), px(10.0)));
    let mut attributes = WindowAttributes::default();
    attributes.title_bar = Some(bar);
    attributes.min_size = Some(Some(size(px(720.0), px(480.0))));
    // Closing the window closes its projects first (asking about unsaved
    // ones), then Welcome comes back.
    attributes.close_on_press = Some(false);
    let this_window = desktop::current_window();
    crate::screens::follow(&this_window);
    this_window.set(attributes);
    // Maximized, as today's main window opens, once AppKit shows it (a
    // request made while it is built is ignored). Headless checks, which
    // have no display to fill, keep its own size (`SANDHILL_MAIN_NORMAL`).
    let maximize = this_window.clone();
    let normal = std::env::var_os("SANDHILL_MAIN_NORMAL").is_some();
    spawn(async move {
        if normal {
            return;
        }
        for wait in [0u64, 150] {
            timer(std::time::Duration::from_millis(wait)).await;
            maximize.set_mode(WindowMode::Maximized);
        }
    });
    *shell.window.borrow_mut() = Some(this_window.clone());
    let closing = shell.clone();
    this_window.on_close_press(move |_| {
        closing.close_all();
    });
    cleanup(|| SHELL.with(|s| *s.borrow_mut() = None));

    // The menus act on the project in front.
    crate::menus::bind_main_keys(&shell);
    crate::glass::follow();
    crate::quit::install();

    let p = palette();
    let body_shell = shell.clone();
    view()
        .size_full()
        .bg(look::wall)
        .text_color(p.text)
        .font_family(look::UI_FONT)
        .text_size(move || px(look::chrome()))
        .child(each(
            move || body_shell.entries.get(),
            |e: &Entry| e.id,
            move |entry, _| project_body(&shell, entry.get_untracked()),
        ))
        .child(crate::quit::card(|| true))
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
    wb.bottom.bind(&wb);
    wb.side.bind(&wb);
    // The editor: Tab's completion, and the completion list's badges and
    // documentation panel for this project's editors.
    crate::editor::keys::bind(&wb);
    provide_context(crate::editor::popups::completion_look(&wb));
    wb.connect(entry.folder.clone());
    crate::checks::start(&wb);
    crate::other_app::watch(&wb);
    shell.tick.update(|t| *t += 1);

    let current = shell.current;
    let id = entry.id;
    crate::window::project_view(&wb)
        .absolute()
        .inset_0()
        .style_when(move || current.get() != Some(id), |s| s.hidden())
        // Projects behind the one in front are not read out either.
        .accessibility_elements_hidden(move || current.get() != Some(id))
}

// ---- The title bar's middle ---------------------------------------------

/// The device capsule: the device's logo, its name and the connection dot,
/// with a dot when a project on another device needs attention; its menu
/// switches devices.
pub fn device_capsule(wb: &Workbench) -> AnyElement {
    let p = palette();
    let Some(shell) = Shell::current_shell() else {
        return view().into_element();
    };
    let link = wb.link;
    let host = wb.host.clone();
    let open = shell.device_menu;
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
        .flex_shrink_0()
        .child(
            look::capsule(look::control_card())
                .element_ref(&anchor)
                .max_w(px(180.0))
                .px(px(look::GAP_8))
                .gap(px(look::GAP_4))
                .cursor_pointer()
                .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
                .test_id("device-capsule")
                .tooltip(look::tip(&format!("{name}: {host}")))
                .on_press(move || toggle.device_menu.update(|o| *o = !*o))
                .child(dynamic(move || icon(mark(), look::ICON_SMALL, p.text)))
                .child(
                    text(name)
                        .text_size(move || px(look::small()))
                        .number_of_lines(1),
                )
                .child(
                    view()
                        .size(px(7.0))
                        .rounded_full()
                        .bg(move || match link.get() {
                            Link::Ready => p.ok,
                            Link::Connecting => p.busy,
                            Link::Failed(_) => p.err,
                        }),
                ),
        )
        // Over the panes: an overlay below the capsule, closed by a press
        // outside it or Escape.
        .child(when(
            move || open.get(),
            move || {
                let close = menu_shell.device_menu;
                overlay()
                    .anchor(&menu_anchor)
                    .placement(Placement::Bottom)
                    .align(Align::Start)
                    .offset(px(look::GAP_4))
                    .on_press_outside(move |_: &Point<Points>| close.set(false))
                    .child(device_menu(&menu_shell, &menu_wb))
            },
        ))
        .into_element()
}

/// The device capsule's logo for the system `kind` its daemon reports
/// (today's `DeviceSystem::icon`, Juanjose, 2026-11-23): never Apple's logo.
fn device_mark(host: &str, kind: &str) -> &'static str {
    let kind = if kind.is_empty() && host == sandhill_link::LOCAL {
        std::env::consts::OS
    } else {
        kind
    };
    match kind {
        "macos" => "device.mac",
        "linux" => "device.linux",
        _ if host == sandhill_link::LOCAL => "device.laptop",
        _ => "device.server",
    }
}

/// The device capsule's menu: the devices with open projects (the current
/// one ticked, each with how many), Open on Another Device…, then this
/// device's connection.
fn device_menu(shell: &Shell, wb: &Workbench) -> View {
    let p = palette();
    let close = shell.device_menu;
    on_key("escape", move |_| close.set(false));
    let row = |label: String, lead: Option<&str>, detail: String| {
        view()
            .flex_row()
            .items_center()
            .h(px(look::row() - 4.0))
            .px(px(look::GAP_8))
            .gap(px(look::GAP_8))
            .rounded(px(look::CONTROL_RADIUS))
            .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
            .child(
                view()
                    .w(px(look::ICON))
                    .flex_none()
                    .child(lead.map(|s| icon(s, look::ICON, p.muted))),
            )
            .child(
                text(label)
                    .flex_1()
                    .number_of_lines(1)
                    .text_size(move || px(look::small())),
            )
            .child(
                text(detail)
                    .text_size(move || px(look::small()))
                    .text_color(p.faint),
            )
    };
    let mut menu = view()
        .w(px(260.0))
        .p(px(look::GAP_4))
        .rounded(px(look::RADIUS))
        .bg(p.panel)
        .border_1()
        .border_color(p.glass_edge)
        .shadow_lg()
        .on_press(|| {});
    for (host, count) in shell.open_devices() {
        let picked = host == wb.host;
        let s = shell.clone();
        let h = host.clone();
        menu = menu.child(
            row(
                host_label(&host),
                picked.then_some("check"),
                format!("{count} project{}", if count == 1 { "" } else { "s" }),
            )
            .test_id(&format!("device-{host}"))
            .on_press(move || s.show_device(&h)),
        );
    }
    let another = shell.clone();
    let host = wb.host.clone();
    let device_page = host.clone();
    menu = menu
        .child(
            // Welcome's Devices, on this device's page, as today's
            // (`StartMode::Showing`).
            row("Open on Another Device…".into(), Some("add"), String::new()).on_press(move || {
                another.device_menu.set(false);
                welcome::show_device(&device_page);
            }),
        )
        .child(view().h(px(1.0)).my(px(look::GAP_4)).bg(p.line));
    let link = wb.link;
    menu = menu.child(dynamic(move || {
        let state = match link.get() {
            Link::Ready => "Connected".to_string(),
            Link::Connecting => "Connecting…".to_string(),
            Link::Failed(e) => format!("Connection failed: {e}"),
        };
        view().px(px(look::GAP_8)).py(px(look::GAP_4)).child(
            text(state)
                .text_size(move || px(look::small()))
                .text_color(p.muted),
        )
    }));
    let resources = shell.clone();
    menu.child(
        row("Resources and Storage…".into(), Some("cpu"), String::new()).on_press(move || {
            resources.device_menu.set(false);
            welcome::show_device_resources(&host);
        }),
    )
}

/// The project capsules of the device in front, then the + that opens
/// Welcome on it (`render_project_tabs`).
pub fn project_capsules(wb: &Workbench) -> AnyElement {
    let Some(shell) = Shell::current_shell() else {
        return view().into_element();
    };
    let host = wb.host.clone();
    let row_shell = shell.clone();
    let add_host = host.clone();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_4))
        .min_w(px(0.0))
        .child(dynamic(move || {
            let _ = row_shell.tick.get();
            let current = row_shell.current.get();
            let entries: Vec<Entry> = row_shell
                .entries
                .get()
                .into_iter()
                .filter(|e| e.host == host)
                .collect();
            let mut row = view().flex_row().items_center().gap(px(look::GAP_4));
            for entry in entries {
                row = row.child(project_capsule(
                    &row_shell,
                    &entry,
                    current == Some(entry.id),
                ));
            }
            row
        }))
        .child(
            look::icon_button("add", false, || false)
                .test_id("new-project")
                .tooltip(look::tip("Open a project"))
                .on_press(move || welcome::show_device(&add_host)),
        )
        .into_element()
}

/// One project's capsule: its icon, its name, and for the project in front
/// its close button and open document's tab; others' close button takes
/// the icon's place under the pointer.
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
    let mut picture_el = picture(&project_icon, look::ICON_LARGE);
    if !picked {
        picture_el = picture_el.group_hover_named("capsule", |s| s.opacity(0.0));
    }
    let lead = view()
        .relative()
        .size(px(look::ICON_LARGE))
        .flex_none()
        .items_center()
        .justify_center()
        .child(picture_el);
    // Named, so the close circle (a group of its own, for its cross)
    // still shows under the pointer anywhere on the capsule.
    let mut pill = look::capsule(look::control_card())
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
            .pl(px(look::GAP_4))
            .max_w(px(180.0))
            .number_of_lines(1),
    );
    if picked {
        pill = pill.child(close_button);
    }
    if let Some(wb) = wb {
        pill = pill.child(crate::window::document_tabs(&wb, picked));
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
    use super::{Entry, device_mark};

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
