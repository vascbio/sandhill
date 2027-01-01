//! Welcome: a glass device sidebar and a solid, settings-style page column,
//! ported during phase 5 of
//! `docs/design/done/nsh-rewrite-plan.md`. Its device links, what each
//! device lists and the long work its pages start are the app's list of
//! devices' (`crate::devices`, stage 1 of
//! `docs/design/done/welcome-to-main-window-plan.md`); Welcome is a view over
//! it. Disconnecting only releases that link, never work on a device.
//!
//! Welcome is its own window, titled "Welcome to Sandhill", 1036 wide and
//! half the display high, never smaller than 800 × 600: Start (Recent,
//! Start an Analysis, R and Python), Devices (each device, Connect to
//! Server…) and Settings (General, Agents, Resources and Storage, Trusted
//! Folders). It opens on Recent, or on Start an Analysis when nothing is
//! recent and no page was picked; ⌘, opens it on General. A project chosen
//! here opens in the main window and Welcome hides. It was the Settings
//! window from 2026-12-01 to 2026-12-06
//! (`docs/design/done/welcome-to-main-window-plan.md`); stage 1 of
//! `docs/design/done/welcome-back-plan.md` gave it its Start group back, and
//! stage 4 took the main window's Start page, which drew Recent and Start
//! an Analysis too, away.

pub(crate) mod agent_pages;
pub mod checks;
mod devices;
pub mod folder_dialog;
pub(crate) mod footprint;
mod footprint_reads;
mod general;
pub mod install_confirm;
pub mod install_job;
/// This Mac's settings.
pub use crate::settings as prefs;
pub mod project_settings;
pub(crate) mod projects;
pub mod ready;
pub(crate) mod resources;
pub mod start_analysis;
mod trusted;
pub mod widgets;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use nsh_core::desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes};
use nsh_core::element::desktop::{self, WindowRef};
use nsh_core::prelude::*;

use crate::welcome::widgets::Tip as _;
use sandhill_proto::{Call, ProjectInfo, SessionInfo, SessionStatus, TerminalInfo, TrustedFolder};

pub use crate::devices::{Devices, Link, Machine};
use crate::icons::icon;
use crate::look;
use crate::workbench::Workbench;
use widgets::wp;

pub const SIDEBAR_WIDTH: f32 = 260.0;
/// The page column's widest, and the room around it.
pub const CONTENT_WIDTH: f32 = 720.0;
pub const CONTENT_PAD: f32 = 28.0;
/// Welcome's opening width: the sidebar and the widest page, no wider, so
/// lists don't end in empty space (Juanjose, 2026-11-13).
pub const WELCOME_WIDTH: f32 = SIDEBAR_WIDTH + CONTENT_WIDTH + 2.0 * CONTENT_PAD;
/// Welcome's title, which the Window menu and Mission Control show
/// ("Settings" from 2026-12-01 to 2026-12-06; stage 1 of
/// `docs/design/done/welcome-back-plan.md`); the check aid finds the window by
/// it.
pub const WELCOME_TITLE: &str = "Welcome to Sandhill";

/// What Welcome's right side shows; the sidebar selects it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// Start an Analysis (phase 6).
    Analysis,
    /// Explore a Table: Start an Analysis → A table someone gave me
    /// (`crate::quick::welcome`), shown with Start an Analysis selected.
    Explore,
    /// R and Python (phase 6).
    Ready,
    /// Recent: pinned, open, running and recently opened projects on every
    /// connected device.
    Projects,
    /// The selected device's projects.
    Device,
    Resources,
    /// Sandhill's Files: what Sandhill has put on the chosen device, and
    /// uninstalling. Resources and Storage opens it and stays selected
    /// (Juanjose, 2026-11-27).
    Footprint,
    Trusted,
    /// Settings → Agents, and its tabs Skills, Connectors and Usage
    /// (Juanjose, 2026-11-27; each was a row of its own).
    Accounts,
    Skills,
    Connectors,
    Usage,
    General,
}

impl Page {
    /// The name the check aid uses for the page.
    pub fn from_name(name: &str) -> Option<Page> {
        Some(match name {
            "recent" | "projects" => Page::Projects,
            "analysis" => Page::Analysis,
            "explore" => Page::Explore,
            "ready" => Page::Ready,
            "device" => Page::Device,
            "resources" => Page::Resources,
            "footprint" => Page::Footprint,
            "trusted" => Page::Trusted,
            "agents" => Page::Accounts,
            "skills" => Page::Skills,
            "connectors" => Page::Connectors,
            "usage" => Page::Usage,
            "general" => Page::General,
            _ => return None,
        })
    }
}

/// A dialog over Welcome.
#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    /// Connect to Server.
    Server,
    /// Renaming a device.
    Rename(String),
    /// Choosing a project's icon: host and folder.
    Icon(String, String),
    /// Open Folder on a device still connecting.
    PendingFolder(String),
    /// The install confirmation with a made-up plan: only the check aid
    /// shows it (`welcome install-sample`), until its callers come.
    InstallSample,
}

/// A pop-up menu over Welcome, at a point in the window.
#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    Device(String, Point<Points>),
    Project {
        host: String,
        path: String,
        at: Point<Points>,
    },
}

/// Welcome's own state: a view over the app's list of devices
/// ([`crate::devices`]), which it reads through (`Deref`). Its page, the
/// device chosen in it, its dialogs, menus and problems are its own; links,
/// what each device lists, pins and long work are the list's. Cheap to
/// copy: signals are handles and the rest is shared.
#[derive(Clone)]
pub struct Welcome {
    /// The app's list of devices.
    pub devices: Devices,
    /// The device chosen in Welcome: its row, and the device every page
    /// about one device shows (Agents and its tabs, R and Python, Sandhill's
    /// Files), with the same device tabs on each (Juanjose, 2026-11-27).
    pub selected_host: Signal<String>,
    pub page: Signal<Page>,
    pub dialog: Signal<Option<Dialog>>,
    pub menu: Signal<Option<Menu>>,
    /// A project folder being deleted, asked in its row: host and folder.
    pub deleting: Signal<Option<(String, String)>>,
    /// The page's problem: belongs to the visit that started the action.
    pub problem: Signal<Option<String>>,
    /// Settings → Trusted Folders: each connected device's list, or why it
    /// could not be read.
    pub trusted: Signal<HashMap<String, Result<Vec<TrustedFolder>, String>>>,
    /// The Connect to Server field, its problem, and the server being
    /// connected.
    pub server_text: Signal<String>,
    pub server_problem: Signal<Option<String>>,
    pub connecting_server: Signal<Option<String>>,
    /// The rename field.
    pub rename_text: Signal<String>,
    /// Server folder dialog, when one is open.
    pub folder: Signal<Option<folder_dialog::FolderDialog>>,
    pub general: general::GeneralState,
    /// Settings → Agents: the question open in an agent's row and the name
    /// typed in it, kept while saving a setting makes the page again.
    pub(crate) agent_question: agent_pages::RowQuestion,
    /// Settings → Agents: the agents' order, set when the page opens and
    /// kept while it shows, though switching an agent off or on, as any
    /// save, makes the page again.
    pub(crate) agent_order: Signal<Option<Vec<String>>>,
    /// The page column's scroll view, made in the window that draws it: a
    /// reference belongs to the window it was made in.
    scroll: Rc<Cell<Option<ElementRef>>>,
    /// Whether the page column is scrolled down from its top.
    scrolled: Signal<bool>,
    inner: Rc<Inner>,
}

impl std::ops::Deref for Welcome {
    type Target = Devices;

    fn deref(&self) -> &Devices {
        &self.devices
    }
}

struct Inner {
    owner: Owner,
    server_attempt: Cell<u64>,
    problem_generation: Cell<u64>,
    /// The user picked a page, so Welcome no longer moves by itself.
    page_chosen: Cell<bool>,
    opening: Cell<bool>,
}

thread_local! {
    /// The page Welcome's window opens on, and the device it is about,
    /// when a link asks for one before the window is open.
    static OPEN_PAGE: RefCell<Option<(Page, Option<String>)>> = const { RefCell::new(None) };
    /// The Welcome window, and its state while it is open.
    static WINDOW: RefCell<Option<(WindowRef, Welcome)>> = const { RefCell::new(None) };
    /// Welcome's state, made the first time its window opens and kept, as
    /// the list of devices is, should the window open again.
    static STATE: std::cell::OnceCell<Welcome> = const { std::cell::OnceCell::new() };
}

