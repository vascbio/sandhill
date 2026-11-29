//! Welcome: a glass device sidebar and a solid, settings-style page column,
//! ported during phase 5 of
//! `docs/design/done/nsh-rewrite-plan.md`. Disconnecting only releases
//! Welcome's own link, never work on a device.
//!
//! Welcome is its own window (`docs/decisions/window.md`): the one the app
//! starts on, 1036 wide and half the display high, never smaller than
//! 800 × 600. A project chosen here opens in a project window and Welcome
//! hides; closing the last project window brings it back; closing Welcome
//! with no project open quits.
//!
//! The guided-work pages (Start an Analysis, Explore a Table, R and Python)
//! are phase 6's; Start an Analysis is `start_analysis`.

mod agent_pages;
pub mod checks;
mod devices;
pub mod folder_dialog;
mod footprint;
mod footprint_reads;
mod general;
pub mod install_confirm;
pub mod install_job;
/// This Mac's settings.
pub use crate::settings as prefs;
pub mod project_settings;
pub(crate) mod projects;
pub mod ready;
mod resources;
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
use sandhill_proto::{
    Call, PingReply, ProjectInfo, SessionInfo, SessionStatus, TerminalInfo, TrustedFolder,
};

use crate::daemon::Daemon;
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

/// A device's link from Welcome.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Link {
    Disconnected,
    Connecting,
    Failed(String),
    Ready,
}

/// A device's connection (kept while Welcome is open), its recent
/// projects, running kernels and conversations.
#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub link: Link,
    pub attempt: u64,
    pub home: Option<String>,
    pub recent: Option<Result<Vec<ProjectInfo>, String>>,
    pub sessions: Vec<SessionInfo>,
    pub terminals: Vec<TerminalInfo>,
}

impl Machine {
    fn new(link: Link, attempt: u64) -> Self {
        Machine {
            link,
            attempt,
            home: None,
            recent: None,
            sessions: Vec::new(),
            terminals: Vec::new(),
        }
    }

