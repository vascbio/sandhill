//! The device capsule's menu, its resource details and the sandhilld log:
//! a straight port of today's `app/src/connection.rs`
//! (`render_connection_menu`, `render_log_dialog`, `reconnect`,
//! `disconnect`, `restart_daemon`, `read_log`) and of the measuring in
//! `app/src/panes/machine.rs` (`resource_rows`, `read_stats`, the resource
//! details, the memory warning) and `app/src/shell/meter.rs` (`ring_of`).
//!
//! The menu, in the decision's order (rings first; today's app put them
//! after the devices): USAGE (a ring each for CPU, memory, GPUs and disk;
//! selecting one opens its details in the menu's place), every device (how
//! many projects, or its state, a dot for attention, the one in front
//! ticked; stage 3 of `docs/design/done/welcome-to-main-window-plan.md`), Connect
//! to Server…, the device and its connection, its
//! running kernels with what uses them and Shut down (the left column's
//! Kernels tab until 2026-11-29), the connection's actions,
//! Manage resources and storage…, Open the sandhilld log, and Sandhill's
//! version. Usage is measured only while the menu or a resource's details
//! are open (`docs/decisions/window.md`, Juanjose, 2026-11-23).

use std::time::Duration;

use nsh_core::element::{ImageSrc, svg};
use nsh_core::prelude::*;
use sandhill_proto::{
    Call, GpuStatus, KernelspecInfo, LogTail, PingReply, SessionInfo, SessionStatus, SystemStats,
};

use crate::icons::icon;
use crate::look::motion::Moves as _;
use crate::look::{self, Floats as _, palette};
use crate::shell::Shell;
use crate::welcome::host_label;
use crate::workbench::{Link, Workbench};

/// How often usage is measured while the menu or details are open.
const POLL: Duration = Duration::from_secs(5);
const MEMORY_WARNING: &str = "Kernels are using more than 80% of this device's memory. Shut down kernels you no longer need.";

/// The sandhilld log dialog's state.
#[derive(Clone, Debug, PartialEq)]
pub enum LogState {
    Loading,
    Failed(String),
    Ready(LogTail),
}

/// What the device menu keeps for one project window (`wb.device`).
#[derive(Clone, Copy)]
pub struct Device {
    /// The daemon's Ping reply: its system, user, version and start.
    pub about: Signal<Option<PingReply>>,
    /// When this connection was made, for a server's uptime.
    pub connected_ms: Signal<Option<i64>>,
    /// The device's usage, as last measured while the menu showed.
    pub stats: Signal<Option<SystemStats>>,
    /// The resource whose details are open beneath the device capsule.
    pub resource: Signal<Option<&'static str>>,
    /// The sandhilld log dialog, while it is open.
    pub log: Signal<Option<LogState>>,
    /// The measuring loop runs.
    polling: Signal<bool>,
    /// After Disconnect: the project and document that were open, which
    /// Connect opens again (today's `last_project` and `reopen`).
    last: Signal<Option<(String, Option<String>)>>,
    log_scroll: ElementRef,
}

impl Default for Device {
    fn default() -> Self {
        Self::new()
    }
}

impl Device {
    pub fn new() -> Self {
        Device {
            about: signal(None),
            connected_ms: signal(None),
            stats: signal(None),
            resource: signal(None),
            log: signal(None),
            polling: signal(false),
            last: signal(None),
            log_scroll: element_ref(),
        }
    }

    /// The connection has gone: what it said goes with it.
    pub fn forget(&self) {
        batch(|| {
            self.about.set(None);
            self.connected_ms.set(None);
            self.stats.set(None);
        });
    }

    pub(crate) fn project_opened(&self) {
        self.last.set(None);
    }

    /// A project reopened waiting (`Workbench::wait`): Connect opens
    /// `project`, as after Disconnect.
    pub(crate) fn waits_for(&self, project: String) {
        self.last.set(Some((project, None)));
    }
}

// ---- Words ----------------------------------------------------------------

/// The text without terminal colour codes.
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// The system `kind` the daemon reports, else this Mac's own for this Mac.
fn system_kind<'a>(host: &str, kind: &'a str) -> &'a str {
    if kind.is_empty() && host == sandhill_link::LOCAL {
        std::env::consts::OS
    } else {
        kind
    }
}

/// The system's name as the header says it (today's `DeviceSystem::name`):
/// the daemon's readable name, else one for its kind.
pub fn system_name(host: &str, kind: &str, os_name: Option<&str>) -> String {
    if let Some(name) = os_name.filter(|n| !n.is_empty()) {
        return name.to_string();
    }
    match system_kind(host, kind) {
        "macos" => "macOS".into(),
        "linux" => "Linux".into(),
        "" => "Unknown system".into(),
        kind => kind.into(),
    }
}

/// The header's grey line: the system, `user@address over ssh` for a
/// server, the daemon's version, and how long it has been up (this Mac's
/// daemon since it started; a server's connection since it was made).
pub fn about_line(
    system: &str,
    host: &str,
    about: Option<&PingReply>,
    ready: bool,
    connected_ms: Option<i64>,
    now_ms: i64,
) -> String {
    let local = host == sandhill_link::LOCAL;
    let mut parts = vec![system.to_string()];
    if !local {
        let (user, address) = match host.split_once('@') {
            Some((user, address)) => (Some(user.to_string()), address.to_string()),
            None => (None, host.to_string()),
        };
        let as_user = about
            .map(|a| a.user.clone())
            .filter(|u| !u.is_empty())
            .or(user)
            .map_or_else(String::new, |u| format!("{u}@"));
        parts.push(format!("{as_user}{address} over ssh"));
    }
    if let Some(about) = about {
        parts.push(format!("sandhilld {}", about.daemon_version));
    }
    if ready {
        let since = if local {
            about.map(|a| a.started_ms).filter(|ms| *ms > 0)
        } else {
            connected_ms
        };
        if let Some(since) = since {
            parts.push(format!("up {}", crate::units::duration(now_ms - since)));
        }
    }
    parts.join(" · ")
}

/// The connection's actions under the kernels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Restart,
    Connect,
    Reconnect,
    Disconnect,
}

/// Restart sandhilld for this Mac's running daemon, Connect after a
/// failure, else Reconnect and Disconnect (today's order and rules).
pub fn actions(local: bool, link: &Link) -> Vec<Action> {
    match link {
        Link::Ready if local => vec![Action::Restart],
        Link::Failed(_) => vec![Action::Connect],
        _ => vec![Action::Reconnect, Action::Disconnect],
    }
}

/// Sandhill's version line: "Sandhill 0.1.0 · 1a2b3c4".
pub fn version_line() -> String {
    format!(
        "Sandhill {}{}",
        env!("CARGO_PKG_VERSION"),
        option_env!("SANDHILL_COMMIT")
            .map(|c| format!(" · {}", &c[..c.len().min(7)]))
            .unwrap_or_default()
    )
}

// ---- Resources (today's `panes/machine.rs`) -------------------------------

fn percent_of(part: u64, whole: u64) -> Option<u32> {
    (whole > 0).then(|| (part as f64 / whole as f64 * 100.).round().clamp(0., 100.) as u32)
}

fn known_percent(value: Option<f64>) -> Option<u32> {
    value
        .filter(|p| p.is_finite() && (0.0..=100.0).contains(p))
        .map(|p| p.round() as u32)
}

fn temperature_label(value: Option<f64>) -> String {
    value.filter(|v| v.is_finite()).map_or_else(
        || "Temperature unavailable".into(),
        |v| format!("Temperature {v:.0} °C"),
    )
}