impl Welcome {
    fn new(devices: Devices) -> Self {
        Welcome {
            devices,
            selected_host: signal(sandhill_link::LOCAL.to_string()),
            // Welcome opens on Recent (stage 1 of
            // `docs/design/done/welcome-back-plan.md`).
            page: signal(Page::Projects),
            dialog: signal(None),
            menu: signal(None),
            deleting: signal(None),
            problem: signal(None),
            trusted: signal(HashMap::new()),
            server_text: signal(String::new()),
            server_problem: signal(None),
            connecting_server: signal(None),
            rename_text: signal(String::new()),
            folder: signal(None),
            general: general::GeneralState::new(),
            agent_question: agent_pages::RowQuestion::new(),
            agent_order: signal(None),
            scroll: Rc::new(Cell::new(None)),
            scrolled: signal(false),
            inner: Rc::new(Inner {
                owner: Owner::current(),
                server_attempt: Cell::default(),
                problem_generation: Cell::default(),
                page_chosen: Cell::default(),
                opening: Cell::default(),
            }),
        }
    }

    /// Welcome's state, made once under an owner of its own: work a page
    /// started (and the signals it reports to) outlasts the window, should
    /// it close.
    fn shared() -> Welcome {
        STATE.with(|s| {
            s.get_or_init(|| Owner::detached().run(|| Welcome::new(crate::devices::devices())))
                .clone()
        })
    }

    /// A reference for the page column's scroll view, made in the window
    /// drawing it, which [`Welcome::scroll_to_top`] then reaches.
    pub fn page_scroll(&self) -> ElementRef {
        let r = element_ref();
        self.scroll.set(Some(r));
        r
    }

    /// The page column back at its top.
    pub fn scroll_to_top(&self) {
        self.scroll_page_to(0.0);
    }

    /// The page column scrolled to `y` points down.
    pub fn scroll_page_to(&self, y: f32) {
        if let Some(r) = self.scroll.get() {
            r.scroll_to(point(px(0.0), px(y)), false);
        }
    }

    /// Runs work for the lifetime of Welcome's state, including after a
    /// row or menu that started it has been redrawn.
    fn task(&self, future: impl std::future::Future<Output = ()> + 'static) {
        self.inner.owner.run(|| spawn(future));
    }

    /// The Welcome of this app, while its window is open.
    pub fn current() -> Option<Welcome> {
        WINDOW.with(|w| w.borrow().as_ref().map(|(_, s)| s.clone()))
    }

    /// Where work this page started says a problem: here, while it is
    /// still the same visit.
    pub fn reporter(&self) -> crate::devices::Report {
        let (w, generation) = (self.clone(), self.problem_generation());
        Rc::new(move |message| w.report(generation, message))
    }

    // ---- Problems ------------------------------------------------------

    /// Clears the page's problem; a message from an earlier visit is then
    /// ignored.
    pub fn clear_problem(&self) {
        self.inner
            .problem_generation
            .set(self.inner.problem_generation.get() + 1);
        self.problem.set(None);
    }

    pub fn problem_generation(&self) -> u64 {
        self.inner.problem_generation.get()
    }

    /// Shows `message` if the page is still the visit that started it.
    pub fn report(&self, generation: u64, message: impl Into<String>) {
        if self.inner.problem_generation.get() == generation {
            self.problem.set(Some(message.into()));
        }
    }

    // ---- Pages ---------------------------------------------------------

    /// Shows a page, with each connected device's projects, kernels and
    /// conversations read again (`show_page`).
    pub fn show_page(&self, page: Page) {
        // An uninstall keeps Welcome on its report.
        if self.footprint.running() && page != Page::Footprint {
            return;
        }
        if self.page.get_untracked() != page {
            self.scroll_to_top();
        }
        if page != Page::Resources {
            self.resources.leave();
        }
        if page != Page::Accounts {
            self.agent_question.leave();
            // Opened again, the page sets its order again.
            self.agent_order.set(None);
        }
        if page != Page::Analysis {
            start_analysis::geo::leave(self);
        }
        if matches!(page, Page::Projects | Page::Device) {
            self.refresh();
        }
        if page == Page::Resources {
            self.resources
                .open(self, self.selected_host.get_untracked());
        }
        if page == Page::Trusted {
            self.read_trusted();
        }
        if page == Page::Ready {
            // R and Python shows the device chosen in Welcome. While
            // something runs on the one it shows, it can't leave it, so
            // Welcome's choice follows it instead: the picked tab and the
            // page agree either way.
            let host = self.selected_host.get_untracked();
            if !self.ready.show_host(&host) {
                self.selected_host.set(self.ready.host_now());
            }
        }
        self.inner.page_chosen.set(true);
        batch(|| {
            self.page.set(page);
            self.menu.set(None);
            self.clear_problem();
        });
    }

    /// Shows a page about `host`, which becomes the device chosen in
    /// Welcome: a link from a project window or its AI pane brings that
    /// window's device (Juanjose, 2026-11-27, the device rule).
    pub fn show_page_on(&self, page: Page, host: &str) {
        // An uninstall keeps Welcome on its report, and on its device.
        if self.footprint.running() && page != Page::Footprint {
            return;
        }
        // Resources and Storage opens again with this device ticked, also
        // when it was open with another (not while an action runs there).
        if page == Page::Resources {
            self.resources.leave();
        }
        self.selected_host.set(host.to_string());
        self.show_page(page);
    }

    /// Shows a device's page.
    pub fn show_device(&self, host: &str) {
        self.show_page_on(Page::Device, host);
    }

    /// Settings → Trusted Folders: reads every connected device's list.
    fn read_trusted(&self) {
        self.trusted.set(HashMap::new());
        for (host, daemon) in self.connected_daemons() {
            let listed = daemon.call::<Vec<TrustedFolder>>(Call::ListTrustedFolders);
            let w = self.clone();
            // Welcome's owner: the sidebar row that asked is drawn again
            // as the page changes, which would end the read.
            self.task(async move {
                let listed = listed.await.map_err(|err| format!("{err:#}"));
                if w.page.get_untracked() == Page::Trusted {
                    w.trusted.update(|t| {
                        t.insert(host, listed);
                    });
                }
            });
        }
    }

    // ---- Projects ------------------------------------------------------

    /// Opens folders as projects, each in a project window (`open_from_start`).
    pub fn open_projects_at(&self, host: String, paths: Vec<String>) {
        // A server Sandhill was uninstalled from (or one under
        // maintenance): its page, where Connect installs Sandhill there
        // again on purpose; never a connection by itself (question 445).
        if self.daemon(&host).is_none()
            && host != sandhill_link::LOCAL
            && self.resources.blocked(&host)
        {
            show_device(&host);
            return;
        }
        let Some(daemon) = self.daemon(&host) else {
            self.problem
                .set(Some(format!("{} is not connected", host_label(&host))));
            return;
        };
        if self.inner.opening.get() || paths.is_empty() {
            return;
        }
        self.inner.opening.set(true);
        self.problem.set(None);
        let generation = self.problem_generation();
        let calls: Vec<_> = paths
            .iter()
            .map(|path| daemon.call::<ProjectInfo>(Call::OpenProject { path: path.clone() }))
            .collect();
        let w = self.clone();
        self.task(async move {
            let mut problems = Vec::new();
            for (path, call) in paths.into_iter().zip(calls) {
                match call.await {
                    Ok(project) if project.exists => {
                        w.selected_host.set(host.clone());
                        open_project_window(&host, &project.path);
                    }
                    Ok(project) => problems.push(format!("{} doesn't exist", project.path)),
                    Err(err) => problems.push(format!("Could not open {path}: {err:#}")),
                }
            }
            w.inner.opening.set(false);
            if !problems.is_empty() {
                w.report(generation, problems.join("\n"));
            }
            w.fetch(host);
        });
    }

    /// Open Folder… on a device: this Mac's own folder window, or Sandhill's
    /// chooser on a server, once it is connected.
    pub fn pick_folder(&self, host: String) {
        self.selected_host.set(host.clone());
        // Welcome shows the device's page.
        if self.page.get_untracked() != Page::Device {
            self.show_page(Page::Device);
        }
        if self.daemon(&host).is_none() {
            if self
                .machine(&host)
                .is_none_or(|m| m.link == Link::Disconnected)
            {
                self.connect_machine(&host, false);
            }
            self.dialog.set(Some(Dialog::PendingFolder(host.clone())));
            let w = self.clone();
            // Opens the chooser once the device has connected, unless the
            // question was closed first.
            self.task(async move {
                loop {
                    timer(std::time::Duration::from_millis(100)).await;
                    if w.dialog.get_untracked() != Some(Dialog::PendingFolder(host.clone())) {
                        return;
                    }
                    if w.daemon(&host).is_some() {
                        w.dialog.set(None);
                        w.pick_folder(host);
                        return;
                    }
                }
            });
            return;
        }
        if host == sandhill_link::LOCAL {
            self.pick_local_folder();
            return;
        }
        self.open_server_chooser(host);
    }

