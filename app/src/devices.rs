//! One list of devices for the whole app (stage 1 of
//! `docs/design/done/welcome-to-main-window-plan.md`): Sandhill's own link to
//! each device, what each one lists (its recent projects, kernels and
//! conversations), the pins, the projects open in the main window, the
//! maintenance guard, and the long work started from Welcome (installs,
//! Resources' stop and clean, an uninstall, sign-ins, GEO lookups, Explore a
//! Table). It lives as long as Sandhill does, under an owner of its own, so
//! none of it ends with the window that started it.
//!
//! Welcome (`crate::welcome::Welcome`) is a view over this list: its page,
//! dialogs and problems are its own, the rest is read through it. The quit
//! question and the device menu read the list directly.
//!
//! It connects the devices Welcome connected: This Mac and each saved
//! server with Connect automatically on, never a server Sandhill was
//! uninstalled from or one under maintenance ([`to_connect`]). Until stage
//! 4 it starts as Welcome first opens, as Welcome's links did.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use nsh_core::prelude::*;
use sandhill_link::Target;
use sandhill_proto::{Call, PingReply, ProjectInfo, SessionInfo, TerminalInfo};

use crate::daemon::Daemon;
use crate::settings as prefs;
use crate::welcome::{agent_pages, footprint, ready, resources, start_analysis};
use crate::workbench::Workbench;

/// A device's link from the list.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Link {
    Disconnected,
    Connecting,
    Failed(String),
    Ready,
}

/// A device's connection, its recent projects, running kernels and
/// conversations.
#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub link: Link,
    pub attempt: u64,
    pub home: Option<String>,
    pub recent: Option<Result<Vec<ProjectInfo>, String>>,
    pub sessions: Vec<SessionInfo>,
    pub terminals: Vec<TerminalInfo>,
    /// The helpers its link works without, and why, until a later Connect
    /// brings them ([`crate::welcome::missing_line`]).
    pub missing: Vec<sandhill_link::Missing>,
}

impl Machine {
    pub(crate) fn new(link: Link, attempt: u64) -> Self {
        Machine {
            link,
            attempt,
            home: None,
            recent: None,
            sessions: Vec::new(),
            terminals: Vec::new(),
            missing: Vec::new(),
        }
    }

    pub fn ready(&self) -> bool {
        self.link == Link::Ready
    }
}

/// How long the reasons to read a device again are gathered for.
const FETCH_SOON: Duration = Duration::from_millis(200);

/// Where a problem met by work the list runs is said: the page that
/// started it, while it is still that visit.
pub type Report = Rc<dyn Fn(String)>;

/// The list. Cheap to copy: signals are handles and the rest is shared.
#[derive(Clone)]
pub struct Devices {
    pub servers: Signal<Vec<String>>,
    pub auto_connect: Signal<BTreeMap<String, bool>>,
    pub pinned: Signal<prefs::ProjectPins>,
    pub machines: Signal<HashMap<String, Machine>>,
    /// Each device's link alone, for a page that shows no more of it. One
    /// that follows `machines` is drawn again each time a device's projects
    /// or jobs are read, which makes the parts that change by themselves
    /// (a `dynamic` in the page) anew, with their buttons: a press that had
    /// begun on Look Up did nothing (2026-12-27).
    pub links: Memo<HashMap<String, Link>>,
    /// The projects open in the main window (host, folder), as they report
    /// it.
    pub open: Signal<Vec<(String, String)>>,
    /// Bumped when a name, icon or setting changes, so what shows it draws
    /// again.
    pub tick: Signal<u64>,
    /// Recent's words for a full pipeline or a single-cell count, by device
    /// and project, and when each was last asked for.
    pub pipeline_words: Signal<HashMap<String, (String, bool)>>,
    pipeline_asked: Rc<RefCell<HashMap<String, Instant>>>,
    /// From the same reads: an experiment's analysis's run folder (Open
    /// the Run in its ⋯ menu) and a run's experiments' analyses made (its
    /// Delete Folder… says they keep their counts), by device and project.
    pub reads_runs: Signal<HashMap<String, (Option<String>, usize)>>,
    /// Each project's last run of a Guide's step, on every connected device
    /// (`crate::step_news`).
    pub runs: Signal<crate::step_news::Runs>,
    /// What an agent waits for in each, open or not.
    pub cards: Signal<crate::step_news::cards::Cards>,
    run_memory: Rc<RefCell<crate::step_news::Memory>>,
    /// Resources and Storage, with the maintenance guard (devices being
    /// stopped, and those not to be reconnected by themselves).
    pub resources: resources::Resources,
    /// Sandhill's Files, and an uninstall's report.
    pub footprint: footprint::FootprintPage,
    /// R and Python: its checks and installs.
    pub ready: ready::Ready,
    /// Start an Analysis → A study in GEO.
    pub geo: start_analysis::geo::Geo,
    /// An agent's sign-in running in a terminal of its own.
    pub(crate) agent_login: Signal<Option<agent_pages::Login>>,
    /// Start an Analysis → Explore a Table (`crate::quick::welcome`).
    pub explore: crate::quick::welcome::ExploreState,
    inner: Rc<Inner>,
}