/// One host resource, including explicitly unavailable measurements.
#[derive(Clone, Debug, PartialEq)]
pub struct Resource {
    pub key: &'static str,
    pub icon: &'static str,
    pub name: String,
    pub percent: Option<u32>,
    pub main: String,
    pub detail: String,
}

/// What the machine's CPU, memory, GPUs and disk are doing.
pub fn resource_rows(
    stats: &SystemStats,
    sessions: &[SessionInfo],
    specs: &[KernelspecInfo],
) -> Vec<Resource> {
    let mut rows = Vec::new();
    let cpu = &stats.cpu;
    rows.push(Resource {
        key: "cpu",
        icon: "cpu",
        name: "CPU".into(),
        percent: known_percent(cpu.percent),
        main: if cpu.model.is_empty() {
            format!("{} cores", cpu.cores)
        } else {
            format!("{} · {} cores", cpu.model, cpu.cores)
        },
        detail: format!(
            "{} · {}",
            cpu.load.map_or_else(
                || "Load unavailable".into(),
                |load| format!("Load {load:.1}")
            ),
            temperature_label(cpu.temperature_celsius)
        ),
    });
    let kernels: Vec<String> = stats
        .sessions
        .iter()
        .filter_map(|m| {
            let s = sessions.iter().find(|s| s.id == m.session)?;
            Some(format!(
                "{} {}",
                crate::panes::import::session_label(s, specs),
                crate::units::file_size(m.rss)
            ))
        })
        .collect();
    rows.push(Resource {
        key: "mem",
        icon: "memory",
        name: "Memory".into(),
        percent: stats
            .memory
            .as_ref()
            .and_then(|m| percent_of(m.used, m.total)),
        main: stats.memory.as_ref().filter(|m| m.total > 0).map_or_else(
            || "Memory unavailable".into(),
            |m| {
                format!(
                    "{} of {} used",
                    crate::units::file_size(m.used),
                    crate::units::file_size(m.total)
                )
            },
        ),
        detail: if kernels.is_empty() {
            "No kernels running".into()
        } else {
            format!("Kernels: {}", kernels.join(" · "))
        },
    });
    if !stats.gpus.is_empty() || stats.gpu_status != GpuStatus::Absent {
        // Only available measurements participate. An unknown device never
        // wins over a measured device, nor becomes a fabricated zero.
        let busiest = stats
            .gpus
            .iter()
            .filter_map(|g| known_percent(g.percent))
            .max();
        let n = stats.gpus.len();
        let mut details: Vec<String> = stats
            .gpus
            .iter()
            .map(|g| {
                let busy = known_percent(g.percent).map_or_else(
                    || "Utilization unavailable".into(),
                    |p| format!("{p}% busy"),
                );
                let memory = match (g.memory_used, g.memory_total) {
                    (Some(used), Some(total)) => {
                        format!(
                            "VRAM {} of {}",
                            crate::units::file_size(used),
                            crate::units::file_size(total)
                        )
                    }
                    (Some(used), None) => {
                        format!(
                            "GPU memory {} · capacity unavailable",
                            crate::units::file_size(used)
                        )
                    }
                    _ => "VRAM unavailable".into(),
                };
                format!(
                    "{}: {busy}\n{memory} · {}",
                    g.name,
                    temperature_label(g.temperature_celsius)
                )
            })
            .collect();
        if let Some(error) = &stats.gpu_error {
            details.push(error.clone());
        }
        if details.is_empty() {
            details.push("GPU discovery unavailable".into());
        }
        rows.push(Resource {
            key: "gpu",
            icon: "gpu",
            name: if n > 1 {
                format!("GPU ({n})")
            } else {
                "GPU".into()
            },
            percent: busiest,
            main: if n > 1 {
                format!("{n} devices · busiest measured utilization")
            } else if let Some(device) = stats.gpus.first() {
                device.name.clone()
            } else {
                "GPU availability unknown".into()
            },
            detail: details.join("\n\n"),
        });
    }
    if let Some(disk) = &stats.disk {
        rows.push(Resource {
            key: "disk",
            icon: "disk",
            name: "Disk".into(),
            percent: percent_of(disk.used, disk.used + disk.available),
            main: format!(
                "{} of {} used",
                crate::units::file_size(disk.used),
                crate::units::file_size(disk.total)
            ),
            detail: format!(
                "{} free for {}",
                crate::units::file_size(disk.available),
                disk.path
            ),
        });
    } else {
        rows.push(Resource {
            key: "disk",
            icon: "disk",
            name: "Disk".into(),
            percent: None,
            main: "Disk unavailable".into(),
            detail: "The daemon could not read the project's filesystem capacity.".into(),
        });
    }
    rows
}

/// Whether the running kernels use more than 80% of the device's memory.
fn kernel_memory_high(stats: &SystemStats, sessions: &[SessionInfo]) -> Option<bool> {
    let total = stats.memory.as_ref()?.total;
    if total == 0 {
        return None;
    }
    let used: u128 = stats
        .sessions
        .iter()
        .filter(|memory| {
            sessions.iter().any(|session| {
                session.id == memory.session && session.status == SessionStatus::Running
            })
        })
        .map(|memory| u128::from(memory.rss))
        .sum();
    Some(used * 5 > u128::from(total) * 4)
}

/// The memory warning is said once each time a device's kernels go over
/// the line, per device.
#[derive(Default)]
struct MemoryWarnings(std::collections::HashMap<String, bool>);

impl MemoryWarnings {
    fn update(&mut self, host: &str, high: bool) -> bool {
        let previous = self.0.insert(host.to_string(), high).unwrap_or(false);
        high && !previous
    }
}

thread_local! {
    static MEMORY_WARNINGS: std::cell::RefCell<MemoryWarnings> = Default::default();
}

// ---- Attention --------------------------------------------------------------

/// A project needs attention: an agent waits for the user, or a problem
/// shows (today's `TabInfo::needs_attention`). Tracked.
pub fn needs_attention(wb: &Workbench) -> bool {
    wb.agents.any_waiting() || wb.notice.has_problem()
}

/// A row of the menu's device list.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenDevice {
    pub host: String,
    pub projects: usize,
    pub attention: bool,
}

/// The devices of `projects` (each a device and whether it needs
/// attention), in the order first opened.
pub fn group_devices(projects: &[(String, bool)]) -> Vec<OpenDevice> {
    let mut devices: Vec<OpenDevice> = Vec::new();
    for (host, attention) in projects {
        if let Some(device) = devices.iter_mut().find(|d| d.host == *host) {
            device.projects += 1;
            device.attention |= attention;
        } else {
            devices.push(OpenDevice {
                host: host.clone(),
                projects: 1,
                attention: *attention,
            });
        }
    }
    devices
}

/// A row of the menu's devices (stage 3 of
/// `docs/design/done/welcome-to-main-window-plan.md`): every device, This Mac
/// first, then each saved server, A to Z.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceRow {
    pub host: String,
    /// Projects open there ("· 2 projects" after its name).
    pub projects: usize,
    /// Its state when it isn't connected and has no project open: Not
    /// connected, Connecting…, Connection failed (Welcome's words).
    pub state: Option<&'static str>,
    /// One of its projects needs you.
    pub attention: bool,
    /// The device in front (ticked).
    pub front: bool,
}