    /// This Mac's own folder window; the folders picked open as projects.
    pub fn pick_local_folder(&self) {
        let w = self.clone();
        // The folder dialog can stay open while the page draws again.
        self.task(async move {
            let picked = crate::checks::pick_paths(
                crate::checks::OpenDialog::folders().button_label("Open"),
            )
            .await;
            match picked {
                Ok(Some(paths)) => {
                    let paths: Vec<String> = paths
                        .into_iter()
                        .map(|p| p.to_string_lossy().into_owned())
                        .collect();
                    w.open_projects_at(sandhill_link::LOCAL.to_string(), paths);
                }
                Ok(None) => {}
                Err(err) => w
                    .problem
                    .set(Some(format!("Could not show the folder dialog: {err}"))),
            }
        });
    }

    /// Sandhill's own chooser for a server's folders, with places from the
    /// device's recent projects.
    pub fn open_server_chooser(&self, host: String) {
        let Some(daemon) = self.daemon(&host) else {
            return;
        };
        let machine = self.machine(&host);
        let home = machine.as_ref().and_then(|m| m.home.clone());
        let mut places: Vec<folder_dialog::Place> = Vec::new();
        if let Some(Some(Ok(recent))) = machine.as_ref().map(|m| &m.recent) {
            for project in recent {
                let parent = parent_of(&project.path);
                if parent != "/"
                    && Some(&parent) != home.as_ref()
                    && !places.iter().any(|place| place.path == parent)
                    && places.len() < 6
                {
                    let label = parent.rsplit('/').next().unwrap_or(&parent).to_string();
                    places.push(folder_dialog::Place {
                        label,
                        path: parent,
                    });
                }
            }
        }
        let w = self.clone();
        let chosen_host = host.clone();
        let dialog = folder_dialog::FolderDialog::new(
            daemon,
            format!("Open Folder on {}", host_label(&host)),
            "Open".into(),
            home,
            places,
            Rc::new(move |picked: Option<String>| {
                w.folder.set(None);
                if let Some(path) = picked {
                    w.open_projects_at(chosen_host.clone(), vec![path]);
                }
            }),
        );
        self.folder.set(Some(dialog));
    }
}

// ---- Names and small helpers -------------------------------------------

/// The device's name here: the one the user gave it, else This Mac or the
/// server's ssh name (Juanjose, 2026-11-15).
pub fn host_label(host: &str) -> String {
    if let Some(name) = prefs::device_name(host) {
        name
    } else if host != sandhill_link::LOCAL {
        host.into()
    } else {
        "This Mac".into()
    }
}

pub fn device_icon(host: &str) -> &'static str {
    // This Mac is the monitor on a stand, as in the title bar.
    if host == sandhill_link::LOCAL {
        "device.mac"
    } else {
        "device.server"
    }
}

pub fn base_name(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(path)
}

pub fn parent_of(path: &str) -> String {
    match path.trim_end_matches('/').rsplit_once('/') {
        Some(("", _)) | None => "/".into(),
        Some((parent, _)) => parent.into(),
    }
}

pub fn auto_connect_host(host: &str, preferences: &BTreeMap<String, bool>) -> bool {
    host == sandhill_link::LOCAL || preferences.get(host).copied().unwrap_or(true)
}

pub fn ordered_hosts(servers: &[String]) -> Vec<String> {
    let mut hosts = servers.to_vec();
    hosts.retain(|host| host != sandhill_link::LOCAL);
    hosts.sort();
    hosts.dedup();
    hosts.insert(0, sandhill_link::LOCAL.into());
    hosts
}

pub fn connection_text(link: Option<&Link>) -> String {
    match link {
        Some(Link::Ready) => "Connected".into(),
        Some(Link::Connecting) => "Connecting…".into(),
        Some(Link::Failed(error)) => format!("Connection failed: {error}"),
        None | Some(Link::Disconnected) => "Not connected".into(),
    }
}

pub fn connected_summary(projects: Option<usize>, kernels: usize) -> String {
    let mut text = "Connected".to_string();
    if let Some(projects) = projects {
        text.push_str(&format!(
            " · {projects} project{}",
            if projects == 1 { "" } else { "s" }
        ));
    }
    text.push_str(&format!(
        " · {kernels} kernel{} running",
        if kernels == 1 { "" } else { "s" }
    ));
    text
}

/// What a connected server works without, and why, in one line under its
/// state ("ty couldn't be downloaded (it arrived damaged), so Python's
/// language server is off here until you reconnect."); `None` when it has
/// everything (Juanjose, 2026-12-06, Q707).
pub fn missing_line(missing: &[sandhill_link::Missing]) -> Option<String> {
    use sandhill_link::{Helper, Why};
    if missing.is_empty() {
        return None;
    }
    let mut clauses = Vec::new();
    for why in [Why::Damaged, Why::NotDownloaded, Why::NotInstalled] {
        let names: Vec<&str> = missing
            .iter()
            .filter(|m| m.why == why)
            .map(|m| m.helper.name())
            .collect();
        if names.is_empty() {
            continue;
        }
        let one = names.len() == 1;
        clauses.push(match why {
            Why::Damaged => format!(
                "{} couldn't be downloaded ({} arrived damaged)",
                and_list(&names),
                if one { "it" } else { "they" }
            ),
            Why::NotDownloaded => format!("{} couldn't be downloaded", and_list(&names)),
            Why::NotInstalled => format!("{} couldn't be installed", and_list(&names)),
        });
    }
    let mut off: Vec<&str> = Vec::new();
    for missing in missing {
        let turned_off: &[&str] = match missing.helper {
            Helper::Ark => &["the Ark R kernel", "R's language server"],
            // Python's language server starts only with both.
            Helper::Ty | Helper::Ruff => &["Python's language server"],
        };
        for thing in turned_off {
            if !off.contains(thing) {
                off.push(thing);
            }
        }
    }
    Some(format!(
        "{}, so {} {} off here until you reconnect.",
        clauses.join(", and "),
        and_list(&off),
        if off.len() == 1 { "is" } else { "are" }
    ))
}

/// `a`, `a and b`, `a, b and c`.
fn and_list(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [one] => (*one).to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Running conversations by project folder (not shells or jobs).
pub fn agent_counts(terminals: &[TerminalInfo]) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for terminal in terminals {
        if terminal.running
            && crate::agents::kind_of(&terminal.kind).is_some()
            && let Some(project) = &terminal.project
        {
            *counts.entry(project.clone()).or_default() += 1;
        }
    }
    counts
}

/// Live kernels by project folder.
pub fn kernel_counts(sessions: &[SessionInfo]) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for session in sessions {
        if session.status != SessionStatus::Ended
            && let Some(project) = &session.project
        {
            *counts.entry(project.clone()).or_default() += 1;
        }
    }
    counts
}

/// What runs in one project, for its row's quiet state words (Recent, a
/// device's page; `docs/design/look-refresh-plan.md`, idea C).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Work {
    /// The live kernels' languages, once each, in the order they started
    /// ("R", "Python").
    pub languages: Vec<String>,
    /// The running agents: their names ("Codex") and what each last
    /// reported of itself (`busy`, `waiting`, `idle`).
    pub agents: Vec<(String, Option<String>)>,
}

impl Work {
    pub fn is_empty(&self) -> bool {
        self.languages.is_empty() && self.agents.is_empty()
    }

    /// An agent waits for the user: an approval or a question.
    pub fn waiting(&self) -> bool {
        self.agents
            .iter()
            .any(|(_, state)| state.as_deref() == Some("waiting"))
    }

    /// "Codex waiting for you", "Claude Code working · R running", "R and
    /// Python running"; empty when nothing runs.
    pub fn words(&self) -> String {
        let names = |want: &dyn Fn(Option<&str>) -> bool| {
            let mut names: Vec<&str> = Vec::new();
            for (name, state) in &self.agents {
                if want(state.as_deref()) && !names.contains(&name.as_str()) {
                    names.push(name);
                }
            }
            names.join(" and ")
        };
        let mut parts = Vec::new();
        for (names, word) in [
            (names(&|s| s == Some("waiting")), "waiting for you"),
            (names(&|s| s == Some("busy")), "working"),
            (names(&|s| !matches!(s, Some("waiting" | "busy"))), "ready"),
        ] {
            if !names.is_empty() {
                parts.push(format!("{names} {word}"));
            }
        }
        if !self.languages.is_empty() {
            parts.push(format!("{} running", self.languages.join(" and ")));
        }
        parts.join(" · ")
    }
}