struct Inner {
    owner: Owner,
    daemons: RefCell<HashMap<String, (u64, Rc<Daemon>)>>,
    attempt: Cell<u64>,
    started: Cell<bool>,
    /// Devices to be read again in a moment ([`Devices::fetch_soon`]).
    to_fetch: RefCell<HashSet<String>>,
}

thread_local! {
    static DEVICES: OnceCell<Devices> = const { OnceCell::new() };
    /// Every project's workbench in the main window, as it opened.
    static PROJECTS: RefCell<Vec<Workbench>> = const { RefCell::new(Vec::new()) };
}

/// The app's list of devices, made the first time it is asked for, under an
/// owner of its own.
pub fn devices() -> Devices {
    DEVICES.with(|d| {
        d.get_or_init(|| Owner::detached().run(Devices::new))
            .clone()
    })
}

impl Devices {
    fn new() -> Self {
        Self::with_settings(
            prefs::servers(),
            prefs::server_auto_connect(),
            prefs::pinned_projects(),
        )
    }

    /// A list over these saved servers, their Connect automatically and the
    /// pins (this Mac's settings, or a test's own), made under the current
    /// owner.
    pub(crate) fn with_settings(
        servers: Vec<String>,
        auto_connect: BTreeMap<String, bool>,
        pinned: prefs::ProjectPins,
    ) -> Self {
        let machines = signal(HashMap::<String, Machine>::new());
        let link = |(host, machine): (&String, &Machine)| (host.clone(), machine.link.clone());
        Devices {
            servers: signal(servers),
            auto_connect: signal(auto_connect),
            pinned: signal(pinned),
            machines,
            links: computed(move || machines.with(|all| all.iter().map(link).collect())),
            open: signal(open_projects()),
            tick: signal(0),
            pipeline_words: signal(HashMap::new()),
            pipeline_asked: Rc::default(),
            reads_runs: signal(HashMap::new()),
            runs: signal(HashMap::new()),
            cards: signal(HashMap::new()),
            run_memory: Rc::default(),
            resources: resources::Resources::new(),
            footprint: footprint::FootprintPage::new(),
            ready: ready::Ready::new(),
            geo: start_analysis::geo::Geo::new(),
            agent_login: signal(None),
            explore: crate::quick::welcome::ExploreState::new(),
            inner: Rc::new(Inner {
                owner: Owner::current(),
                daemons: RefCell::default(),
                attempt: Cell::default(),
                started: Cell::default(),
                to_fetch: RefCell::default(),
            }),
        }
    }

    /// Runs work for as long as the app does, including after the row,
    /// menu or window that started it has gone.
    pub(crate) fn task(&self, future: impl std::future::Future<Output = ()> + 'static) {
        self.inner.owner.run(|| spawn(future));
    }