/// The device rows from the devices (`hosts`, in order), Sandhill's link
/// to each (`links`), the open projects (each its device and whether it
/// needs attention) and the device in front.
pub fn device_rows_of(
    hosts: &[String],
    links: &std::collections::HashMap<String, crate::devices::Link>,
    projects: &[(String, bool)],
    front: &str,
) -> Vec<DeviceRow> {
    use crate::devices::Link as Linked;
    let open = group_devices(projects);
    hosts
        .iter()
        .map(|host| {
            let here = open.iter().find(|d| d.host == *host);
            let count = here.map_or(0, |d| d.projects);
            let state = (count == 0)
                .then(|| match links.get(host) {
                    Some(Linked::Ready) => None,
                    Some(Linked::Connecting) => Some("Connecting…"),
                    Some(Linked::Failed(_)) => Some("Connection failed"),
                    Some(Linked::Disconnected) | None => Some("Not connected"),
                })
                .flatten();
            DeviceRow {
                host: host.clone(),
                projects: count,
                state,
                attention: here.is_some_and(|d| d.attention),
                front: host == front,
            }
        })
        .collect()
}

/// A project on a device other than `host` needs attention: the capsule's
/// dot.
pub fn hidden_attention(projects: &[(String, bool)], host: &str) -> bool {
    projects
        .iter()
        .any(|(h, attention)| h != host && *attention)
}

/// The open projects' devices and whether each needs attention (Start
/// pages aren't projects). Tracked.
fn projects(shell: &Shell) -> Vec<(String, bool)> {
    let _ = shell.tick.get();
    shell
        .entries
        .get()
        .into_iter()
        .filter(|e| e.folder.is_some())
        .map(|e| {
            let attention = shell.workbench(e.id).is_some_and(|wb| needs_attention(&wb));
            (e.host, attention)
        })
        .collect()
}

/// The device capsule's dot: a project on another device needs
/// attention.
pub fn attention_dot(shell: &Shell, host: &str) -> AnyElement {
    let p = palette();
    let (shell, host) = (shell.clone(), host.to_string());
    when(
        move || hidden_attention(&projects(&shell), &host),
        move || {
            look::dot(p.accent)
                .absolute()
                .top(px(look::GAP_2))
                .right(px(look::GAP_4))
                .test_id("device-attention")
        },
    )
    .into_element()
}

// ---- Measuring --------------------------------------------------------------

/// This window is in front and its device menu or a resource's details
/// show.
fn measuring(wb: &Workbench) -> bool {
    if wb.device.resource.get_untracked().is_some() {
        return true;
    }
    Shell::current_shell().is_some_and(|shell| {
        shell.device_menu.get_untracked()
            && shell.current.get_untracked().is_some()
            && shell.id_of(wb) == shell.current.get_untracked()
    })
}

/// Reads the device's usage and its sessions now (today's `read_stats`):
/// kept only while still measuring. Only the project in front is asked:
/// every project's capsule draws the menu, but its device is the one.
fn measure(wb: &Workbench) {
    if !measuring(wb) {
        return;
    }
    let Some(daemon) = wb.daemon() else {
        return;
    };
    crate::panes::kernels::refresh(wb);
    let stats = daemon.call::<SystemStats>(Call::SystemStats {
        path: wb.project_path(),
    });
    let wb2 = wb.clone();
    wb.task(async move {
        let Ok(stats) = stats.await else {
            return;
        };
        if !measuring(&wb2) {
            return;
        }
        let high = wb2
            .kernels_pane
            .sessions
            .with_untracked(|sessions| kernel_memory_high(&stats, sessions));
        wb2.device.stats.set(Some(stats));
        if let Some(high) = high
            && MEMORY_WARNINGS.with(|w| w.borrow_mut().update(&wb2.host, high))
        {
            wb2.notice.notice(MEMORY_WARNING);
        }
    });
}

/// Measures now, then every few seconds for as long as the menu or the
/// details show; one loop at a time.
fn watch(wb: &Workbench) {
    if !measuring(wb) {
        return;
    }
    measure(wb);
    if wb.device.polling.get_untracked() {
        return;
    }
    wb.device.polling.set(true);
    let wb2 = wb.clone();
    wb.task(async move {
        loop {
            timer(POLL).await;
            if !measuring(&wb2) {
                break;
            }
            measure(&wb2);
        }
        wb2.device.polling.set(false);
    });
}

// ---- The connection's actions -------------------------------------------------

/// Whether a device may be reached now: not while quitting, nor while
/// Resources and Storage stops it (the app's list of devices holds that
/// guard, `crate::devices`).
fn may_connect(host: &str) -> bool {
    !crate::quit::quitting() && crate::devices::devices().resources.allow(host)
}

/// A device not to be reached by itself: Sandhill was uninstalled from it,
/// or Resources and Storage stopped it.
fn blocked(host: &str) -> bool {
    crate::devices::devices().resources.blocked(host)
}

/// `then` once the open document is saved, when it has unsaved changes
/// and can be (today's `forget_connection` saves them first).
fn after_saving(wb: &Workbench, then: impl FnOnce() + 'static) {
    if wb.dirty.get_untracked() && wb.link.get_untracked() == Link::Ready {
        wb.save_then(move |_| then());
    } else {
        then();
    }
}

/// Connects again, reopening the project and the document open now.
pub fn reconnect(wb: &Workbench) {
    // A Start page: Sandhill's own link to the device, which Recent and the
    // Start page read (stage 3 of `docs/design/done/welcome-to-main-window-plan.md`).
    if wb.follows_list() {
        if !crate::quit::quitting() {
            crate::devices::devices().reconnect(&wb.host, None);
        }
        return;
    }
    if !may_connect(&wb.host) {
        return;
    }
    // A project reopened waiting (question 435): its device's waiting
    // projects connect together, this one with them.
    if let Some(shell) = Shell::current_shell()
        && shell.is_waiting(wb)
    {
        shell.wake(&wb.host);
        return;
    }
    // After Disconnect the window is empty: what was open comes back.
    let last = wb.device.last.get_untracked();
    let project = wb
        .project_path()
        .or_else(|| last.as_ref().map(|(p, _)| p.clone()));
    let file = wb
        .open_file
        .get_untracked()
        .or_else(|| last.and_then(|(_, f)| f));
    let wb = wb.clone();
    after_saving(&wb.clone(), move || {
        // A failed reconnection can be retried from the empty window.
        wb.device
            .last
            .set(project.as_ref().map(|p| (p.clone(), file.clone())));
        wb.drop_connection();
        // The previous document belonged to the previous connection. It
        // reopens once the project is ready on the new one.
        wb.empty_window();
        wb.link_up(project, file);
    });
}

/// Leaves the daemon. Kernels keep running there; Connect comes back.
pub fn disconnect(wb: &Workbench) {
    if wb.follows_list() {
        crate::devices::devices().disconnect(&wb.host);
        return;
    }
    let wb = wb.clone();
    after_saving(&wb.clone(), move || {
        if let Some(project) = wb.project_path() {
            wb.device
                .last
                .set(Some((project, wb.open_file.get_untracked())));
        }
        wb.drop_connection();
        // The window empties, as today's (`forget_connection`); Connect
        // brings the project and its document back.
        wb.empty_window();
        wb.link.set(Link::Failed("Disconnected".into()));
    });
}

/// Stops this Mac's daemon and connects again, which starts a new one;
/// kernels and agents keep running.
pub fn restart_daemon(wb: &Workbench) {
    if crate::quit::quitting() || blocked(&wb.host) {
        return;
    }
    let Some(daemon) = wb.daemon() else {
        return;
    };
    if wb.follows_list() {
        // The list's link: stopped, then made again, which starts a new
        // daemon.
        let wb = wb.clone();
        let stopped = daemon.stop_confirmed();
        wb.clone().task(async move {
            match stopped.await {
                Ok(()) if !blocked(&wb.host) => crate::devices::devices().relink(&wb.host),
                Ok(()) => {}
                Err(err) => wb
                    .notice
                    .problem(format!("Could not restart sandhilld: {err:#}")),
            }
        });
        return;
    }
    let wb2 = wb.clone();
    let restart = move || {
        wb2.link.set(Link::Connecting);
        let stopped = daemon.stop_confirmed();
        let wb = wb2.clone();
        wb2.task(async move {
            match stopped.await {
                Ok(()) if !blocked(&wb.host) => reconnect(&wb),
                Ok(()) => {}
                Err(err) => {
                    if wb.link.get_untracked() == Link::Connecting {
                        wb.link.set(Link::Ready);
                    }
                    wb.notice
                        .problem(format!("Could not restart sandhilld: {err:#}"));
                }
            }
        });
    };
    if wb.dirty.get_untracked() {
        wb.save_then(move |saved| {
            if saved {
                restart();
            }
        });
    } else {
        restart();
    }
}