/// The projects whose full pipeline runs now: its job, "Full pipeline",
/// or Bulk ATAC-seq's "Find the peaks".
pub fn pipeline_jobs(terminals: &[TerminalInfo]) -> std::collections::BTreeSet<String> {
    terminals
        .iter()
        .filter(|t| t.running && matches!(t.title.as_str(), "Full pipeline" | "Find the peaks"))
        .filter_map(|t| t.project.clone())
        .collect()
}

/// Recent's quiet words for a project's full pipeline: "Full pipeline: 4
/// of 12 samples", "Counts ready", "Stopped: no space left" (with the
/// waiting mark); for Bulk ATAC-seq "Finding peaks: 4 of 6 samples" and
/// "Peaks ready" (the ATAC-seq plan, section 10; the genome browser plan,
/// section 7); none before it starts.
pub fn pipeline_word(state: &sandhill_proto::PipelineRunState) -> Option<(String, bool)> {
    use sandhill_proto::{PipelineFailureKind, PipelineStage};
    let atac = state.atac.is_some();
    // ATAC-seq's run has handed its regions over once its outputs are on
    // record; RNA-seq's once its counts are.
    let handed_over = if atac {
        state.atac.as_ref().is_some_and(|a| a.outputs.is_some())
    } else {
        state.counts.is_some()
    };
    let ready = if atac { "Peaks ready" } else { "Counts ready" };
    // ChIP-seq, CUT&RUN and CUT&Tag: the samples alone, as the peaks are
    // theirs (Q1251); their controls aren't counted.
    let ((completed, n), _) = state.samples_and_controls();
    match state.stage {
        PipelineStage::NotStarted => None,
        PipelineStage::Done => Some((ready.into(), false)),
        PipelineStage::Stopped | PipelineStage::Failed if handed_over => {
            Some((ready.into(), false))
        }
        PipelineStage::Stopped | PipelineStage::Failed => {
            if state
                .failures
                .iter()
                .any(|f| f.kind == PipelineFailureKind::Disk)
            {
                Some(("Stopped: no space left".into(), true))
            } else {
                Some((format!("Stopped: {completed} of {n} done"), true))
            }
        }
        _ => Some((
            format!(
                "{}: {} of {n} {}",
                if atac {
                    "Finding peaks"
                } else {
                    "Full pipeline"
                },
                completed,
                if n == 1 { "sample" } else { "samples" }
            ),
            false,
        )),
    }
}

/// Recent's words for a count of reads: a run of several experiments
/// ("Counting: sample 5 of 16", "Counts ready · 3 experiments"), an
/// experiment's analysis made from one ("From Run 2026-12-15"), or a
/// single-cell count (`docs/design/experiment-groups-plan.md`, section 5).
pub fn reads_word(state: &sandhill_proto::ReadsRunState) -> Option<(String, bool)> {
    use sandhill_proto::{ReadsCheckStage, ReadsStage};
    if let Some(run) = &state.counted_in {
        return Some((format!("From {run}"), false));
    }
    if state.experiments == 0 {
        return cell_reads_word(state);
    }
    if state.stage == ReadsStage::NotStarted {
        return None;
    }
    let n = state.samples.len();
    if state.quick_check.stage == ReadsCheckStage::Paused {
        return Some(("Check the reads".into(), true));
    }
    match state.stage {
        ReadsStage::Done | ReadsStage::Failed
            if state.completed_samples > 0 && !state.assignments_wait_for_counts =>
        {
            Some((
                format!("Counts ready · {} experiments", state.experiments),
                state.partial,
            ))
        }
        ReadsStage::Stopped | ReadsStage::Failed => Some((
            format!(
                "Stopped · {} of {n} samples counted",
                state.completed_samples
            ),
            true,
        )),
        _ => Some((
            format!(
                "Counting: sample {} of {n}",
                (state.completed_samples + 1).min(n)
            ),
            false,
        )),
    }
}

pub fn cell_reads_word(state: &sandhill_proto::ReadsRunState) -> Option<(String, bool)> {
    use sandhill_proto::{ReadsCheckStage, ReadsFailureKind, ReadsStage};
    if !state.single_cell || state.stage == ReadsStage::NotStarted {
        return None;
    }
    let n = state.samples.len();
    if state.quick_check.stage == ReadsCheckStage::Paused {
        return Some(("Check the reads".into(), true));
    }
    match state.stage {
        ReadsStage::Done | ReadsStage::Failed
            if state.completed_samples > 0 && !state.assignments_wait_for_counts =>
        {
            let samples = state.assignment_samples.len();
            let label = if samples == 1 { "sample" } else { "samples" };
            let cells: usize = state
                .samples
                .iter()
                .filter_map(|row| row.cells.as_ref())
                .map(|row| row.called)
                .sum();
            Some((
                format!(
                    "Cells ready · {samples} {label} · {} cells",
                    crate::quick::guided::count(cells as u64)
                ),
                state.partial,
            ))
        }
        ReadsStage::Stopped | ReadsStage::Failed => {
            let text = if state
                .failures
                .iter()
                .any(|f| f.kind == ReadsFailureKind::Disk)
            {
                "Stopped: no space left".into()
            } else {
                format!(
                    "Stopped · {} of {n} libraries counted",
                    state.completed_samples
                )
            };
            Some((text, true))
        }
        _ => Some((
            format!(
                "Counting: library {} of {n}",
                (state.completed_samples + 1).min(n)
            ),
            false,
        )),
    }
}

/// What runs in each project folder: its live kernels and its running
/// agents (not shells or jobs). Not the kernels `at_work` on a Guide's step,
/// which says so itself.
pub fn project_work(
    sessions: &[SessionInfo],
    terminals: &[TerminalInfo],
    at_work: &std::collections::HashSet<String>,
) -> BTreeMap<String, Work> {
    let mut work: BTreeMap<String, Work> = BTreeMap::new();
    let mut sessions: Vec<&SessionInfo> = sessions.iter().collect();
    sessions.sort_by_key(|s| s.created_ms);
    for session in sessions {
        if session.status == SessionStatus::Ended || at_work.contains(&session.id) {
            continue;
        }
        let Some(project) = &session.project else {
            continue;
        };
        let language = match session.language.to_ascii_lowercase().as_str() {
            "r" => "R".to_string(),
            "python" => "Python".to_string(),
            _ => session.language.clone(),
        };
        let entry = work.entry(project.clone()).or_default();
        if !entry.languages.contains(&language) {
            entry.languages.push(language);
        }
    }
    for terminal in terminals {
        if terminal.running
            && crate::agents::kind_of(&terminal.kind).is_some()
            && let Some(project) = &terminal.project
        {
            let state = terminal
                .agent
                .as_ref()
                .and_then(|a| a["state"].as_str())
                .map(str::to_string);
            work.entry(project.clone())
                .or_default()
                .agents
                .push((terminal.title.clone(), state));
        }
    }
    work
}

/// "opened today", "opened yesterday", "opened 3 days ago", or the date.
pub fn opened_ago(ms: i64, now: chrono::DateTime<chrono::Local>) -> String {
    use chrono::TimeZone;
    let Some(at) = chrono::Local.timestamp_millis_opt(ms).single() else {
        return String::new();
    };
    let days = (now.date_naive() - at.date_naive()).num_days();
    match days {
        ..=0 => "opened today".into(),
        1 => "opened yesterday".into(),
        2..7 => format!("opened {days} days ago"),
        _ => format!("opened {}", at.format("%b %-d, %Y")),
    }
}

// ---- Windows -----------------------------------------------------------

/// Called by each project window as it opens: the list of devices counts
/// its project as Open. Closing the last project brings Welcome back
/// (`crate::shell`).
pub fn project_window_opened(wb: &Workbench) {
    crate::devices::project_opened(wb, || {});
}

/// A device's projects were read: with nothing recent on this Mac, Welcome
/// opens on Start an Analysis (Juanjose, 2026-11-21), unless a page was
/// chosen.
pub(crate) fn fetched(nothing_recent: bool) {
    if let Some(w) = Welcome::current()
        && nothing_recent
        && !w.inner.page_chosen.get()
        && w.page.get_untracked() == Page::Projects
    {
        w.page.set(Page::Analysis);
    }
}

/// Opens a project in the main window, or brings it forward; Welcome then
/// hides (`open_place`).
pub fn open_project_window(host: &str, path: &str) {
    crate::shell::open_project(host, path);
    hide();
}