    /// Makes something the app keeps (an agent's sign-in, with its
    /// signals and terminal) under the app's own owner, so it outlives the
    /// page that asked for it: saving a setting, as Light/Dark does, makes
    /// Welcome's page again (Juanjose, 2026-12-16, Q1425).
    pub(crate) fn own<T>(&self, make: impl FnOnce() -> T) -> T {
        self.inner.owner.run(make)
    }

    /// Starts connecting: This Mac and the servers with Connect
    /// automatically on, now and as servers are added ([`to_connect`]).
    /// Once; later calls do nothing.
    pub fn start(&self) {
        if self.inner.started.replace(true) {
            return;
        }
        // A step's notification may be pressed with no project open.
        crate::notifications::listen();
        let d = self.clone();
        self.inner.owner.run(|| {
            effect(move || {
                let hosts = d.hosts();
                let auto = d.auto_connect.get_untracked();
                untracked(|| {
                    let linked = d.machines.get_untracked();
                    for host in to_connect(
                        &hosts,
                        &auto,
                        |h| linked.contains_key(h),
                        // Uninstalled from, or under maintenance.
                        |h| d.resources.blocked(h),
                    ) {
                        d.connect(&host, false, None);
                    }
                });
            });
        });
    }

    /// Whether [`Devices::start`] has run.
    pub fn started(&self) -> bool {
        self.inner.started.get()
    }

    pub fn bump(&self) {
        self.tick.update(|t| *t += 1);
    }