/// Reads the end of the daemon's log into its dialog.
pub fn read_log(wb: &Workbench) {
    let Some(daemon) = wb.daemon() else {
        return;
    };
    wb.device.log.set(Some(LogState::Loading));
    let tail = daemon.call::<LogTail>(Call::ReadLog {
        bytes: Some(256 * 1024),
    });
    let device = wb.device;
    wb.task(async move {
        let tail = tail.await;
        if device.log.with_untracked(Option::is_none) {
            return;
        }
        device.log.set(Some(match tail {
            Ok(tail) => LogState::Ready(tail),
            Err(err) => LogState::Failed(format!("{err:#}")),
        }));
        let scroll = device.log_scroll;
        request_animation_frame(move |_| scroll.scroll_to_end(false));
    });
}

// ---- Drawing ----------------------------------------------------------------

fn css(c: Hsla) -> (String, f32) {
    let rgb = c.to_rgb();
    (
        format!(
            "#{:02x}{:02x}{:02x}",
            (rgb.r * 255.0).round() as u8,
            (rgb.g * 255.0).round() as u8,
            (rgb.b * 255.0).round() as u8
        ),
        c.a,
    )
}

/// A static ring meter as SVG (today's `meter::ring_of`): `value` is a
/// fraction, 0..=1. Missing data has a dashed, slashed track, visually
/// different from a known zero.
pub fn ring_svg(value: Option<f32>, color: Hsla, track: Hsla, size: f32) -> String {
    let value = value.filter(|v| v.is_finite()).map(|v| v.clamp(0., 1.));
    let stroke = (size / 9.).max(1.5);
    let radius = size / 2. - stroke;
    let c = size / 2.;
    let (track, track_a) = css(track);
    let (color, color_a) = css(color);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{size}\" height=\"{size}\" viewBox=\"0 0 {size} {size}\">"
    );
    let dash = if value.is_none() {
        " stroke-dasharray=\"1.5 1.5\""
    } else {
        ""
    };
    out.push_str(&format!(
        "<circle cx=\"{c}\" cy=\"{c}\" r=\"{radius}\" fill=\"none\" stroke=\"{track}\" stroke-opacity=\"{track_a}\" stroke-width=\"{stroke}\"{dash}/>"
    ));
    match value {
        Some(value) if value > 0. => {
            let round = std::f32::consts::TAU * radius;
            out.push_str(&format!(
                "<circle cx=\"{c}\" cy=\"{c}\" r=\"{radius}\" fill=\"none\" stroke=\"{color}\" stroke-opacity=\"{color_a}\" stroke-width=\"{stroke}\" stroke-dasharray=\"{} {round}\" transform=\"rotate(-90 {c} {c})\"/>",
                round * value
            ));
        }
        Some(_) => {}
        None => out.push_str(&format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{track}\" stroke-opacity=\"{track_a}\" stroke-width=\"1\"/>",
            c - 2.,
            c + 2.,
            c + 2.,
            c - 2.
        )),
    }
    out.push_str("</svg>");
    out
}

/// A ring in the current appearance.
fn ring(value: Option<f32>, color: AdaptiveColor, track: AdaptiveColor, size: f32) -> View {
    let markup = move || {
        let dark = nsh_core::element::dark();
        let pick = |c: AdaptiveColor| if dark { c.dark } else { c.light };
        ImageSrc::svg_markup(&ring_svg(value, pick(color), pick(track), size))
    };
    view()
        .size(px(size))
        .flex_none()
        .child(svg(markup).size(px(size)))
}

fn heading(label: &str) -> Text {
    text(label.to_string())
        .px(px(look::GAP_8))
        .pt(px(look::GAP_6))
        .pb(px(look::GAP_2))
        .text_size(move || px(look::group_heading()))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette().muted)
}

fn separator() -> View {
    look::menu_separator()
}

/// A row of the menu: a muted icon and a label; a disabled one is faded.
fn item(id: &str, icon_name: &str, label: &str, enabled: bool) -> View {
    let p = palette();
    let row = view()
        .flex_row()
        .items_center()
        .h(move || px(look::menu_row_h()))
        .px(px(look::GAP_6))
        .gap(px(look::GAP_6))
        .rounded(px(look::CONTROL_RADIUS))
        .test_id(id)
        .child(icon(icon_name, look::icon, p.muted))
        .child(
            text(label.to_string())
                .number_of_lines(1)
                .text_size(move || px(look::label())),
        );
    if enabled {
        row.cursor_pointer()
            .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
    } else {
        row.opacity(0.45).disabled(true)
    }
}

// ---- The menu -----------------------------------------------------------------

/// How wide the menu is: room for a kernel's Shut down question to name it
/// whole in its row, "Shut down Python 3.13?" and longer names with their
/// environment (Juanjose, 2026-11-29; 340 before).
pub const WIDTH: f32 = 420.0;

/// Under the device capsule (or the ☰ button, from its device row): switch
/// devices, then inspect and manage this device's resources, connection
/// and running kernels.
pub fn menu(shell: &Shell, wb: &Workbench) -> View {
    let p = palette();
    let close = shell.device_menu;
    // Escape closes it wherever the keyboard is, the Console's input
    // included (Juanjose, 2026-11-29); a question asked in a row, opened
    // after it, answers Escape first.
    look::on_escape(move || close.set(false));
    // Opening: the details and the title bar's menu close, and usage is
    // measured from now on while the menu shows (from when the device
    // answers, if it hasn't yet).
    untracked(|| {
        wb.device.resource.set(None);
        wb.main_menu.set(false);
        watch(wb);
    });
    // A kernel's Shut down question goes with the menu; one that didn't
    // stop keeps its Try again and Force stop for next time.
    let asking = wb.kernels_pane.asking;
    cleanup(move || {
        if asking.get_untracked().is_some() {
            asking.set(None);
        }
    });
    // The floating surface (Juanjose, 2026-11-26; the shared rules); its rows
    // at the label size, the details under them small.
    look::menu()
        .w(px(WIDTH))
        .text_size(move || px(look::small()))
        .test_id("device-menu")
        .on_press(|| {})
        // The rings first (window.md, Juanjose, 2026-11-23: "The device menu
        // starts with resource rings"), then the devices and Open on
        // Another Device…, then the connection; today's app put the rings
        // after the devices, and the decision wins.
        .child(usage(shell, wb))
        .child(device_rows(shell, wb))
        .child(connect_server(shell))
        .child(separator())
        .child(header(wb))
        .child(kernels(shell, wb))
        .child(separator())
        .child(actions_view(shell, wb))
        .child(
            text(version_line())
                .px(px(look::GAP_8))
                .pt(px(look::GAP_4))
                .text_size(move || px(look::small()))
                .text_color(p.faint),
        )
}