/// Brings Welcome up on a device's page (the title bar's +, the device
/// menu's Open on Another Device…).
pub fn show_device(host: &str) {
    show_page_on(Page::Device, host);
}

/// Start an Analysis… on `host` from the main window (the File menu's, the
/// Guide's Start Again, a single-sample ATAC result's): Welcome on Start an
/// Analysis, on the analysis's device (stage 4 of
/// `docs/design/done/welcome-back-plan.md`, as before 2026-12-01).
pub fn start_an_analysis(host: &str) {
    show_page_on(Page::Analysis, host);
}

/// Connect to Server… from the main window (the File menu's, the Guide's
/// Use a Server…): Welcome with the Connect to Server card.
pub fn ask_server() {
    show();
    Welcome::shared().ask_server();
}

/// Open Folder… on the device in front of the main window (⌘O, the ☰
/// menu's Open project…): this Mac's folder window, Welcome left as it is;
/// on a server, Welcome on its page with Sandhill's chooser, as its own
/// Open Folder… does.
pub fn open_folder_from_main(host: &str) {
    if host == sandhill_link::LOCAL {
        Welcome::shared().pick_local_folder();
    } else {
        show_device(host);
        Welcome::shared().pick_folder(host.to_string());
    }
}

/// Folders dropped anywhere on the main window open as projects on this
/// Mac (question Q728), and session files as sessions (Q1217).
pub fn dropped_on_main(uris: &[String]) {
    let paths: Vec<String> = uris.iter().filter_map(|uri| file_url_path(uri)).collect();
    let folders: Vec<String> = crate::quick::one_file::take_session_files(paths)
        .into_iter()
        .filter(|path| std::path::Path::new(path).is_dir())
        .collect();
    if !folders.is_empty() {
        Welcome::shared().open_projects_at(sandhill_link::LOCAL.to_string(), folders);
    }
}

/// Says on Explore a Table why a session file couldn't be opened, Welcome
/// brought up there.
pub fn explore_problem(message: String) {
    open_on(Page::Explore, Some(sandhill_link::LOCAL));
    Welcome::shared().problem.set(Some(message));
}

/// Brings Welcome up on Resources and Storage with a device ticked (the
/// device capsule's menu, Free up space).
pub fn show_device_resources(host: &str) {
    show_page_on(Page::Resources, host);
}

pub use projects::project_icon;
pub use resources::{resources_stopped, stop_failure};

/// Brings Welcome up (the house button, ⌘,, the last project closing),
/// opening its window when it isn't open.
pub fn show() {
    let window = WINDOW.with(|w| w.borrow().as_ref().map(|(w, _)| w.clone()));
    match window {
        Some(window) => {
            // Welcome is kept hidden when a project opens. Bring it back
            // beside the window used last, just as if it were opened anew.
            if let Some(state) = window.state()
                && !state.visible
                && !state.minimized
                && let Some(display) = crate::screens::preferred()
                && state.display != Some(display.id)
            {
                window.center(Some(display.id));
            }
            window.show();
            window.focus();
            if let Some(w) = Welcome::current() {
                w.refresh();
            }
        }
        None => {
            desktop::open_window(window_spec());
        }
    }
}

/// Welcome's window as it opens: at launch without a folder (`lib.rs`) and
/// whenever it is brought up while it isn't open. nsh 0.7 shows only windows
/// the app opens itself, so the launch window is opened this way too, with
/// the glass the app's options gave it before.
pub fn window_spec() -> desktop::Window {
    let mut attributes = WindowAttributes::default();
    attributes.transparent = Some(crate::look::glass_on());
    crate::screens::place(
        desktop::window()
            .id("welcome")
            .title(WELCOME_TITLE)
            .default_size(welcome_size())
            .attributes(attributes)
            .content(welcome_window),
    )
}

/// Brings Welcome up on a page (⌘, opens General).
pub fn show_page(page: Page) {
    open_on(page, None);
}

/// Brings Welcome up on a page about `host`, which becomes the device
/// chosen in Welcome (Juanjose, 2026-11-27, the device rule): every "Open R
/// and Python" brings the project's device, and the AI pane's links (Manage
/// Accounts…, Open Agents, the usage line) the window's.
pub fn show_page_on(page: Page, host: &str) {
    open_on(page, Some(host));
}

/// Shows the page, or keeps it, with its device, for the window about to
/// open.
fn open_on(page: Page, host: Option<&str>) {
    if let Some(w) = Welcome::current() {
        show();
        match host {
            Some(host) => w.show_page_on(page, host),
            None => w.show_page(page),
        }
    } else {
        OPEN_PAGE.set(Some((page, host.map(str::to_string))));
        show();
    }
}

fn hide() {
    let window = WINDOW.with(|w| w.borrow().as_ref().map(|(w, _)| w.clone()));
    if let Some(window) = window {
        window.hide();
    }
}

/// Closing Welcome (its red button, File → Close Window ⇧⌘W): it hides
/// while the main window is open, and whatever it was doing goes on (an
/// install, Resources' stop or clean, an uninstall's report, a sign-in).
/// Alone, as Sandhill starts on it, the app quits, asking first
/// (`docs/design/done/welcome-back-plan.md`; it only hid from 2026-12-01 to
/// 2026-12-06).
pub fn close_pressed() {
    if crate::shell::Shell::current_shell().is_some() {
        hide();
    } else {
        crate::quit::request();
    }
}

/// Welcome fits its content and takes half the chosen screen's height.
fn welcome_size() -> nsh_core::geometry::Size<Points> {
    crate::screens::preferred().map_or(size(px(WELCOME_WIDTH), px(800.0)), |screen| {
        size(
            px(WELCOME_WIDTH.min(screen.bounds.size.width.0.max(800.0))),
            px((screen.bounds.size.height.0 / 2.0).max(600.0)),
        )
    })
}

/// Welcome's window: the app's first window, or one opened beside a
/// project window.
pub fn welcome_window() -> impl IntoElement {
    let w = Welcome::shared();
    provide_context(w.clone());
    let this_window = desktop::current_window();
    crate::screens::follow(&this_window);
    look::liquid::follow_window(this_window.clone().into());
    WINDOW.with(|cell| *cell.borrow_mut() = Some((this_window.clone(), w.clone())));
    match OPEN_PAGE.take() {
        Some((page, Some(host))) => w.show_page_on(page, &host),
        Some((page, None)) => w.show_page(page),
        None => {}
    }

    let mut bar = TitleBarOptions::default();
    bar.style = TitleBarStyle::Hidden;
    bar.height = Some(px(look::TITLE_BAR));
    bar.controls_offset = Some(point(px(12.0), px(10.0)));
    let mut attributes = WindowAttributes::default();
    attributes.title = Some(WELCOME_TITLE.into());
    attributes.title_bar = Some(bar);
    attributes.min_size = Some(Some(size(px(800.0), px(600.0))));
    // Closing Welcome hides it while a project window is open; with none,
    // it quits (`docs/decisions/window.md`).
    attributes.close_on_press = Some(false);
    this_window.set(attributes);
    this_window.on_close_press(|_| close_pressed());
    crate::quit::install();
    cleanup(|| WINDOW.with(|cell| *cell.borrow_mut() = None));

    crate::menus::bind_welcome_keys();
    checks::start(&w);
    // The first time Sandhill runs, where R and Python come from.
    ready::offer_first_setup(&w);

    // The list of devices connects each device it should, as Welcome first
    // opens and as servers are added, and keeps its links after Welcome
    // closes.
    w.devices.start();
    // Each connected device's projects read again, as bringing Welcome
    // back does (`show`): the main window may have read them before
    // Welcome opened, and with nothing recent Welcome moves to Start an
    // Analysis once they are read (`fetched`).
    w.refresh();

    // Glass as the project windows have it: on Liquid Glass the same two
    // sheets, each on its own slider; else the Mac's blur (`glass.rs`),
    // stripped as today's, with the `wall` colour over it.
    crate::glass::follow();
    crate::live_look::made(move || contents(&w))
}

/// What Welcome's window shows.
fn contents(w: &Welcome) -> View {
    let p = wp();
    view()
        .size_full()
        .bg(look::wall_under_columns)
        .text_color(p.text)
        .font_family(look::UI_FONT)
        // General's Ligatures, which every code text inherits.
        .inline_style(look::code_ligatures_style)
        .text_size(move || px(look::body()))
        .line_height(look::interface_line())
        .child(crate::screens::title_drag_owner())
        .child(grounds())
        .child(
            view()
                .flex_row()
                .flex_1()
                .w_full()
                .child(sidebar(w))
                .child(content(w)),
        )
        .child(title_strip(w))
        .child(menus(w))
        .child(dialogs(w))
        .child(folder_dialog::render(w))
        // The quit question, here while no main window is open.
        .child(crate::quit::card(|| {
            crate::shell::Shell::current_shell().is_none()
        }))
}