    pub fn ready(&self) -> bool {
        self.link == Link::Ready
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

/// Welcome's state. Cheap to copy: signals are handles and the rest is
/// shared.
#[derive(Clone)]
pub struct Welcome {
    pub servers: Signal<Vec<String>>,
    pub auto_connect: Signal<BTreeMap<String, bool>>,
    pub pinned: Signal<prefs::ProjectPins>,
    /// The device chosen in Welcome: its row, and the device every page
    /// about one device shows (Agents and its tabs, R and Python, Sandhill's
    /// Files), with the same device tabs on each (Juanjose, 2026-11-27).
    pub selected_host: Signal<String>,
    pub page: Signal<Page>,
    pub machines: Signal<HashMap<String, Machine>>,
    pub dialog: Signal<Option<Dialog>>,
    pub menu: Signal<Option<Menu>>,
    /// A project folder being deleted, asked in its row: host and folder.
    pub deleting: Signal<Option<(String, String)>>,
    /// The page's problem: belongs to the visit that started the action.
    pub problem: Signal<Option<String>>,
    /// Settings → Trusted Folders: each connected device's list, or why it
    /// could not be read.
    pub trusted: Signal<HashMap<String, Result<Vec<TrustedFolder>, String>>>,
    /// Bumped when a name, icon or setting changes, so what shows it draws
    /// again.
    pub tick: Signal<u64>,
    /// Recent's words for a full pipeline, by device and project, and when
    /// each was last asked for.
    pub pipeline_words: Signal<HashMap<String, (String, bool)>>,
    pipeline_asked: Rc<std::cell::RefCell<HashMap<String, std::time::Instant>>>,
    /// The Connect to Server field, its problem, and the server being
    /// connected.
    pub server_text: Signal<String>,
    pub server_problem: Signal<Option<String>>,
    pub connecting_server: Signal<Option<String>>,
    /// The rename field.
    pub rename_text: Signal<String>,
    /// The project windows open now (host, folder), as they report it.
    pub open: Signal<Vec<(String, String)>>,
    /// Server folder dialog, when one is open.
    pub folder: Signal<Option<folder_dialog::FolderDialog>>,
    pub resources: resources::Resources,
    pub footprint: footprint::FootprintPage,
    pub general: general::GeneralState,
    /// Start → R and Python.
    pub ready: ready::Ready,
    /// Start an Analysis → A study in GEO.
    pub geo: start_analysis::geo::Geo,
    pub(crate) agent_login: Signal<Option<agent_pages::Login>>,
    /// Start an Analysis → Explore a Table (`crate::quick::welcome`).
    pub explore: crate::quick::welcome::ExploreState,
    pub content_scroll: ElementRef,
    inner: Rc<Inner>,
}

struct Inner {
    owner: Owner,
    daemons: RefCell<HashMap<String, (u64, Rc<Daemon>)>>,
    attempt: Cell<u64>,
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
    /// The Welcome window, and its state while it is built.
    static WINDOW: RefCell<Option<(WindowRef, Welcome)>> = const { RefCell::new(None) };
    /// Every project window's workbench, as it opened.
    static PROJECTS: RefCell<Vec<Workbench>> = const { RefCell::new(Vec::new()) };
}

impl Welcome {
    fn new() -> Self {
        Welcome {
            servers: signal(prefs::servers()),
            auto_connect: signal(prefs::server_auto_connect()),
            pinned: signal(prefs::pinned_projects()),
            selected_host: signal(sandhill_link::LOCAL.to_string()),
            page: signal(Page::Projects),
            machines: signal(HashMap::new()),
            dialog: signal(None),
            menu: signal(None),
            deleting: signal(None),
            problem: signal(None),
            trusted: signal(HashMap::new()),
            tick: signal(0),
            pipeline_words: signal(HashMap::new()),
            pipeline_asked: Rc::default(),
            server_text: signal(String::new()),
            server_problem: signal(None),
            connecting_server: signal(None),
            rename_text: signal(String::new()),
            open: signal(open_projects()),
            folder: signal(None),
            resources: resources::Resources::new(),
            footprint: footprint::FootprintPage::new(),
            general: general::GeneralState::new(),
            ready: ready::Ready::new(),
            geo: start_analysis::geo::Geo::new(),
            agent_login: signal(None),
            explore: crate::quick::welcome::ExploreState::new(),
            content_scroll: element_ref(),
            inner: Rc::new(Inner {
                owner: Owner::current(),
                daemons: RefCell::default(),
                attempt: Cell::default(),
                server_attempt: Cell::default(),
                problem_generation: Cell::default(),
                page_chosen: Cell::default(),
                opening: Cell::default(),
            }),
        }
    }

    /// Runs work for the lifetime of Welcome, including after a row or
    /// menu that started it has been redrawn.
    fn task(&self, future: impl std::future::Future<Output = ()> + 'static) {
        self.inner.owner.run(|| spawn(future));
    }

    /// The Welcome of this app, while its window is open.
    pub fn current() -> Option<Welcome> {
        WINDOW.with(|w| w.borrow().as_ref().map(|(_, s)| s.clone()))
    }

    pub fn bump(&self) {
        self.tick.update(|t| *t += 1);
    }

    /// This Mac first, then saved servers alphabetically.
    pub fn hosts(&self) -> Vec<String> {
        ordered_hosts(&self.servers.get())
    }

    pub fn hosts_untracked(&self) -> Vec<String> {
        ordered_hosts(&self.servers.get_untracked())
    }

    /// Only live device connections.
    pub fn connected_daemons(&self) -> Vec<(String, Rc<Daemon>)> {
        let ready: Vec<String> = self.machines.with_untracked(|m| {
            m.iter()
                .filter(|(_, m)| m.ready())
                .map(|(h, _)| h.clone())
                .collect()
        });
        ready
            .into_iter()
            .filter_map(|h| self.daemon(&h).map(|d| (h, d)))
            .collect()
    }

    pub fn daemon(&self, host: &str) -> Option<Rc<Daemon>> {
        let attempt = self
            .machines
            .with_untracked(|m| m.get(host).filter(|m| m.ready()).map(|m| m.attempt))?;
        self.inner
            .daemons
            .borrow()
            .get(host)
            .filter(|(a, _)| *a == attempt)
            .map(|(_, d)| d.clone())
    }

    fn next_attempt(&self) -> u64 {
        let n = self.inner.attempt.get() + 1;
        self.inner.attempt.set(n);
        n
    }

    fn set_machine(&self, host: &str, link: Link) -> u64 {
        let attempt = self.next_attempt();
        self.machines.update(|m| {
            m.insert(host.to_string(), Machine::new(link, attempt));
        });
        attempt
    }

    pub fn machine(&self, host: &str) -> Option<Machine> {
        self.machines.with(|m| m.get(host).cloned())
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
            self.content_scroll
                .scroll_to(point(px(0.0), px(0.0)), false);
        }
        if page != Page::Resources {
            self.resources.leave();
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

    /// Reads each connected device's projects and kernels again.
    pub fn refresh(&self) {
        let hosts: Vec<String> = self
            .machines
            .with_untracked(|m| m.keys().cloned().collect());
        for host in hosts {
            self.fetch(host);
        }
    }

    /// Reads a connected device's home, recent projects, kernels and
    /// conversations.
    pub fn fetch(&self, host: String) {
        let Some(daemon) = self.daemon(&host) else {
            return;
        };
        let Some(attempt) = self.machine_attempt(&host) else {
            return;
        };
        let ping = daemon.call::<PingReply>(Call::Ping);
        let recent = daemon.call::<Vec<ProjectInfo>>(Call::ListRecentProjects);
        let sessions = daemon.call::<Vec<SessionInfo>>(Call::ListSessions);
        let terminals = daemon.call::<Vec<TerminalInfo>>(Call::ListTerminals);
        let w = self.clone();
        // Welcome's owner: a sidebar row asks as the page changes, which
        // draws the row again (`crate::tasks`).
        self.task(async move {
            let (ping, recent, sessions, terminals) =
                (ping.await, recent.await, sessions.await, terminals.await);
            let nothing_recent = host == sandhill_link::LOCAL
                && prefs::quick_sessions().is_empty()
                && recent.as_ref().is_ok_and(|list| list.is_empty());
            let mut current = false;
            w.machines.update(|m| {
                if let Some(machine) = m.get_mut(&host)
                    && machine.attempt == attempt
                    && machine.ready()
                {
                    current = true;
                    if let Ok(ping) = ping {
                        machine.home = Some(ping.home);
                    }
                    machine.recent = Some(recent.map_err(|err| format!("{err:#}")));
                    machine.sessions = sessions.unwrap_or_default();
                    machine.terminals = terminals.unwrap_or_default();
                }
            });
            // With nothing recent on this Mac, Welcome opens on Start an
            // Analysis (Juanjose, 2026-11-21).
            if current
                && nothing_recent
                && !w.inner.page_chosen.get()
                && w.page.get_untracked() == Page::Projects
            {
                w.page.set(Page::Analysis);
            }
        });
    }

    fn machine_attempt(&self, host: &str) -> Option<u64> {
        self.machines
            .with_untracked(|m| m.get(host).map(|m| m.attempt))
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

    /// The projects open in project windows: (window's workbench, host,
    /// folder).
    pub fn projects_open(&self) -> Vec<(Workbench, String, String)> {
        PROJECTS.with(|p| {
            p.borrow()
                .iter()
                .filter_map(|wb| {
                    wb.project_path()
                        .map(|path| (wb.clone(), wb.host.clone(), path))
                })
                .collect()
        })
    }

    /// Opens folders as projects, each in a project window (`open_from_start`).
    pub fn open_projects_at(&self, host: String, paths: Vec<String>) {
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
            let w = self.clone();
            // The folder dialog can stay open while the page draws again.
            self.task(async move {
                let picked = crate::checks::pick_paths(
                    nsh_core::file_dialog::OpenDialog::folders().button_label("Open"),
                )
                .await;
                match picked {
                    Ok(Some(paths)) => {
                        let paths: Vec<String> = paths
                            .into_iter()
                            .map(|p| p.to_string_lossy().into_owned())
                            .collect();
                        w.open_projects_at(host, paths);
                    }
                    Ok(None) => {}
                    Err(err) => w
                        .problem
                        .set(Some(format!("Could not show the folder dialog: {err}"))),
                }
            });
            return;
        }
        self.open_server_chooser(host);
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

    pub fn set_pin(&self, host: &str, path: &str, pinned: bool) {
        self.pinned.update(|pins| {
            let set = pins.entry(host.to_string()).or_default();
            if pinned {
                set.insert(path.to_string());
            } else {
                set.remove(path);
            }
            if set.is_empty() {
                pins.remove(host);
            }
        });
        prefs::save_pinned_projects(&self.pinned.get_untracked());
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

/// The projects whose full pipeline runs now (its job, "Full pipeline").
pub fn pipeline_jobs(terminals: &[TerminalInfo]) -> std::collections::BTreeSet<String> {
    terminals
        .iter()
        .filter(|t| t.running && t.title == "Full pipeline")
        .filter_map(|t| t.project.clone())
        .collect()
}

/// Recent's quiet words for a project's full pipeline: "Full pipeline: 4
/// of 12 samples", "Counts ready", "Stopped: no space left" (with the
/// waiting mark); none before it starts.
pub fn pipeline_word(state: &sandhill_proto::PipelineRunState) -> Option<(String, bool)> {
    use sandhill_proto::{PipelineFailureKind, PipelineStage};
    if state.atac.is_some() {
        return None;
    }
    let n = state.samples.len();
    match state.stage {
        PipelineStage::NotStarted => None,
        PipelineStage::Done => Some(("Counts ready".into(), false)),
        PipelineStage::Stopped | PipelineStage::Failed if state.counts.is_some() => {
            Some(("Counts ready".into(), false))
        }
        PipelineStage::Stopped | PipelineStage::Failed => {
            if state
                .failures
                .iter()
                .any(|f| f.kind == PipelineFailureKind::Disk)
            {
                Some(("Stopped: no space left".into(), true))
            } else {
                Some((
                    format!("Stopped: {} of {n} done", state.completed_samples),
                    true,
                ))
            }
        }
        _ => Some((
            format!(
                "Full pipeline: {} of {n} {}",
                state.completed_samples,
                if n == 1 { "sample" } else { "samples" }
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

impl Welcome {
    pub fn recent_cell_reads(&self, host: &str, path: &str) -> Option<(String, bool)> {
        let key = format!("reads\n{host}\n{path}");
        let running = self.machines.with_untracked(|machines| {
            machines.get(host).is_some_and(|machine| {
                machine.terminals.iter().any(|job| {
                    job.running
                        && job.title == "Count the reads"
                        && job.project.as_deref() == Some(path)
                })
            })
        });
        let prior = self.pipeline_words.with(|words| words.get(&key).cloned());
        let was_running = prior
            .as_ref()
            .is_some_and(|(word, _)| word.starts_with("Counting:"));
        let stale = self.pipeline_asked.borrow().get(&key).is_none_or(|at| {
            (running || was_running) && at.elapsed() > std::time::Duration::from_secs(5)
        });
        if stale && let Some(daemon) = self.daemon(host) {
            self.pipeline_asked
                .borrow_mut()
                .insert(key.clone(), std::time::Instant::now());
            let call =
                daemon.call::<sandhill_proto::ReadsRunState>(sandhill_proto::Call::ReadsState {
                    project: path.to_owned(),
                });
            let words = self.pipeline_words;
            crate::tasks::lasting(async move {
                if let Ok(state) = call.await {
                    words.update(|values| {
                        if let Some(word) = cell_reads_word(&state) {
                            values.insert(key, word);
                        } else {
                            values.remove(&key);
                        }
                    });
                }
            });
        }
        prior
    }

    /// Recent's words for a project's full pipeline, read once, and again
    /// every 20 seconds while its job runs; the row draws again when they
    /// come (a tracked read).
    pub fn pipeline_line(&self, host: &str, path: &str, running: bool) -> Option<(String, bool)> {
        let key = format!("{host}\n{path}");
        let stale = self
            .pipeline_asked
            .borrow()
            .get(&key)
            .is_none_or(|at| running && at.elapsed() > std::time::Duration::from_secs(20));
        if stale && let Some(daemon) = self.daemon(host) {
            self.pipeline_asked
                .borrow_mut()
                .insert(key.clone(), std::time::Instant::now());
            let call = daemon.call::<sandhill_proto::PipelineRunState>(
                sandhill_proto::Call::PipelineState {
                    project: path.to_string(),
                },
            );
            let words = self.pipeline_words;
            let key2 = key.clone();
            crate::tasks::lasting(async move {
                if let Ok(state) = call.await {
                    words.update(|w| match pipeline_word(&state) {
                        Some(word) => {
                            w.insert(key2, word);
                        }
                        None => {
                            w.remove(&key2);
                        }
                    });
                }
            });
        }
        self.pipeline_words.with(|w| w.get(&key).cloned())
    }
}

/// What runs in each project folder: its live kernels and its running
/// agents (not shells or jobs).
pub fn project_work(
    sessions: &[SessionInfo],
    terminals: &[TerminalInfo],
) -> BTreeMap<String, Work> {
    let mut work: BTreeMap<String, Work> = BTreeMap::new();
    let mut sessions: Vec<&SessionInfo> = sessions.iter().collect();
    sessions.sort_by_key(|s| s.created_ms);
    for session in sessions {
        if session.status == SessionStatus::Ended {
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

/// The project windows open now, by host and folder.
fn open_projects() -> Vec<(String, String)> {
    PROJECTS.with(|p| {
        p.borrow()
            .iter()
            .filter_map(|wb| wb.project_path().map(|path| (wb.host.clone(), path)))
            .collect()
    })
}

fn projects_changed() {
    if let Some(w) = Welcome::current() {
        w.open.set(open_projects());
    }
}

/// Called by each project window as it opens: Welcome lists its project
/// as Open, and brings itself back when the last one closes.
pub fn project_window_opened(wb: &Workbench) {
    PROJECTS.with(|p| p.borrow_mut().push(wb.clone()));
    let project = wb.project;
    effect(move || {
        let _ = project.get();
        untracked(projects_changed);
    });
    let gone = wb.clone();
    cleanup(move || {
        PROJECTS.with(|p| {
            p.borrow_mut()
                .retain(|w| !Rc::ptr_eq(&w.window, &gone.window))
        });
        projects_changed();
        if PROJECTS.with(|p| p.borrow().is_empty()) {
            show();
        }
    });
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
            .title("Welcome to Sandhill")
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

/// Welcome's first height before the app runs: half the main display's,
/// at least 600 (`docs/decisions/window.md`).
pub fn opening_height() -> i32 {
    use nsh_platform_macos::objc2::MainThreadMarker;
    let Some(mtm) = MainThreadMarker::new() else {
        return 800;
    };
    objc2_app_kit::NSScreen::mainScreen(mtm)
        .map(|s| (s.frame().size.height / 2.0).max(600.0) as i32)
        .unwrap_or(800)
}

/// Closing Welcome (its red button, Close Window): with a project open it
/// hides; with none, the app quits, asking first (`docs/decisions/window.md`).
pub fn close_pressed() {
    if PROJECTS.with(|p| p.borrow().is_empty()) {
        crate::quit::request();
    } else {
        hide();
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
    let w = Welcome::new();
    provide_context(w.clone());
    let this_window = desktop::current_window();
    crate::screens::follow(&this_window);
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
    attributes.title = Some("Welcome to Sandhill".into());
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

    // Each device it should, connected as Welcome opens and as servers are
    // added.
    let connect = w.clone();
    effect(move || {
        let hosts = connect.hosts();
        let auto = connect.auto_connect.get_untracked();
        untracked(|| {
            for host in hosts {
                if auto_connect_host(&host, &auto) && !prefs::server_uninstalled(&host) {
                    connect.connect_machine(&host, false);
                }
            }
        });
    });

    let p = wp();
    // Glass as the project windows have it (`glass.rs`): the Mac's blur,
    // stripped as today's, with the `wall` colour over it.
    crate::glass::follow();
    view()
        .size_full()
        .bg(look::wall)
        .text_color(p.text)
        .font_family(look::UI_FONT)
        // General's Ligatures, which every code text inherits.
        .inline_style(look::code_ligatures_style)
        .text_size(move || px(look::body()))
        .line_height(look::interface_line())
        .child(crate::screens::title_drag_owner())
        .child(
            view()
                .flex_row()
                .flex_1()
                .w_full()
                .child(sidebar(&w))
                .child(content(&w)),
        )
        .child(title_strip(&w))
        .child(menus(&w))
        .child(dialogs(&w))
        .child(folder_dialog::render(&w))
        // The quit question, here while no main window is open.
        .child(crate::quit::card(|| {
            crate::shell::Shell::current_shell().is_none()
        }))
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
        .cursor_pointer()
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
        .bg(look::glass_surface)
        .border_r(px(1.0))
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
/// with two devices (Juanjose, 2026-11-27, direction B). Agents' tabs and
/// Sandhill's Files keep their row selected.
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
            Some(Link::Connecting) => p.busy,
            Some(Link::Failed(_)) => p.err,
            _ => p.muted,
        };
        let hollow = matches!(link, None | Some(Link::Disconnected));
        let fg = p.text;
        let dot = if hollow {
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
            .cursor_pointer()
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
/// pane bars are (Juanjose after stage 3, question 380).
fn title_strip(w: &Welcome) -> View {
    let p = wp();
    let tick = w.tick;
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
                .bg(p.bg),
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
    let drop_w = w.clone();
    scroll()
        .flex_1()
        .h_full()
        .bg(p.bg)
        .element_ref(&w.content_scroll)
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
                                    "Kernels keep running after you close a project. Reopening it reattaches to them and restores your tabs.",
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
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?, 16)
        {
            out.push(b);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let path = String::from_utf8(out).ok()?;
    Some(path.trim_end_matches('/').to_string()).filter(|p| !p.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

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

    #[test]
    fn welcome_is_as_wide_as_its_sidebar_and_widest_page() {
        assert_eq!(WELCOME_WIDTH, 1036.0);
        assert_eq!(parent_of("/a/b"), "/a");
        assert_eq!(parent_of("/a"), "/");
        assert_eq!(base_name("/a/gbm/"), "gbm");
    }
}