/// Devices: every device, This Mac first, then each saved server A to Z,
/// each with "· 2 projects" when projects are open there, or its state when
/// it isn't connected; a dot when one of its projects needs you; the one in
/// front ticked (stage 3 of `docs/design/done/welcome-to-main-window-plan.md`).
/// With many servers they scroll, about six showing.
fn device_rows(shell: &Shell, wb: &Workbench) -> AnyElement {
    let p = palette();
    let (shell, here) = (shell.clone(), wb.host.clone());
    dynamic(move || {
        let devices = crate::devices::devices();
        let links: std::collections::HashMap<String, crate::devices::Link> = devices
            .machines
            .with(|m| m.iter().map(|(h, m)| (h.clone(), m.link.clone())).collect());
        let rows = device_rows_of(&devices.hosts(), &links, &projects(&shell), &here);
        let count = rows.len();
        let mut list = view().test_id("device-rows");
        for row in rows {
            // The device's logo, from the system its daemon reports.
            let kind = shell
                .entries
                .get_untracked()
                .iter()
                .find(|e| e.host == row.host)
                .and_then(|e| shell.workbench(e.id))
                .map(|wb| wb.system.get())
                .unwrap_or_default();
            let mark = crate::shell::device_mark(&row.host, &kind);
            let label = if row.projects > 0 {
                format!(
                    "{} · {} {}",
                    host_label(&row.host),
                    row.projects,
                    if row.projects == 1 {
                        "project"
                    } else {
                        "projects"
                    },
                )
            } else {
                host_label(&row.host)
            };
            let (s, host) = (shell.clone(), row.host.clone());
            let mut line = view()
                .flex_row()
                .items_center()
                .flex_none()
                .h(move || px(look::row()))
                .px(px(look::GAP_8))
                .gap(px(look::GAP_4))
                .rounded(px(look::CONTROL_RADIUS))
                .cursor_pointer()
                .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
                .test_id(&format!("device-{}", row.host))
                .child(icon(mark, look::icon, p.muted))
                .child(text(label).flex_1().number_of_lines(1));
            if row.front {
                line = line.bg(p.ink(look::ROW_HOVER));
            }
            if let Some(state) = row.state {
                line = line.child(text(state).flex_none().text_color(p.muted));
            }
            if row.attention {
                line = line.child(look::dot(p.accent));
            }
            if row.front {
                line = line.child(icon("check", look::icon, p.text));
            }
            list = list.child(line.on_press(move || choose_device(&s, &host)));
        }
        let rows_shown = 6.0;
        view().gap(px(look::GAP_2)).child(heading("Devices")).child(
            if count > rows_shown as usize {
                scroll()
                    .max_h(move || px(rows_shown * look::row()))
                    .child(list)
                    .into_element()
            } else {
                list.into_element()
            },
        )
    })
    .into_element()
}

/// The device rows now, for the check aid: each device with its count or
/// state, `*` for the one in front.
pub fn rows_state(shell: &Shell) -> String {
    untracked(|| {
        let devices = crate::devices::devices();
        let links: std::collections::HashMap<String, crate::devices::Link> = devices
            .machines
            .with(|m| m.iter().map(|(h, m)| (h.clone(), m.link.clone())).collect());
        let front = shell
            .device()
            .unwrap_or_else(|| sandhill_link::LOCAL.to_string());
        device_rows_of(&devices.hosts(), &links, &projects(shell), &front)
            .into_iter()
            .map(|r| {
                format!(
                    "{}{} {}{}",
                    if r.front { "*" } else { "" },
                    r.host,
                    r.projects,
                    r.state.map(|s| format!(" ({s})")).unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    })
}

/// A device chosen in the menu: its project used last comes back, or its
/// Start page; one not connected is connected first. A server Sandhill was
/// uninstalled from, or one under maintenance, opens its page in Welcome
/// instead, where Connect installs Sandhill there on purpose.
pub fn choose_device(shell: &Shell, host: &str) {
    shell.device_menu.set(false);
    let devices = crate::devices::devices();
    if !shell.has_projects(host) && blocked(host) {
        crate::welcome::show_device(host);
        return;
    }
    if !crate::quit::quitting() {
        devices.reconnect(host, None);
    }
    shell.show_device(host);
}

/// Connect to Server… (in the place of Open on Another Device…): its card
/// over the main window; once the server answers it joins the list and
/// comes to the front, on its Start page.
fn connect_server(shell: &Shell) -> View {
    let p = palette();
    let close = shell.device_menu;
    view()
        .flex_row()
        .items_center()
        .h(move || px(look::row()))
        .px(px(look::GAP_8))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .cursor_pointer()
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .test_id("device-connect-server")
        .child(icon("add", look::icon, p.muted))
        .child(text("Connect to Server…"))
        .on_press(move || {
            close.set(false);
            crate::welcome::start_page::ask_server();
        })
}

/// Usage: a ring each, with the memory under them; while connected.
fn usage(shell: &Shell, wb: &Workbench) -> AnyElement {
    let p = palette();
    let (link, stats, sessions, specs) = (
        wb.link,
        wb.device.stats,
        wb.kernels_pane.sessions,
        wb.kernels,
    );
    let (close, resource) = (shell.device_menu, wb.device.resource);
    dynamic(move || {
        if link.get() != Link::Ready {
            return view();
        }
        let body = match stats.get() {
            None => view().child(text("Measuring…").px(px(look::GAP_8)).text_color(p.faint)),
            Some(stats) => {
                let rows = sessions.with(|s| specs.with(|k| resource_rows(&stats, s, k)));
                let memory = rows
                    .iter()
                    .find(|r| r.key == "mem")
                    .map(|r| format!("Memory: {}", r.main));
                let mut tiles = view().flex_row().flex_wrap();
                for r in rows {
                    let key = r.key;
                    let high = r.percent.is_some_and(|v| v >= 80);
                    tiles = tiles.child(
                        view()
                            .flex_row()
                            .items_center()
                            .w(relative(0.5))
                            .gap(px(look::GAP_4))
                            .px(px(look::GAP_8))
                            .py(px(look::GAP_4))
                            .rounded(px(look::CONTROL_RADIUS))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
                            .test_id(&format!("usage-{key}"))
                            .tooltip(look::tip(&r.main))
                            .child(ring(
                                r.percent.map(|v| v as f32 / 100.),
                                if high { p.err } else { p.accent },
                                p.ink(18.),
                                26.,
                            ))
                            .child(
                                view()
                                    .min_w(px(0.0))
                                    .child(text(r.name.clone()).text_color(p.muted))
                                    .child(
                                        text(
                                            r.percent
                                                .map_or("–".to_string(), |v| format!("{v}%")),
                                        )
                                        .tabular_nums()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if high { p.err } else { p.text }),
                                    ),
                            )
                            // Open the selected resource's full details.
                            .on_press(move || {
                                batch(|| {
                                    close.set(false);
                                    resource.set(Some(key));
                                });
                            }),
                    );
                }
                let mut body = view().child(tiles);
                if let Some(memory) = memory {
                    body = body.child(
                        text(memory)
                            .px(px(look::GAP_8))
                            .pt(px(look::GAP_2))
                            .text_color(p.faint),
                    );
                }
                body
            }
        };
        view()
            .test_id("device-usage")
            .child(heading("Usage"))
            .child(body)
            .child(separator())
    })
    .into_element()
}

/// The device, its state, and one grey line of what it runs.
fn header(wb: &Workbench) -> AnyElement {
    let p = palette();
    let wb = wb.clone();
    dynamic(move || {
        let link = wb.link.get();
        let about = wb.device.about.get();
        let kind = wb.system.get();
        let connected = wb.device.connected_ms.get();
        // Redrawn as usage is measured, so the uptime moves on.
        wb.device.stats.with(|_| ());
        let local = wb.host == sandhill_link::LOCAL;
        let ready = link == Link::Ready;
        let name = system_name(&wb.host, &kind, about.as_ref().map(|a| a.os_name.as_str()));
        let line = about_line(
            &name,
            &wb.host,
            about.as_ref(),
            ready,
            connected,
            crate::workbench::now_ms(),
        );
        let (dot, state) = match &link {
            Link::Ready => (p.ok, if local { "Running" } else { "Connected" }),
            Link::Connecting => (p.busy, "Connecting"),
            Link::Failed(_) => (p.err, "Disconnected"),
        };
        let mark = crate::shell::device_mark(&wb.host, &kind);
        let mut header = view()
            .px(px(look::GAP_8))
            .pt(px(look::GAP_4))
            .pb(px(look::GAP_6))
            .gap(px(look::GAP_2))
            .test_id("device-header")
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_4))
                    .child(icon(mark, look::icon_large, p.text))
                    .child(
                        text(host_label(&wb.host))
                            .flex_1()
                            .number_of_lines(1)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(move || px(look::label())),
                    )
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .flex_none()
                            .gap(px(look::GAP_4))
                            .child(look::dot(dot).size(px(6.0)))
                            .child(text(state).text_color(p.muted)),
                    ),
            )
            .child(
                text(line)
                    .pl(move || px(look::icon_large() + look::GAP_4))
                    .text_color(p.faint),
            );
        if let Link::Failed(err) = link {
            header = header.child(
                text(err)
                    .pl(move || px(look::icon_large() + look::GAP_4))
                    .text_color(p.err),
            );
        }
        header
    })
    .into_element()
}