/// Welcome's Liquid Glass: the left column's sheet under the sidebar and the
/// middle column's under the page, as in a project's window (Juanjose,
/// 2026-12-31, Q1730). Nothing without Liquid Glass.
fn grounds() -> View {
    use look::liquid::{Sheet, ground};
    view()
        .absolute()
        .inset_0()
        .flex_row()
        .pointer_events(PointerEvents::None)
        .z_index(-1)
        .child(
            ground(Sheet::Left)
                .test_id("welcome-glass-left")
                .w(px(SIDEBAR_WIDTH))
                .h_full(),
        )
        .child(
            ground(Sheet::Middle)
                .test_id("welcome-glass-middle")
                .flex_1()
                .h_full(),
        )
}

// ---- Sidebar -----------------------------------------------------------

fn sidebar_heading(label: &str) -> View {
    view()
        .px(px(look::GAP_8))
        .py(px(look::GAP_6))
        .test_id(&format!("sidebar-{}", label.to_lowercase()))
        .child(
            text(label.to_string())
                .text_size(move || px(look::group_heading()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(wp().muted),
        )
}

/// A sidebar row; the selected page and device are raised and neutral,
/// like the picked tab (Juanjose, 2026-11-26; they were filled with the
/// accent).
fn sidebar_row(name: &str, label: &str, selected: bool) -> View {
    let p = wp();
    let fg = if selected { p.text } else { p.muted };
    let row = view()
        .flex_row()
        .items_center()
        .min_h(move || px(look::row()))
        .px(px(look::GAP_8))
        .gap(move || px(look::icon_gap()))
        .rounded(px(look::CONTROL_RADIUS))
        .role(AccessibilityRole::Button)
        .label(label.to_string())
        .active(|s| s.opacity(0.8))
        .child(icon(name, look::icon, fg))
        .child(line_text(label, fg));
    if selected {
        look::selected(row)
    } else {
        row.hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
    }
}

fn line_text(label: &str, color: AdaptiveColor) -> Text {
    widgets::line(label).text_color(color)
}

fn page_row(w: &Welcome, page: Page, name: &str, label: &str, also: &[Page]) -> View {
    let current = w.page.get();
    let selected = current == page || also.contains(&current);
    let w = w.clone();
    let id = format!("page-{}", format!("{page:?}").to_lowercase());
    sidebar_row(name, label, selected)
        .test_id(&id)
        .on_press(move || {
            if page == Page::Ready {
                ready::open(&w);
            } else {
                w.show_page(page)
            }
        })
}

fn sidebar(w: &Welcome) -> View {
    let p = wp();
    let rows = w.clone();
    view()
        .bg(|| look::liquid::on_sheet(look::glass_surface()))
        .border_r(px(look::HAIRLINE))
        .border_r_color(p.line)
        .w(px(SIDEBAR_WIDTH))
        .h_full()
        .flex_shrink_0()
        .child(
            scroll().flex_1().test_id("welcome-sidebar").child(
                // No room under the last row: at 600 points high with two
                // devices it ends 2 points above the column's foot, and
                // empty room there would only make the column scroll
                // (Juanjose, 2026-11-27: nothing scrolls on a MacBook).
                view()
                    .px(px(look::PANE_PAD_X))
                    // Clear of the traffic lights, which sit on the sidebar.
                    .pt(px(look::TITLE_BAR + look::PANE_PAD_X))
                    .gap(px(look::GAP_2))
                    .child(dynamic(move || sidebar_rows(&rows))),
            ),
        )
        .child(brand())
}

/// Start (Recent, Start an Analysis, R and Python), Devices (each device,
/// Connect to Server…) and Settings (General, Agents, Resources and
/// Storage, Trusted Folders): ten rows that all show at 600 points high
/// with two devices (Juanjose, 2026-11-27, direction B; again from
/// 2026-12-06, stage 1 of `docs/design/done/welcome-back-plan.md`). Agents' tabs
/// and Sandhill's Files keep their row selected.
fn sidebar_rows(w: &Welcome) -> View {
    let p = wp();
    let _ = w.tick.get();
    let page = w.page.get();
    let selected_host = w.selected_host.get();
    let mut list = view()
        .gap(px(look::GAP_2))
        .child(sidebar_heading("Start"))
        .child(page_row(w, Page::Projects, "history", "Recent", &[]))
        .child(page_row(
            w,
            Page::Analysis,
            "plan",
            "Start an Analysis",
            &[Page::Explore],
        ))
        .child(page_row(w, Page::Ready, "languages", "R and Python", &[]))
        .child(sidebar_heading("Devices").mt(px(look::GAP_12)));
    let machines = w.machines.get();
    for device in w.hosts() {
        let active = device == selected_host && page == Page::Device;
        let link = machines.get(&device).map(|m| &m.link);
        let state = connection_text(link);
        let color = match link {
            Some(Link::Ready) => p.ok,
            Some(Link::Connecting) => p.running,
            Some(Link::Failed(_)) => p.err,
            _ => p.muted,
        };
        let hollow = matches!(link, None | Some(Link::Disconnected));
        let fg = p.text;
        let dot = if matches!(link, Some(Link::Connecting)) {
            // Connecting: the running mark at the dot's size (Juanjose,
            // 2026-12-18).
            look::motion::running_dot(look::BUSY_DOT)
        } else if hollow {
            view()
                .size(px(7.0))
                .rounded_full()
                .border_1()
                .border_color(color)
        } else {
            look::dot(color)
        };
        let (press_w, menu_w) = (w.clone(), w.clone());
        let (press_host, menu_host) = (device.clone(), device.clone());
        let mut row = view()
            .flex_row()
            .items_center()
            .h(move || px(look::row()))
            .flex_shrink_0()
            .px(px(look::GAP_8))
            .gap(move || px(look::icon_gap()))
            .rounded(px(look::CONTROL_RADIUS))
            .role(AccessibilityRole::Button)
            .label(host_label(&device))
            .test_id(&format!("device-{device}"))
            .tip(format!("{}: {state}", host_label(&device)))
            .active(|s| s.opacity(0.8))
            .child(icon(device_icon(&device), look::icon, fg))
            .child(line_text(&host_label(&device), fg).flex_1().min_w(px(0.0)))
            .child(dot)
            .on_press(move |e: &PressEvent| {
                if e.clicks == 2 {
                    press_w.ask_rename(press_host.clone());
                } else {
                    press_w.menu.set(None);
                    press_w.show_device(&press_host);
                }
            })
            .on_context_menu(move |e: &ContextMenuEvent| {
                menu_w
                    .menu
                    .set(Some(Menu::Device(menu_host.clone(), e.page_position)));
            });
        row = if active {
            look::selected(row)
        } else {
            row.hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        };
        list = list.child(row);
    }
    let add = w.clone();
    list.child(
        sidebar_row("add", "Connect to Server…", false)
            .test_id("connect-server")
            .on_press(move || add.ask_server()),
    )
    // Named as Sandhill → Settings… (⌘,), which opens General.
    .child(sidebar_heading("Settings").mt(px(look::GAP_12)))
    .child(page_row(w, Page::General, "settings", "General", &[]))
    .child(page_row(
        w,
        Page::Accounts,
        "agent",
        "Agents",
        &[Page::Skills, Page::Connectors, Page::Usage],
    ))
    .child(page_row(
        w,
        Page::Resources,
        "resources",
        "Resources and Storage",
        &[Page::Footprint],
    ))
    .child(page_row(w, Page::Trusted, "lock", "Trusted Folders", &[]))
}

/// The crane, the version and the line under it, at the sidebar's foot.
fn brand() -> View {
    let p = wp();
    let mut version = view()
        .flex_row()
        .gap(px(5.0))
        .child(text("Sandhill").font_weight(FontWeight::SEMIBOLD))
        .child(text(env!("CARGO_PKG_VERSION")).text_color(p.muted));
    if let Some(build) = option_env!("SANDHILL_COMMIT") {
        version = version.child(widgets::small(
            format!("build {}", build.get(..7).unwrap_or(build)),
            p.muted,
        ));
    }
    view()
        .flex_shrink_0()
        .items_center()
        .gap(px(6.0))
        .p(px(20.0))
        .child(image(brand_icon()).size(px(62.0)))
        .child(version)
        .child(widgets::small("Elegance in discovery.", p.muted).text_center())
}

/// The app's crane icon (`app/assets/brand/icon.png`).
pub fn brand_icon() -> String {
    use base64::Engine as _;
    static URL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    URL.get_or_init(|| {
        let png = include_bytes!("../../assets/brand/icon.png");
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png)
        )
    })
    .clone()
}