    /// This Mac first, then saved servers alphabetically.
    pub fn hosts(&self) -> Vec<String> {
        crate::welcome::ordered_hosts(&self.servers.get())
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

    pub(crate) fn set_machine(&self, host: &str, link: Link) -> u64 {
        let attempt = self.next_attempt();
        self.machines.update(|m| {
            m.insert(host.to_string(), Machine::new(link, attempt));
        });
        attempt
    }

    pub fn machine(&self, host: &str) -> Option<Machine> {
        self.machines.with(|m| m.get(host).cloned())
    }

    pub fn link(&self, host: &str) -> Option<Link> {
        self.links.with(|links| links.get(host).cloned())
    }

    pub(crate) fn machine_attempt(&self, host: &str) -> Option<u64> {
        self.machines
            .with_untracked(|m| m.get(host).map(|m| m.attempt))
    }

    // ---- Links ---------------------------------------------------------

    /// Connects to `host` unless it is connected or connecting. Automatic
    /// connections skip servers Sandhill was uninstalled from and devices
    /// under maintenance; explicit ones (Connect) don't. `report` says a
    /// problem where the press came from.
    pub fn connect(&self, host: &str, explicit: bool, report: Option<Report>) {
        if self.machines.with_untracked(|m| m.contains_key(host))
            || (!explicit && self.resources.blocked(host))
        {
            return;
        }
        let target = match Target::parse(host) {
            Ok(target) => target,
            Err(err) => {
                self.set_machine(host, Link::Failed(err.to_string()));
                return;
            }
        };
        let attempt = self.set_machine(host, Link::Connecting);
        let connect = Daemon::connect_first(target);
        let d = self.clone();
        let host = host.to_string();
        self.task(async move {
            let result = connect.await;
            if d.machine_attempt(&host) != Some(attempt) {
                return;
            }
            match result {
                Ok((daemon, events)) => d.connected(host, daemon, events, report),
                Err(err) => {
                    d.set_machine(&host, Link::Failed(format!("{err:#}")));
                }
            }
        });
    }

    /// A device answered: the list keeps the link, reads its projects, and
    /// says so when the link ends.
    pub(crate) fn connected(
        &self,
        host: String,
        daemon: Daemon,
        streams: crate::daemon::Streams,
        report: Option<Report>,
    ) {
        // A link lands on its own attempt's Connecting row, or on a row
        // made way for it (Connect to Server), never over a live link.
        sandhill_proto::rule!(
            "only the latest connect attempt for a server is applied",
            self.machines.with_untracked(|machines| {
                machines
                    .get(&host)
                    .is_none_or(|machine| matches!(machine.link, Link::Connecting))
            }),
            "{host} was already linked"
        );
        let attempt = self.next_attempt();
        let missing = daemon.missing().to_vec();
        self.inner
            .daemons
            .borrow_mut()
            .insert(host.clone(), (attempt, Rc::new(daemon)));
        self.machines.update(|machines| {
            let mut machine = Machine::new(Link::Ready, attempt);
            machine.missing = missing;
            machines.insert(host.clone(), machine);
        });
        if let Err(error) = prefs::set_server_uninstalled(&host, false) {
            match &report {
                Some(report) => report(error),
                None => tracing::warn!("{host}: {error}"),
            }
        }
        self.fetch(host.clone());
        if let Some(daemon) = self.daemon(&host) {
            crate::step_news::follow(self, &host, &daemon);
        }
        if let Some(mut requests) = streams.requests {
            let (d, host) = (self.clone(), host.clone());
            self.task(async move {
                while let Some(request) = requests.recv().await {
                    if d.machine_attempt(&host) != Some(attempt) {
                        break;
                    }
                    crate::step_news::heard(&d, &host, &request);
                }
            });
        }
        let mut terminals = streams.terminals;
        let terminal_d = self.clone();
        let terminal_host = host.clone();
        self.task(async move {
            let take = |event| {
                if terminal_d.machine_attempt(&terminal_host) != Some(attempt) {
                    return false;
                }
                agent_pages::login_event(&terminal_d, &terminal_host, &event);
                true
            };
            crate::arrivals::take_turns(&mut terminals, take, || ()).await;
        });
        let mut events = streams.sessions;
        let d = self.clone();
        self.task(async move {
            // The link's events; it ends when the attach process does.
            while events.recv().await.is_some() {}
            if d.machine_attempt(&host) == Some(attempt) {
                d.inner.daemons.borrow_mut().remove(&host);
                d.set_machine(&host, Link::Failed("Connection closed".into()));
            }
        });
    }

    /// Connect, Reconnect or Try Again.
    pub fn reconnect(&self, host: &str, report: Option<Report>) {
        if self
            .machine(host)
            .is_some_and(|m| matches!(m.link, Link::Connecting | Link::Ready))
        {
            return;
        }
        if !self.resources.allow(host) {
            return;
        }
        self.machines.update(|m| {
            m.remove(host);
        });
        self.connect(host, true, report);
    }

    /// Disconnect: drops the list's link only; work on the server keeps
    /// running. Not while a project on it is open.
    pub fn disconnect(&self, host: &str) {
        if host == sandhill_link::LOCAL || self.host_has_project(host) {
            return;
        }
        self.inner.daemons.borrow_mut().remove(host);
        self.set_machine(host, Link::Disconnected);
    }

    /// After a device's work was stopped: the list shows it stopped, and
    /// doesn't reconnect by itself.
    pub fn forget_host(&self, host: &str) {
        self.inner.daemons.borrow_mut().remove(host);
        let link = if prefs::server_uninstalled(host) {
            Link::Disconnected
        } else {
            Link::Failed("Stopped. Use Connect to start again.".into())
        };
        self.set_machine(host, link);
    }

    /// Remove from List: forgets the server here; nothing on it changes.
    /// The settings' answer when they could not be written.
    pub fn remove_server(&self, host: &str) -> Result<(), String> {
        let mut servers = prefs::servers();
        servers.retain(|h| h != host);
        prefs::save_servers(&servers)?;
        self.inner.daemons.borrow_mut().remove(host);
        let mut auto = self.auto_connect.get_untracked();
        auto.remove(host);
        prefs::save_server_auto_connect(&auto);
        batch(|| {
            self.machines.update(|m| {
                m.remove(host);
            });
            self.auto_connect.set(auto);
            self.servers.set(servers);
        });
        Ok(())
    }

    /// A server that answered Connect to Server: saved in the list, with its
    /// link. The settings' answer when they could not be written.
    pub(crate) fn add_server(
        &self,
        host: &str,
        daemon: Daemon,
        streams: crate::daemon::Streams,
        report: Option<Report>,
    ) -> Result<(), String> {
        let mut servers = prefs::servers();
        if !servers.iter().any(|h| h == host) {
            servers.push(host.to_string());
        }
        prefs::save_servers(&servers)?;
        self.machines.update(|m| {
            m.remove(host);
        });
        self.connected(host.to_string(), daemon, streams, report);
        self.servers.set(servers);
        Ok(())
    }

    pub fn set_auto_connect(&self, host: &str, on: bool) {
        self.auto_connect.update(|a| {
            a.insert(host.to_string(), on);
        });
        prefs::save_server_auto_connect(&self.auto_connect.get_untracked());
    }

    pub fn host_has_project(&self, host: &str) -> bool {
        self.open
            .with_untracked(|o| o.iter().any(|(h, _)| h == host))
    }

    // ---- What each device lists ------------------------------------------

    /// Reads each connected device's projects and kernels again.
    pub fn refresh(&self) {
        let hosts: Vec<String> = self
            .machines
            .with_untracked(|m| m.keys().cloned().collect());
        for host in hosts {
            self.fetch(host);
        }
    }

    /// [`Devices::fetch`] in a moment, once for all that ask meanwhile.
    pub(crate) fn fetch_soon(&self, host: &str) {
        if !self.inner.to_fetch.borrow_mut().insert(host.to_owned()) {
            return;
        }
        let (d, host) = (self.clone(), host.to_owned());
        self.task(async move {
            timer(FETCH_SOON).await;
            d.inner.to_fetch.borrow_mut().remove(&host);
            d.fetch(host);
        });
    }

    /// What was heard of the Guides' steps since Sandhill was opened.
    pub(crate) fn run_memory(&self) -> std::cell::RefMut<'_, crate::step_news::Memory> {
        self.run_memory.borrow_mut()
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
        let d = self.clone();
        self.task(async move {
            let (ping, recent, sessions, terminals) =
                (ping.await, recent.await, sessions.await, terminals.await);
            let nothing_recent = host == sandhill_link::LOCAL
                && prefs::quick_sessions().is_empty()
                && recent.as_ref().is_ok_and(|list| list.is_empty());
            let mut current = false;
            d.machines.update(|m| {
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
            // With nothing recent, Welcome moves to Start an Analysis.
            if current {
                crate::welcome::fetched(nothing_recent);
            }
        });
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

    /// Recent's words for a project's count of reads (a single-cell count,
    /// a run of several experiments, or an experiment's analysis made from
    /// one), read once, and again every 5 seconds while it counts.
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
        let stale = self
            .pipeline_asked
            .borrow()
            .get(&key)
            .is_none_or(|at| (running || was_running) && at.elapsed() > Duration::from_secs(5));
        if stale && let Some(daemon) = self.daemon(host) {
            self.pipeline_asked
                .borrow_mut()
                .insert(key.clone(), Instant::now());
            let call = daemon.call::<sandhill_proto::ReadsRunState>(Call::ReadsState {
                project: path.to_owned(),
            });
            let (words, runs) = (self.pipeline_words, self.reads_runs);
            crate::tasks::lasting(async move {
                if let Ok(state) = call.await {
                    runs.update(|values| {
                        if state.run_folder.is_some() || state.made > 0 {
                            values.insert(key.clone(), (state.run_folder.clone(), state.made));
                        } else {
                            values.remove(&key);
                        }
                    });
                    words.update(|values| {
                        if let Some(word) = crate::welcome::reads_word(&state) {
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

    /// An experiment's analysis's run folder, and a run's experiments'
    /// analyses made, as Recent last read them.
    pub fn recent_reads_run(&self, host: &str, path: &str) -> (Option<String>, usize) {
        let key = format!("reads\n{host}\n{path}");
        self.reads_runs
            .with_untracked(|runs| runs.get(&key).cloned())
            .unwrap_or_default()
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
            .is_none_or(|at| running && at.elapsed() > Duration::from_secs(20));
        if stale && let Some(daemon) = self.daemon(host) {
            self.pipeline_asked
                .borrow_mut()
                .insert(key.clone(), Instant::now());
            let call = daemon.call::<sandhill_proto::PipelineRunState>(Call::PipelineState {
                project: path.to_string(),
            });
            let words = self.pipeline_words;
            let key2 = key.clone();
            crate::tasks::lasting(async move {
                if let Ok(state) = call.await {
                    words.update(|w| match crate::welcome::pipeline_word(&state) {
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

    // ---- Projects in the main window ---------------------------------

    /// The projects open in the main window: (its workbench, host, folder).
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
}

/// The devices to connect by themselves now: This Mac and each saved server
/// with Connect automatically on, once each (none `linked` already, or
/// linking), never one `blocked` (Sandhill was uninstalled from it, or it is
/// under maintenance: connecting would install Sandhill there again, which
/// only its page's own Connect does).
pub fn to_connect(
    hosts: &[String],
    auto: &BTreeMap<String, bool>,
    linked: impl Fn(&str) -> bool,
    blocked: impl Fn(&str) -> bool,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for host in hosts {
        if crate::welcome::auto_connect_host(host, auto)
            && !blocked(host)
            && !linked(host)
            && !out.contains(host)
        {
            out.push(host.clone());
        }
    }
    out
}

// ---- The main window's projects ------------------------------------------

/// The projects open in the main window, by host and folder.
fn open_projects() -> Vec<(String, String)> {
    PROJECTS.with(|p| {
        p.borrow()
            .iter()
            .filter_map(|wb| wb.project_path().map(|path| (wb.host.clone(), path)))
            .collect()
    })
}

fn projects_changed() {
    devices().open.set(open_projects());
}

/// Whether no project's workbench is open.
pub fn no_projects() -> bool {
    PROJECTS.with(|p| p.borrow().is_empty())
}

/// Called by each project's body as it opens: the list counts its project
/// as open while it shows; `last_closed` runs when the last one closes.
pub fn project_opened(wb: &Workbench, last_closed: impl Fn() + 'static) {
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
        if no_projects() {
            last_closed();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hosts(list: &[&str]) -> Vec<String> {
        list.iter().map(|h| h.to_string()).collect()
    }

    #[test]
    fn connects_this_mac_and_automatic_servers_once_each() {
        let auto: BTreeMap<String, bool> =
            [("lab".to_string(), false), ("cluster".to_string(), true)].into();
        let all = hosts(&[sandhill_link::LOCAL, "cluster", "lab", "new", "cluster"]);
        // This Mac always; a server unless its Connect automatically is
        // off; each once, though the list names it twice.
        assert_eq!(
            to_connect(&all, &auto, |_| false, |_| false),
            hosts(&[sandhill_link::LOCAL, "cluster", "new"])
        );
        // One linked (or linking) already is left alone.
        assert_eq!(
            to_connect(&all, &auto, |h| h == "cluster", |_| false),
            hosts(&[sandhill_link::LOCAL, "new"])
        );
    }

    #[test]
    fn never_connects_a_device_under_maintenance_or_uninstalled_from() {
        let auto = BTreeMap::new();
        let all = hosts(&[sandhill_link::LOCAL, "cluster", "lab"]);
        // `blocked` is the maintenance guard, which also holds the servers
        // Sandhill was uninstalled from (`Resources::blocked`).
        assert_eq!(
            to_connect(&all, &auto, |_| false, |h| h == "lab"),
            hosts(&[sandhill_link::LOCAL, "cluster"])
        );
        assert!(to_connect(&all, &auto, |_| false, |_| true).is_empty());
    }
}