/// The device's running kernels under a Kernels heading, and what uses
/// each, with Shut down and the rest the left column's Kernels tab had
/// (Juanjose, 2026-11-29: "move the kernels tab in the left column to the
/// device capsule"; `panes::kernels::running`). While connected.
fn kernels(shell: &Shell, wb: &Workbench) -> AnyElement {
    let close = shell.device_menu;
    let wb = wb.clone();
    dynamic(move || {
        if wb.link.get() != Link::Ready {
            return view();
        }
        view()
            .gap(px(look::GAP_2))
            .test_id("device-kernels")
            .child(heading("Kernels"))
            .child(crate::panes::kernels::running(&wb, close))
    })
    .into_element()
}

/// The connection's actions, Manage resources and storage…, and the log.
fn actions_view(shell: &Shell, wb: &Workbench) -> AnyElement {
    let (shell, wb) = (shell.clone(), wb.clone());
    dynamic(move || {
        let link = wb.link.get();
        let local = wb.host == sandhill_link::LOCAL;
        let ready = link == Link::Ready;
        let close = shell.device_menu;
        let mut list = view();
        // A Start tab acts on Sandhill's own link, which can't be dropped
        // while projects on the device are open.
        let kept = wb.follows_list() && shell.has_projects(&wb.host);
        for action in actions(local, &link)
            .into_iter()
            .filter(|a| !(kept && *a == Action::Disconnect))
        {
            let (id, name, label) = match action {
                Action::Restart => ("c-restart", "refresh", "Restart sandhilld"),
                Action::Connect => (
                    "c-connect",
                    if local { "refresh" } else { "device.cloud" },
                    "Connect",
                ),
                Action::Reconnect => ("c-reconnect", "refresh", "Reconnect"),
                Action::Disconnect => ("c-disconnect", "close", "Disconnect"),
            };
            let wb = wb.clone();
            list = list.child(item(id, name, label, true).on_press(move || {
                close.set(false);
                match action {
                    Action::Restart => restart_daemon(&wb),
                    Action::Connect | Action::Reconnect => reconnect(&wb),
                    Action::Disconnect => disconnect(&wb),
                }
            }));
        }
        let host = wb.host.clone();
        list = list.child(
            item(
                "c-resources",
                "resources",
                "Manage resources and storage…",
                true,
            )
            .on_press(move || {
                close.set(false);
                crate::welcome::show_device_resources(&host);
            }),
        );
        let log_wb = wb.clone();
        list.child(
            item("c-log", "doc.log", "Open the sandhilld log", ready).on_press(move || {
                if log_wb.link.get_untracked() == Link::Ready {
                    close.set(false);
                    read_log(&log_wb);
                }
            }),
        )
    })
    .into_element()
}

// ---- The resource details -----------------------------------------------------

/// The selected resource's details, in the menu's place under `anchor` (the
/// device capsule, or the ☰ button), aligned as the menu is, while `here`
/// (the menu was opened there); measured while they show.
pub fn details(
    wb: &Workbench,
    anchor: ElementRef,
    align: Align,
    here: impl Fn() -> bool + 'static,
) -> AnyElement {
    let (resource, stats) = (wb.device.resource, wb.device.stats);
    let wb = wb.clone();
    when(
        move || resource.with(Option::is_some) && stats.with(Option::is_some) && here(),
        move || {
            let close = wb.device.resource;
            overlay()
                .anchor(&anchor)
                .placement(Placement::Bottom)
                .align(align)
                .offset(px(look::GAP_4))
                .on_press_outside(move |_: &Point<Points>| close.set(None))
                .child(details_card(&wb))
        },
    )
    .into_element()
}

fn details_card(wb: &Workbench) -> View {
    let p = palette();
    let close = wb.device.resource;
    on_key("escape", move |_| close.set(None));
    untracked(|| watch(wb));
    let wb = wb.clone();
    look::float_surface()
        .pops_in()
        .w(px(260.0))
        .max_h(px(420.0))
        .p(px(10.0))
        .text_size(move || px(look::small()))
        .test_id("res-pop")
        .on_press(|| {})
        .child(dynamic(move || {
            let (Some(picked), Some(stats)) = (wb.device.resource.get(), wb.device.stats.get())
            else {
                return view();
            };
            let rows = wb
                .kernels_pane
                .sessions
                .with(|s| wb.kernels.with(|k| resource_rows(&stats, s, k)));
            let Some(r) = rows.into_iter().find(|r| r.key == picked) else {
                return view();
            };
            let high = r.percent.is_some_and(|v| v >= 80);
            view().child(
                scroll().child(
                    view()
                        .gap(px(look::GAP_6))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(look::GAP_6))
                                        .child(icon(r.icon, look::icon, p.text))
                                        .child(
                                            text(r.name.clone()).font_weight(FontWeight::SEMIBOLD),
                                        ),
                                )
                                .child(text(host_label(&wb.host)).text_color(p.faint)),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(look::GAP_8))
                                .child(
                                    text(
                                        r.percent.map_or_else(
                                            || "Unavailable".into(),
                                            |v| format!("{v}%"),
                                        ),
                                    )
                                    .tabular_nums()
                                    .text_size(move || px(look::title()))
                                    .line_height(look::title_line())
                                    .font_weight(FontWeight::SEMIBOLD),
                                )
                                .child(ring(
                                    r.percent.map(|v| v as f32 / 100.),
                                    if high { p.err } else { p.accent },
                                    p.ink(24.),
                                    14.,
                                )),
                        )
                        .child(text(r.main.clone()))
                        .child(text(r.detail.clone()).text_color(p.muted)),
                ),
            )
        }))
}

// ---- The log dialog -------------------------------------------------------------

/// The end of the daemon's log, scrolled to its last line.
pub fn log_dialog(wb: &Workbench) -> AnyElement {
    let log = wb.device.log;
    let wb = wb.clone();
    when(move || log.with(Option::is_some), move || log_card(&wb)).into_element()
}