// ---- Title strip ---------------------------------------------------------

/// The title strip floating over both columns: the window drags by it,
/// and the theme switch sits at its right. Over the page it is solid, as
/// pane bars are (Juanjose after stage 3, question 380); on Liquid Glass the
/// page fades out under it.
fn title_strip(w: &Welcome) -> View {
    let p = wp();
    let (tick, scrolled) = (w.tick, w.scrolled);
    let theme_w = w.clone();
    view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .h(px(look::TITLE_BAR))
        .child(
            view()
                .absolute()
                .top(px(0.0))
                .bottom(px(0.0))
                .left(px(SIDEBAR_WIDTH))
                .right(px(0.0))
                .bg(move || look::liquid::on_sheet(p.bg))
                .child(look::liquid::scroll_edge(
                    move || scrolled.get(),
                    look::liquid::Edge::Middle,
                )),
        )
        .child(view().absolute().inset_0().window_drag(true))
        .child(
            view()
                .absolute()
                .right(px(look::EDGE))
                .top(px(3.0))
                .h(px(25.0))
                .px(px(2.0))
                .flex_row()
                .items_center()
                .child(dynamic(move || {
                    let _ = tick.get();
                    let is_dark = dark();
                    let w = theme_w.clone();
                    widgets::icon_button(if is_dark { "theme.light" } else { "theme.dark" }, true)
                        .test_id("welcome-theme")
                        .tip(if is_dark {
                            "Switch to the light theme"
                        } else {
                            "Switch to the dark theme"
                        })
                        .on_press(move || w.toggle_theme())
                })),
        )
}

impl Welcome {
    /// The title strip's theme button: the other appearance, saved.
    pub fn toggle_theme(&self) {
        let theme = if dark() { "light" } else { "dark" };
        self.choose_appearance(Some(theme));
    }

    /// General's theme, or the title strip's button: saved and shown at
    /// once in every window.
    pub fn choose_appearance(&self, theme: Option<&str>) {
        prefs::save_appearance(theme);
        set_color_scheme(match theme {
            Some("light") => Appearance::Light,
            Some("dark") => Appearance::Dark,
            _ => Appearance::System,
        });
        self.bump();
    }
}

// ---- The page column -----------------------------------------------------

fn content(w: &Welcome) -> impl IntoElement {
    let this = WINDOW.with(|cell| cell.borrow().as_ref().map(|(win, _)| win.clone()));
    let p = wp();
    let page_w = w.clone();
    let problem = w.problem;
    let page = w.page;
    let scrolled = w.scrolled;
    let drop_w = w.clone();
    scroll()
        .flex_1()
        .h_full()
        .bg(move || look::liquid::on_sheet(p.bg))
        .element_ref(&w.page_scroll())
        .on_scroll(move |e: &ScrollEvent| {
            let now = e.offset.y.0 > 0.5;
            if scrolled.get_untracked() != now {
                scrolled.set(now);
            }
        })
        .test_id("welcome-page")
        // Folders dragged from Finder open as projects on this Mac, and
        // tables in Explore a Table (Juanjose, 2026-11-19).
        .on_file_drop(move |e: &FileDropEvent| {
            let (folders, files): (Vec<String>, Vec<String>) = e
                .uris
                .iter()
                .filter_map(|uri| file_url_path(uri))
                .partition(|path| std::path::Path::new(path).is_dir());
            if !folders.is_empty() {
                drop_w.open_projects_at(sandhill_link::LOCAL.to_string(), folders);
            } else if !files.is_empty() {
                crate::quick::welcome::quick_open(&drop_w, files);
            }
        })
        .child(
            view()
                .w_full()
                .px(px(CONTENT_PAD))
                .pb(px(CONTENT_PAD))
                .pt(px(look::TITLE_BAR + CONTENT_PAD))
                .child(
                    view()
                        .w_full()
                        .max_w(px(CONTENT_WIDTH))
                        // At least the window's height, so the footnote sits
                        // at its foot.
                        .min_h(move || {
                            // Welcome's own window, not the app's first.
                            let h = this
                                .as_ref()
                                .and_then(|w| w.state())
                                .map(|s| s.content_bounds.size.height.0)
                                .filter(|h| *h > 0.0)
                                .unwrap_or_else(|| window().height.0);
                            px((h - look::TITLE_BAR - 2.0 * CONTENT_PAD).max(0.0))
                        })
                        .child(ready::interrupted_notice(w))
                        .child(dynamic(move || page_view(&page_w)))
                        .child(dynamic(move || {
                            problem.get().map(|message| {
                                text(message)
                                    .mt(px(look::GAP_12))
                                    .text_color(p.err)
                            })
                        }))
                        .child(view().flex_1().min_h(px(28.0)))
                        .child(dynamic(move || {
                            matches!(page.get(), Page::Projects | Page::Device).then(|| {
                                widgets::small(
                                    "Kernels keep running after you close a project, except an R or Python that only a Guide or an explored table used. Reopening it reattaches to them and restores your tabs.",
                                    p.muted,
                                )
                            })
                        })),
                ),
        )
}

fn page_view(w: &Welcome) -> AnyElement {
    match w.page.get() {
        Page::Projects => projects::recent_page(w),
        Page::Device => projects::device_page(w),
        Page::Trusted => trusted::page(w),
        Page::General => general::page(w),
        Page::Resources => resources::page(w),
        Page::Footprint => footprint::page(w),
        Page::Analysis => start_analysis::page(w),
        Page::Explore => crate::quick::welcome::page(w),
        Page::Ready => ready::page(w),
        page @ (Page::Accounts | Page::Skills | Page::Connectors | Page::Usage) => {
            agent_pages::page(w, page)
        }
    }
}

// ---- Overlays ------------------------------------------------------------

/// The install confirmation in a card, with a made-up plan whose choices
/// can be clicked (the check aid's picture of it).
fn install_sample(w: &Welcome) -> AnyElement {
    let plan = signal(install_confirm::sample_plan());
    let (cancel, run, close) = (w.clone(), w.clone(), w.clone());
    let space = w.clone();
    let actions = install_confirm::Actions {
        cancel: Rc::new(move || cancel.close_dialog()),
        run: Rc::new(move || run.close_dialog()),
        space: Rc::new(move || {
            space.close_dialog();
            space.show_page(Page::Resources);
        }),
        pick: Rc::new(move |_, choice: install_confirm::Choice| {
            plan.update(|p| choice.apply(&mut p.change))
        }),
    };
    let card = view()
        .child(widgets::dialog_title("Install Packages"))
        .child(dynamic(move || {
            install_confirm::packages(
                &[install_confirm::Review::Ready(plan.get())],
                &[],
                &[],
                &actions,
            )
        }));
    widgets::dialog(card, move || close.close_dialog())
}

fn menus(w: &Welcome) -> AnyElement {
    let w = w.clone();
    dynamic(move || {
        w.menu.get().map(|menu| match menu {
            Menu::Device(host, at) => devices::device_menu(&w, host, at),
            Menu::Project { host, path, at } => projects::project_menu(&w, host, path, at),
        })
    })
}

fn dialogs(w: &Welcome) -> AnyElement {
    let w = w.clone();
    dynamic(move || {
        w.dialog.get().map(|dialog| match dialog {
            Dialog::Server => devices::server_dialog(&w),
            Dialog::Rename(host) => devices::rename_dialog(&w, host),
            Dialog::Icon(host, path) => projects::icon_dialog(&w, host, path),
            Dialog::PendingFolder(host) => devices::pending_folder_dialog(&w, host),
            Dialog::InstallSample => install_sample(&w),
        })
    })
}