fn log_card(wb: &Workbench) -> View {
    let p = palette();
    let log = wb.device.log;
    on_key("escape", move |_| log.set(None));
    let host = host_label(&wb.host);
    let scroller = wb.device.log_scroll;
    let refresh = wb.clone();
    let button = |label: &str, kind| {
        crate::welcome::widgets::button(label, None, kind, crate::welcome::widgets::Size::Row)
    };
    view()
        .absolute()
        .inset_0()
        .items_center()
        .justify_center()
        .z_index(30)
        .bg(p.scrim)
        .test_id("log-backdrop")
        .on_press(move || log.set(None))
        .child(
            view()
                .w(px(760.0))
                .max_w(relative(0.9))
                .p(px(16.0))
                .gap(px(look::GAP_12))
                .on_float()
                .rises_in()
                .test_id("log-card")
                .on_press(|| {})
                .child(text(format!("sandhilld log on {host}")).font_weight(FontWeight::SEMIBOLD))
                .child(dynamic(move || {
                    let (detail, body) = match log.get() {
                        None | Some(LogState::Loading) => ("Loading…".to_string(), String::new()),
                        Some(LogState::Failed(err)) => (err, String::new()),
                        Some(LogState::Ready(tail)) => (
                            tail.path.clone(),
                            if tail.text.is_empty() {
                                "The log is empty.".into()
                            } else {
                                // The log's colours are for a terminal.
                                strip_ansi(&tail.text)
                            },
                        ),
                    };
                    view()
                        .gap(px(look::GAP_12))
                        .child(text(detail).text_color(p.muted))
                        .child(
                            scroll()
                                .element_ref(&scroller)
                                .h(px(420.0))
                                .p(px(look::GAP_8))
                                .bg(p.chunk)
                                .rounded(px(look::CODE_RADIUS))
                                .test_id("log-text")
                                .child(
                                    text(body)
                                        .font_family(look::mono_family)
                                        .text_size(move || px(look::small()))
                                        .selectable(true),
                                ),
                        )
                }))
                .child(
                    view()
                        .flex_row()
                        .justify_end()
                        .gap(px(look::GAP_8))
                        .child(
                            button("Refresh", crate::welcome::widgets::Kind::Plain)
                                .test_id("log-refresh")
                                .on_press(move || read_log(&refresh)),
                        )
                        .child(
                            button("Close", crate::welcome::widgets::Kind::Primary)
                                .test_id("log-close")
                                .on_press(move || log.set(None)),
                        ),
                ),
        )
}

// ---- The check aid --------------------------------------------------------------

/// `device-menu` toggles the menu; `device-menu main` opens it under the ☰
/// button, as the ☰ menu's device row does; `device-menu cpu|mem|gpu|disk` opens a
/// resource's details; `device-menu log` opens the sandhilld log;
/// `device-menu disconnect|reconnect` are the menu's Disconnect and
/// Reconnect.
pub fn check(wb: &Workbench, arg: &str) -> Result<(), String> {
    let shell = Shell::current_shell().ok_or("there is no main window")?;
    match arg {
        "" => {
            shell.device_menu_at_main.set(false);
            shell.device_menu.update(|o| *o = !*o)
        }
        // As the ☰ menu's device row opens it, under the ☰ button.
        "main" => crate::shell::open_device_menu_at_main(&shell),
        "log" => read_log(wb),
        // The menu's Disconnect and Reconnect, which it offers this Mac
        // only while connecting.
        "disconnect" => disconnect(wb),
        "reconnect" => reconnect(wb),
        // Manage resources and storage…: Settings on Resources and
        // Storage, this device ticked.
        "resources" => {
            shell.device_menu.set(false);
            crate::welcome::show_device_resources(&wb.host);
        }
        "cpu" | "mem" | "gpu" | "disk" => {
            let key = match arg {
                "cpu" => "cpu",
                "mem" => "mem",
                "gpu" => "gpu",
                _ => "disk",
            };
            shell.device_menu.set(false);
            wb.device.resource.set(Some(key));
            watch(wb);
        }
        other => return Err(format!("unknown device-menu command {other:?}")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_rows_list_every_device_with_its_count_or_state() {
        use crate::devices::Link as Linked;
        let hosts: Vec<String> = ["local", "cluster", "lab", "old", "new"]
            .map(str::to_string)
            .to_vec();
        let links = [
            ("local".to_string(), Linked::Ready),
            ("cluster".to_string(), Linked::Connecting),
            ("lab".to_string(), Linked::Failed("no route".into())),
            ("old".to_string(), Linked::Disconnected),
        ]
        .into();
        // Two projects on This Mac, one needing you; one on lab, whose
        // own link answers though Sandhill's failed.
        let projects = [
            ("local".to_string(), false),
            ("local".to_string(), true),
            ("lab".to_string(), false),
        ];
        let rows = device_rows_of(&hosts, &links, &projects, "local");
        let short: Vec<_> = rows
            .iter()
            .map(|r| (r.host.as_str(), r.projects, r.state, r.attention, r.front))
            .collect();
        assert_eq!(
            short,
            [
                ("local", 2, None, true, true),
                ("cluster", 0, Some("Connecting…"), false, false),
                ("lab", 1, None, false, false),
                ("old", 0, Some("Not connected"), false, false),
                ("new", 0, Some("Not connected"), false, false),
            ]
        );
        let failed = device_rows_of(&hosts[2..3], &links, &[], "local");
        assert_eq!(failed[0].state, Some("Connection failed"));
    }

    fn ping(user: &str, started_ms: i64) -> PingReply {
        serde_json::from_value(serde_json::json!({
            "protocol_version": 1, "daemon_version": "0.1.0",
            "user": user, "started_ms": started_ms,
        }))
        .unwrap()
    }

    #[test]
    fn says_durations_and_strips_colours() {
        // The one duration format (crate::units).
        assert_eq!(crate::units::duration(12_000), "12s");
        assert_eq!(crate::units::duration(185_000), "3m 05s");
        assert_eq!(crate::units::duration(7_500_000), "2h 05m");
        assert_eq!(crate::units::duration(90_000_000), "1d 01h");
        assert_eq!(strip_ansi("\u{1b}[2mtime\u{1b}[0m ok"), "time ok");
    }

    #[test]
    fn actions_follow_the_connection_as_todays() {
        assert_eq!(actions(true, &Link::Ready), vec![Action::Restart]);
        assert_eq!(
            actions(true, &Link::Failed("x".into())),
            vec![Action::Connect]
        );
        assert_eq!(
            actions(true, &Link::Connecting),
            vec![Action::Reconnect, Action::Disconnect]
        );
        assert_eq!(
            actions(false, &Link::Ready),
            vec![Action::Reconnect, Action::Disconnect]
        );
        assert_eq!(
            actions(false, &Link::Failed("x".into())),
            vec![Action::Connect]
        );
    }

    #[test]
    fn the_header_line_names_the_system_user_version_and_uptime() {
        let now = 10_000_000;
        // This Mac: its daemon's own start.
        let local = ping("juanjose", now - 185_000);
        assert_eq!(
            about_line(
                "macOS 26.1",
                sandhill_link::LOCAL,
                Some(&local),
                true,
                Some(now),
                now
            ),
            "macOS 26.1 · sandhilld 0.1.0 · up 3m 05s"
        );
        // A server: the daemon's user wins over the one in the address;
        // the connection's time.
        let remote = ping("lab", 0);
        assert_eq!(
            about_line(
                "Ubuntu 24.04",
                "me@gpu1",
                Some(&remote),
                true,
                Some(now - 12_000),
                now
            ),
            "Ubuntu 24.04 · lab@gpu1 over ssh · sandhilld 0.1.0 · up 12s"
        );
        // Not yet answered, and not connected: no version, no uptime.
        assert_eq!(
            about_line("Linux", "me@gpu1", None, false, None, now),
            "Linux · me@gpu1 over ssh"
        );
        assert_eq!(
            about_line("Linux", "gpu1", None, true, None, now),
            "Linux · gpu1 over ssh"
        );
        assert_eq!(system_name("gpu1", "linux", Some("")), "Linux");
        assert_eq!(system_name("gpu1", "", None), "Unknown system");
        assert_eq!(
            system_name("gpu1", "linux", Some("Ubuntu 24.04.1 LTS")),
            "Ubuntu 24.04.1 LTS"
        );
    }

    #[test]
    fn devices_are_grouped_with_their_attention() {
        let projects = vec![
            ("local".to_string(), false),
            ("lab".to_string(), false),
            ("local".to_string(), true),
            ("lab".to_string(), false),
            ("gpu".to_string(), false),
        ];
        let devices = group_devices(&projects);
        assert_eq!(
            devices,
            vec![
                OpenDevice {
                    host: "local".into(),
                    projects: 2,
                    attention: true
                },
                OpenDevice {
                    host: "lab".into(),
                    projects: 2,
                    attention: false
                },
                OpenDevice {
                    host: "gpu".into(),
                    projects: 1,
                    attention: false
                },
            ]
        );
        // The capsule's dot is for other devices only.
        assert!(!hidden_attention(&projects, "local"));
        assert!(hidden_attention(&projects, "lab"));
        assert!(hidden_attention(&projects, "gpu"));
        assert!(!hidden_attention(&[], "local"));
    }

    fn session(id: &str, language: &str, version: &str) -> SessionInfo {
        SessionInfo {
            id: id.into(),
            kernel: "k".into(),
            language: language.into(),
            cwd: "/".into(),
            pid: None,
            status: SessionStatus::Running,
            created_ms: 0,
            ended_ms: None,
            last_seq: 0,
            project: None,
            pending_runs: 0,
            language_version: Some(version.into()),
        }
    }

    #[test]
    fn memory_threshold_is_strict_device_scoped_and_rearms() {
        let mut stats: SystemStats = serde_json::from_value(serde_json::json!({
            "cpu": {"cores": 8}, "memory": {"total": 100, "used": 99},
            "sessions": [{"session": "s", "rss": 80}, {"session": "ended", "rss": 999}]
        }))
        .unwrap();
        let live = vec![session("s", "R", "4.6")];
        assert_eq!(kernel_memory_high(&stats, &live), Some(false));
        stats.sessions[0].rss = 81;
        assert_eq!(kernel_memory_high(&stats, &live), Some(true));
        let mut warnings = MemoryWarnings::default();
        assert!(warnings.update("local", true));
        assert!(!warnings.update("local", true));
        assert!(warnings.update("remote", true));
        assert!(!warnings.update("local", false));
        assert!(warnings.update("local", true));
        stats.memory = None;
        assert_eq!(kernel_memory_high(&stats, &live), None);
    }

    #[test]
    fn resources_read_as_todays() {
        let stats: SystemStats = serde_json::from_value(serde_json::json!({
            "cpu": {"cores": 8, "model": "Apple M3", "percent": 12.4, "load": 2.25},
            "memory": {"total": 17_179_869_184u64, "used": 8_589_934_592u64},
            "disk": {"path": "/Users/me", "total": 1_000_000_000_000u64,
                     "used": 400_000_000_000u64, "available": 600_000_000_000u64},
            "sessions": [{"session": "s", "rss": 432_013_312u64}],
            "gpu_status": "absent"
        }))
        .unwrap();
        let rows = resource_rows(&stats, &[session("s", "python", "3.12.4")], &[]);
        let keys: Vec<_> = rows.iter().map(|r| r.key).collect();
        assert_eq!(keys, ["cpu", "mem", "disk"], "no GPU row without GPUs");
        assert_eq!(rows[0].percent, Some(12));
        assert_eq!(rows[0].main, "Apple M3 · 8 cores");
        assert_eq!(rows[0].detail, "Load 2.2 · Temperature unavailable");
        assert_eq!(rows[1].percent, Some(50));
        assert_eq!(rows[1].main, "8.0 GB of 16.0 GB used");
        assert_eq!(rows[1].detail, "Kernels: Python 3.12 412 MB");
        assert_eq!(rows[2].percent, Some(40));
        assert_eq!(rows[2].detail, "559 GB free for /Users/me");
    }

    #[test]
    fn unavailable_resources_and_mixed_gpu_capabilities_remain_truthful() {
        let mut stats: SystemStats = serde_json::from_value(serde_json::json!({
            "cpu": {"cores":8}, "memory":null,
            "gpu_status":"unavailable", "gpu_error":"NVIDIA driver mismatch",
            "gpus":[
                {"name":"Unknown NVIDIA", "percent":null},
                {"name":"AMD", "percent":32.0, "memory_used":100, "memory_total":200, "temperature_celsius":51.0},
                {"name":"Idle Intel", "percent":0.0}
            ]
        }))
        .unwrap();
        let rows = resource_rows(&stats, &[], &[]);
        assert_eq!(rows.iter().find(|r| r.key == "cpu").unwrap().percent, None);
        let memory = rows.iter().find(|r| r.key == "mem").unwrap();
        assert_eq!(memory.percent, None);
        assert_eq!(memory.main, "Memory unavailable");
        assert_eq!(memory.detail, "No kernels running");
        let disk = rows.iter().find(|r| r.key == "disk").unwrap();
        assert_eq!(disk.percent, None);
        assert_eq!(disk.main, "Disk unavailable");
        let gpu = rows.iter().find(|r| r.key == "gpu").unwrap();
        assert_eq!(gpu.percent, Some(32));
        assert_eq!(gpu.name, "GPU (3)");
        assert_eq!(gpu.main, "3 devices · busiest measured utilization");
        assert!(
            gpu.detail
                .contains("Unknown NVIDIA: Utilization unavailable")
        );
        assert!(gpu.detail.contains("Idle Intel: 0% busy"));
        assert!(gpu.detail.contains("Temperature 51 °C"));
        assert!(gpu.detail.contains("NVIDIA driver mismatch"));
        stats.gpus.clear();
        stats.gpu_status = GpuStatus::Absent;
        stats.gpu_error = None;
        assert!(
            !resource_rows(&stats, &[], &[])
                .iter()
                .any(|r| r.key == "gpu")
        );
        stats.gpu_status = GpuStatus::Unavailable;
        let gpu = resource_rows(&stats, &[], &[])
            .into_iter()
            .find(|r| r.key == "gpu")
            .unwrap();
        assert_eq!(gpu.percent, None);
        assert_eq!(gpu.main, "GPU availability unknown");
        assert_eq!(gpu.detail, "GPU discovery unavailable");
    }

    #[test]
    fn rings_show_a_known_zero_apart_from_missing_data() {
        let black = rgb(0x000000).to_hsla();
        let half = ring_svg(Some(0.5), black, black, 26.);
        assert!(half.contains("rotate(-90"), "{half}");
        assert!(!half.contains("<line"), "{half}");
        let zero = ring_svg(Some(0.), black, black, 26.);
        assert_eq!(zero.matches("<circle").count(), 1, "{zero}");
        assert!(!zero.contains("stroke-dasharray"), "{zero}");
        let missing = ring_svg(None, black, black, 26.);
        assert!(
            missing.contains("stroke-dasharray=\"1.5 1.5\""),
            "{missing}"
        );
        assert!(missing.contains("<line"), "{missing}");
        // Out of range values are clamped.
        let full = ring_svg(Some(3.0), black, black, 26.);
        let round = std::f32::consts::TAU * (13. - 26. / 9.);
        assert!(full.contains(&format!("stroke-dasharray=\"{round} {round}\"")));
    }

    #[test]
    fn the_version_line_names_sandhill() {
        assert!(version_line().starts_with(&format!("Sandhill {}", env!("CARGO_PKG_VERSION"))));
    }
}