/// The path of a `file:` URL, its %-escapes decoded.
pub(crate) fn file_url_path(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    // The old decoder checked both candidate hex bytes as UTF-8 first.
    if rest.match_indices('%').any(|(at, _)| {
        rest.as_bytes()
            .get(at + 1..at + 3)
            .is_some_and(|pair| std::str::from_utf8(pair).is_err())
    }) {
        return None;
    }
    let rest = sandhill_daemon::url::legacy_escapes(rest);
    let path = percent_encoding::percent_decode_str(&rest)
        .decode_utf8()
        .ok()?;
    Some(path.trim_end_matches('/').to_string()).filter(|p| !p.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn percent_encoding_welcome_file_urls() {
        assert_eq!(
            file_url_path("file://localhost/é+%2b%C3%A4%+A%é%ZZ%2%//").as_deref(),
            Some("/é++ä\n%é%ZZ%2%")
        );
        assert_eq!(file_url_path("file:///%"), Some("/%".into()));
        for bad in ["%aé", "%€", "%FF"] {
            assert_eq!(file_url_path(&format!("file:///{bad}")), None, "{bad}");
        }
    }

    #[test]
    fn a_projects_state_reads_in_a_few_quiet_words() {
        let session = |id: &str, language: &str, created_ms: i64, project: &str| SessionInfo {
            id: id.into(),
            kernel: format!("{language}-kernel"),
            language: language.into(),
            cwd: project.into(),
            pid: None,
            status: SessionStatus::Running,
            created_ms,
            ended_ms: None,
            last_seq: 0,
            project: Some(project.into()),
            pending_runs: 0,
            language_version: None,
            guide: false,
            used: false,
        };
        let agent = |kind: &str, title: &str, state: &str, project: &str| {
            serde_json::from_value::<TerminalInfo>(serde_json::json!({
                "id": format!("{title}-{state}"),
                "kind": kind,
                "title": title,
                "cwd": project,
                "project": project,
                "created_ms": 0,
                "running": true,
                "end": 0,
                "agent": {"state": state},
            }))
            .unwrap()
        };
        let work = project_work(
            &[
                session("a", "python", 2, "/p"),
                session("b", "r", 1, "/p"),
                session("c", "R", 3, "/p"),
                session("d", "r", 1, "/q"),
            ],
            &[
                agent("codex", "Codex", "waiting", "/p"),
                agent("claude", "Claude Code", "busy", "/p"),
                agent("codex", "Codex", "idle", "/r"),
            ],
            &Default::default(),
        );
        let p = &work["/p"];
        assert!(p.waiting());
        assert_eq!(
            p.words(),
            "Codex waiting for you · Claude Code working · R and Python running"
        );
        assert_eq!(work["/q"].words(), "R running");
        assert!(!work["/q"].waiting());
        assert_eq!(work["/r"].words(), "Codex ready");
        assert!(Work::default().words().is_empty());
        // The R that a Guide's step runs in isn't said beside the step.
        let step = ["d".to_string()].into();
        let work = project_work(&[session("d", "r", 1, "/q")], &[], &step);
        assert!(work.is_empty());
    }

    #[test]
    fn automatic_connections_default_on_but_respect_each_server() {
        let preferences = [
            ("lab".into(), false),
            ("cluster".into(), true),
            (sandhill_link::LOCAL.into(), false),
        ]
        .into();
        assert!(!auto_connect_host("lab", &preferences));
        assert!(auto_connect_host("cluster", &preferences));
        assert!(auto_connect_host("new-server", &preferences));
        assert!(auto_connect_host(sandhill_link::LOCAL, &preferences));
    }

    #[test]
    fn devices_are_local_first_then_unique_sorted_servers() {
        let servers = ["zebra", "lab", "local", "lab"].map(str::to_string);
        assert_eq!(ordered_hosts(&servers), ["local", "lab", "zebra"]);
    }

    #[test]
    fn connection_subtitles_distinguish_idle_connecting_and_failure() {
        assert_eq!(connection_text(None), "Not connected");
        assert_eq!(connection_text(Some(&Link::Disconnected)), "Not connected");
        assert_eq!(connection_text(Some(&Link::Connecting)), "Connecting…");
        assert_eq!(
            connection_text(Some(&Link::Failed("SSH unavailable".into()))),
            "Connection failed: SSH unavailable"
        );
        assert_eq!(
            connected_summary(Some(3), 2),
            "Connected · 3 projects · 2 kernels running"
        );
        assert_eq!(
            connected_summary(Some(1), 1),
            "Connected · 1 project · 1 kernel running"
        );
        assert_eq!(connected_summary(None, 0), "Connected · 0 kernels running");
    }

    /// What a connected server works without says which helper and why,
    /// and what that turns off until the next Connect (Q707).
    #[test]
    fn the_missing_line_names_each_helper_why_and_what_is_off() {
        use sandhill_link::{Helper, Missing, Why};
        let missing = |list: &[(Helper, Why)]| {
            let list: Vec<Missing> = list
                .iter()
                .map(|&(helper, why)| Missing { helper, why })
                .collect();
            missing_line(&list)
        };
        assert_eq!(missing(&[]), None);
        assert_eq!(
            missing(&[(Helper::Ty, Why::Damaged)]).as_deref(),
            Some(
                "ty couldn't be downloaded (it arrived damaged), so Python's language server is off here until you reconnect."
            )
        );
        assert_eq!(
            missing(&[(Helper::Ruff, Why::Damaged)]).as_deref(),
            Some(
                "ruff couldn't be downloaded (it arrived damaged), so Python's language server is off here until you reconnect."
            )
        );
        assert_eq!(
            missing(&[(Helper::Ark, Why::Damaged)]).as_deref(),
            Some(
                "Ark couldn't be downloaded (it arrived damaged), so the Ark R kernel and R's language server are off here until you reconnect."
            )
        );
        assert_eq!(
            missing(&[(Helper::Ty, Why::Damaged), (Helper::Ruff, Why::Damaged)]).as_deref(),
            Some(
                "ty and ruff couldn't be downloaded (they arrived damaged), so Python's language server is off here until you reconnect."
            )
        );
        assert_eq!(
            missing(&[
                (Helper::Ark, Why::NotInstalled),
                (Helper::Ty, Why::NotDownloaded)
            ])
            .as_deref(),
            Some(
                "ty couldn't be downloaded, and Ark couldn't be installed, so the Ark R kernel, R's language server and Python's language server are off here until you reconnect."
            )
        );
    }

    #[test]
    fn says_when_projects_were_opened() {
        let now = chrono::Local
            .with_ymd_and_hms(2026, 11, 2, 15, 0, 0)
            .unwrap();
        let ms = |m: u32, d: u32, h: u32| {
            chrono::Local
                .with_ymd_and_hms(2026, m, d, h, 0, 0)
                .unwrap()
                .timestamp_millis()
        };
        assert_eq!(opened_ago(ms(11, 2, 1), now), "opened today");
        assert_eq!(opened_ago(ms(11, 1, 23), now), "opened yesterday");
        assert_eq!(opened_ago(ms(10, 30, 23), now), "opened 3 days ago");
        assert!(opened_ago(ms(10, 12, 0), now).starts_with("opened Oct"));
    }

    /// A Welcome window over a list of devices of the test's own (no
    /// settings read, nothing connected), closed for real while a link is
    /// being made and work runs on the list (as an install, a stop or a
    /// sign-in do). Then what is left.
    #[component]
    fn WelcomeCloses() -> impl IntoElement {
        let devices = Owner::detached().run(|| {
            Devices::with_settings(vec!["lab".into()], BTreeMap::new(), Default::default())
        });
        let (open, done, attempt) = (signal(true), signal(false), signal(None::<u64>));
        let window = devices.clone();
        let after = devices.clone();
        spawn(async move {
            timer(std::time::Duration::from_millis(50)).await;
            open.set(false);
        });
        view()
            .child(when(
                move || open.get(),
                move || {
                    // Welcome's window: a view made in the window's owner.
                    let w = Welcome::new(window.clone());
                    attempt.set(Some(w.set_machine("lab", Link::Connecting)));
                    w.devices.task(async move {
                        timer(std::time::Duration::from_millis(300)).await;
                        done.set(true);
                    });
                    text("Welcome open")
                },
            ))
            .child(dynamic(move || {
                let kept = after.machine("lab").is_some_and(|m| {
                    Some(m.attempt) == attempt.get() && m.link == Link::Connecting
                });
                text(format!(
                    "closed {} · work done {} · link kept {kept}",
                    !open.get(),
                    done.get()
                ))
            }))
    }

    #[test]
    fn closing_welcome_keeps_the_lists_links_and_work() {
        let mut config =
            nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<WelcomeCloses>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = size(px(600.0), px(200.0));
        let mut app = nsh_testing::Headless::start(config).unwrap();
        app.wait_for_within(
            "text:closed true · work done true · link kept true",
            std::time::Duration::from_secs(5),
        )
        .unwrap();
    }

    #[test]
    fn welcome_is_as_wide_as_its_sidebar_and_widest_page() {
        assert_eq!(WELCOME_WIDTH, 1036.0);
        assert_eq!(parent_of("/a/b"), "/a");
        assert_eq!(parent_of("/a"), "/");
        assert_eq!(base_name("/a/gbm/"), "gbm");
    }
}
