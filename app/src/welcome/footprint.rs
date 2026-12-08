//! Sandhill's Files, opened from Settings → Resources and Storage, which
//! stays selected: what Sandhill has put on the device chosen in Welcome,
//! read only, then the one whole-app uninstall (`docs/decisions/devices.md`,
//! "What Sandhill has put here, and uninstalling"; a port of
//! `app/src/welcome/start_screen/footprint.rs` and `app_uninstall.rs`).
//!
//! Uninstall: what it installed into the user's R and Python is ticked,
//! the agents it installed are not (sign-ins stay), history is kept unless
//! ticked, this device is ticked and others not. A review shows what goes,
//! what stays and the commands; Uninstall stops the device's work and
//! removes what it can; a finisher removes the folder once Sandhill has
//! closed. Projects, their `.sandhill` folders, data and results are never
//! touched.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_link::LOCAL;
use sandhill_proto::{
    Call, Footprint, FootprintItem, FootprintKind, InstalledKey, QuickInstalled, UninstallChoice,
    UninstallPlan, UninstallReport,
};

use super::widgets::{self, Kind, Size, wp};
use super::{Welcome, host_label, prefs};
use crate::daemon::Daemon;
use crate::look;

const READ_LIMIT: Duration = Duration::from_secs(60);
const RUN_LIMIT: Duration = Duration::from_secs(900);

/// One device's inventory and its uninstall choices.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Device {
    /// Which connection it was read through (its address), to read again
    /// when the device reconnects.
    link: Option<usize>,
    footprint: Option<Result<Footprint, String>>,
    selected: bool,
    skipped: HashSet<InstalledKey>,
    agents: BTreeSet<String>,
    /// The references and the full pipeline's files, with Remove.
    pub(super) reads: super::footprint_reads::ReadsStorage,
}

impl Device {
    fn choice(&self, keep_history: bool) -> Option<UninstallChoice> {
        let footprint = self.footprint.as_ref()?.as_ref().ok()?;
        Some(UninstallChoice {
            installed: external_installs(footprint)
                .map(installed_key)
                .filter(|key| !self.skipped.contains(key))
                .collect(),
            agents: footprint
                .agents
                .iter()
                .filter(|agent| self.agents.contains(&agent.name))
                .map(|agent| agent.name.clone())
                .collect(),
            keep_history,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Reviewed {
    host: String,
    plan: Result<UninstallPlan, String>,
}

type DeviceResult = (String, Result<UninstallReport, String>);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Exit {
    Trash,
    Quit,
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Phase {
    #[default]
    Choose,
    Reviewing,
    Review(Vec<Reviewed>),
    Running,
    Report(Vec<DeviceResult>, Option<Exit>),
}

/// How the app itself would go.
#[derive(Clone, Debug, PartialEq)]
enum AppRemoval {
    Trash { path: String, size: Option<u64> },
    Development,
    Unavailable(String),
}

impl AppRemoval {
    fn read() -> Self {
        match preview_path() {
            Ok(Some(path)) => Self::Trash {
                size: bundle_bytes(&path),
                path: path.display().to_string(),
            },
            Ok(None) => Self::Development,
            Err(error) => Self::Unavailable(error),
        }
    }

    fn line(&self) -> String {
        match self {
            Self::Trash { .. } => "When all ticked devices confirm success, you can move this app to the Trash and quit.".into(),
            Self::Development => "This copy is running from source. Sandhill will quit without moving the executable to the Trash.".into(),
            Self::Unavailable(error) => format!("Sandhill cannot move the app to the Trash: {error}"),
        }
    }
}

/// The page's state, kept while Welcome is open.
#[derive(Clone)]
pub struct FootprintPage {
    devices: Signal<BTreeMap<String, Device>>,
    daemons: Rc<RefCell<HashMap<String, Rc<Daemon>>>>,
    app: Signal<Option<AppRemoval>>,
    delete_history: Signal<bool>,
    phase: Signal<Phase>,
    commands: Signal<BTreeSet<String>>,
    message: Signal<Option<String>>,
    /// Welcome's: reads, the review and the uninstall run to their end,
    /// though the page or button that started them is drawn again.
    owner: Owner,
}

impl Default for FootprintPage {
    fn default() -> Self {
        Self::new()
    }
}

impl FootprintPage {
    pub fn new() -> Self {
        FootprintPage {
            devices: signal(BTreeMap::new()),
            daemons: Rc::default(),
            app: signal(None),
            delete_history: signal(false),
            phase: signal(Phase::Choose),
            commands: signal(BTreeSet::new()),
            message: signal(None),
            owner: Owner::current(),
        }
    }

    /// Runs `future` under Welcome's owner: nsh ends a task with the owner
    /// it was started under, and the page draws itself again as a device's
    /// tab is pressed or a reply comes in ([`super::resources`] has the same).
    fn task(&self, future: impl std::future::Future<Output = ()> + 'static) {
        self.owner.run(|| {
            spawn(future);
        });
    }

    /// An uninstall runs: Welcome stays on this page and opens nothing.
    pub fn running(&self) -> bool {
        matches!(self.phase.get_untracked(), Phase::Running)
            || matches!(self.phase.get_untracked(), Phase::Report(_, Some(_)))
    }

    fn edit(&self, host: &str, f: impl FnOnce(&mut Device)) {
        self.devices.update(|d| {
            if let Some(device) = d.get_mut(host) {
                f(device);
            }
        });
    }

    pub(super) fn edit_device(&self, host: &str, f: impl FnOnce(&mut Device)) {
        self.edit(host, f);
    }

    pub(super) fn spawn_task(&self, future: impl std::future::Future<Output = ()> + 'static) {
        self.task(future);
    }

    pub(super) fn daemon_of(&self, host: &str) -> Option<Rc<Daemon>> {
        self.daemons.borrow().get(host).cloned()
    }

    /// Reads a device's inventory again, as Read Again does.
    pub(super) fn refresh_footprint(&self, host: &str) {
        if let Some(daemon) = self.daemon_of(host) {
            self.read(host.to_string(), daemon);
        }
    }

    /// Lists this Mac and every connected device, and reads those not
    /// read through their present connection.
    pub fn sync(&self, w: &Welcome) {
        if !matches!(self.phase.get_untracked(), Phase::Choose) {
            return;
        }
        let connected: HashMap<String, Rc<Daemon>> = w
            .connected_daemons()
            .into_iter()
            .filter(|(host, _)| !w.resources.blocked(host))
            .collect();
        let mut devices = self.devices.get_untracked();
        let before = devices.clone();
        devices.entry(LOCAL.into()).or_insert_with(|| Device {
            selected: true,
            ..Device::default()
        });
        devices.retain(|host, d| host == LOCAL || d.selected || connected.contains_key(host));
        for host in connected.keys() {
            devices.entry(host.clone()).or_default();
        }
        let mut read = Vec::new();
        for (host, device) in devices.iter_mut() {
            let live = connected.get(host);
            let link = live.map(|d| Rc::as_ptr(d) as usize);
            if device.link != link {
                device.footprint = None;
                device.link = link;
                match live {
                    Some(daemon) => {
                        self.daemons
                            .borrow_mut()
                            .insert(host.clone(), daemon.clone());
                        read.push((host.clone(), daemon.clone()));
                    }
                    None => {
                        self.daemons.borrow_mut().remove(host);
                    }
                }
            }
        }
        if devices != before {
            self.devices.set(devices);
        }
        for (host, daemon) in read {
            self.read(host, daemon);
        }
        if self.app.get_untracked().is_none() {
            self.app.set(Some(AppRemoval::read()));
        }
    }

    fn read(&self, host: String, daemon: Rc<Daemon>) {
        self.read_reads(host.clone(), daemon.clone());
        let call = daemon.call_within::<Footprint>(Call::Footprint, READ_LIMIT);
        let page = self.clone();
        let link = Rc::as_ptr(&daemon) as usize;
        self.task(async move {
            let reply = call
                .await
                .map_err(|error| format!("Couldn't read this device: {error}"));
            page.edit(&host, |d| {
                if d.link == Some(link) {
                    d.footprint = Some(reply);
                }
            });
        });
    }

    fn review(&self, w: &Welcome) {
        if !matches!(self.phase.get_untracked(), Phase::Choose) || crate::quit::active() {
            return;
        }
        let keep_history = !self.delete_history.get_untracked();
        let devices = self.devices.get_untracked();
        let Some(targets) = devices
            .iter()
            .filter(|(_, d)| d.selected)
            .map(|(host, d)| {
                let daemon = self.daemons.borrow().get(host).cloned()?;
                Some((host.clone(), daemon, d.choice(keep_history)?))
            })
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        if targets.is_empty() || self.app.get_untracked().is_none() {
            return;
        }
        batch(|| {
            self.phase.set(Phase::Reviewing);
            self.commands.set(BTreeSet::new());
            self.message.set(None);
        });
        w.scroll_to_top();
        let page = self.clone();
        self.task(async move {
            let mut plans = Vec::new();
            for (host, daemon, choice) in targets {
                let plan = daemon
                    .call_within::<UninstallPlan>(Call::PlanUninstall { choice }, READ_LIMIT)
                    .await
                    .map_err(|error| {
                        format!("Couldn't review this device. Check its connection and try again: {error}")
                    });
                plans.push(Reviewed { host, plan });
            }
            page.phase.set(Phase::Review(plans));
        });
    }

    fn run(&self, w: &Welcome) {
        if crate::quit::active() {
            return;
        }
        if w.resources.busy() {
            self.message.set(Some(
                "Wait for Resources and Storage to finish, then try again.".into(),
            ));
            return;
        }
        let Phase::Review(mut reviewed) = self.phase.get_untracked() else {
            return;
        };
        if !reviewed.iter().all(can_run) {
            return;
        }
        reviewed.sort_by_key(|r| r.host == LOCAL);
        let packaged = matches!(self.app.get_untracked(), Some(AppRemoval::Trash { .. }));
        batch(|| {
            self.phase.set(Phase::Running);
            self.message.set(None);
        });
        let dirty: Vec<_> = w
            .projects_open()
            .into_iter()
            .map(|(wb, ..)| wb)
            .filter(|wb| wb.any_unsaved())
            .collect();
        let (page, w) = (self.clone(), w.clone());
        self.task(async move {
            for wb in &dirty {
                // Nothing here can answer a linked data file's card: it
                // stays unsaved, and nothing is removed.
                let (tx, rx) = tokio::sync::oneshot::channel();
                wb.autosave_all_then(move |saved| {
                    let _ = tx.send(saved);
                });
                let _ = rx.await;
            }
            if dirty.iter().any(|wb| wb.any_unsaved()) {
                batch(|| {
                    page.phase.set(Phase::Review(reviewed));
                    page.message.set(Some("Some edited files couldn't be saved. Nothing was removed. Save the files and try again.".into()));
                });
                return;
            }
            let mut results: Vec<DeviceResult> = Vec::new();
            let mut exit = None;
            for Reviewed { host, plan } in reviewed {
                let local = host == LOCAL;
                if local && !results.iter().all(|(_, r)| confirmed(r)) {
                    results.push((host, Err("Not started. Check the server reports before uninstalling from this computer.".into())));
                    continue;
                }
                let Some(daemon) = page.daemons.borrow().get(&host).cloned() else {
                    results.push((
                        host,
                        Err(
                            "Not started. This device went offline. Connect and review again."
                                .into(),
                        ),
                    ));
                    continue;
                };
                if w.machine(&host)
                    .is_some_and(|m| m.link == super::Link::Connecting)
                    || !w.resources.hold_device(&host)
                {
                    results.push((host, Err("Not started. Wait for the connection or other maintenance to finish, then review again.".into())));
                    continue;
                }
                // Remembered before the request, in case the reply is lost
                // as the server shuts down.
                if let Err(error) = prefs::set_server_uninstalled(&host, true) {
                    w.resources.release_device(&host);
                    w.resources.allow(&host);
                    results.push((host, Err(format!("Not started. {error}"))));
                    continue;
                }
                let result = daemon
                    .call_within::<UninstallReport>(
                        Call::RunUninstall {
                            choice: plan.expect("only approved plans run").choice,
                            app_pid: local.then(std::process::id),
                        },
                        RUN_LIMIT,
                    )
                    .await;
                let may_be_finishing = match &result {
                    Ok(report) => !report.finishing.is_empty(),
                    Err(error) => !matches!(
                        error.downcast_ref(),
                        Some(sandhill_proto::client::ClientError::Remote(_))
                    ),
                };
                let result = result.map_err(|error| {
                    if let Some(sandhill_proto::client::ClientError::Remote(reason)) =
                        error.downcast_ref()
                    {
                        reason.clone()
                    } else {
                        format!("Removal could not be confirmed: {error}. Check this device before trying again.")
                    }
                });
                if local && (confirmed(&result) || may_be_finishing) {
                    exit = Some(if packaged && confirmed(&result) {
                        Exit::Trash
                    } else {
                        Exit::Quit
                    });
                }
                if !local || exit.is_some() {
                    w.forget_host(&host);
                }
                if !local || exit.is_none() {
                    w.resources.release_device(&host);
                    if local {
                        w.resources.allow(&host);
                    }
                }
                results.push((host, result));
            }
            page.devices.update(|devices| {
                for (host, _) in &results {
                    if let Some(d) = devices.get_mut(host) {
                        d.link = None;
                        d.footprint = None;
                    }
                }
            });
            for (host, _) in &results {
                page.daemons.borrow_mut().remove(host);
            }
            page.phase.set(Phase::Report(results, exit));
        });
    }

    fn finish(&self, exit: Exit) {
        if exit == Exit::Trash
            && let Some(AppRemoval::Trash { path, .. }) = self.app.get_untracked()
        {
            let page = self.clone();
            self.task(async move {
                match move_to_trash(PathBuf::from(&path)).await {
                    Ok(_) => nsh_core::element::desktop::quit(),
                    Err(error) => batch(|| {
                        page.message.set(Some(format!(
                            "The app wasn't moved to the Trash: {error}. Quit and move it to the Trash yourself."
                        )));
                        page.phase.update(|p| {
                            if let Phase::Report(_, pending) = p {
                                *pending = Some(Exit::Quit);
                            }
                        });
                    }),
                }
            });
            return;
        }
        nsh_core::element::desktop::quit();
    }

    fn reset(&self, w: &Welcome) {
        if matches!(self.phase.get_untracked(), Phase::Report(..)) {
            self.devices.update(|devices| {
                for (host, d) in devices.iter_mut() {
                    d.selected = host == LOCAL;
                }
            });
            self.delete_history.set(false);
        }
        batch(|| {
            self.message.set(None);
            self.phase.set(Phase::Choose);
        });
        w.scroll_to_top();
    }
}

impl Welcome {
    /// Review… on Sandhill's Files (the check aid's).
    pub fn footprint_review(&self) {
        self.footprint.review(self);
    }
}

// ---- The app's own bundle ----------------------------------------------

/// The running app's bundle, when it is Sandhill.app: never a
/// development build (`cargo run`) or a bundle reached through a link.
fn preview_path() -> Result<Option<PathBuf>, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    bundle_for_executable(&exe)
}

fn bundle_for_executable(executable: &Path) -> Result<Option<PathBuf>, String> {
    let (Some(macos), true) = (
        executable.parent(),
        executable
            .file_name()
            .is_some_and(|name| name == "sandhill"),
    ) else {
        return Ok(None);
    };
    let Some(contents) = macos.parent() else {
        return Ok(None);
    };
    let Some(bundle) = contents.parent() else {
        return Ok(None);
    };
    if macos.file_name().is_none_or(|n| n != "MacOS")
        || contents.file_name().is_none_or(|n| n != "Contents")
        || bundle.extension().is_none_or(|e| e != "app")
    {
        return Ok(None);
    }
    let canonical = bundle
        .canonicalize()
        .map_err(|e| format!("cannot resolve the running application bundle: {e}"))?;
    if canonical != bundle {
        return Err("refusing a symlinked application bundle path".into());
    }
    let plist = contents.join("Info.plist");
    for path in [bundle, contents, macos, executable, &plist] {
        let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            return Err("refusing a symlink in the running application bundle".into());
        }
    }
    if !bundle_identity_matches(&canonical)? {
        return Ok(None);
    }
    Ok(Some(canonical))
}

/// Read the exact identity before offering to put the running bundle in the
/// Trash. Foundation handles both XML and binary plists.
fn bundle_identity_matches(path: &Path) -> Result<bool, String> {
    use objc2_foundation::{NSBundle, NSString};

    let path = path.to_str().ok_or("application path is not valid UTF-8")?;
    let Some(bundle) = NSBundle::bundleWithPath(&NSString::from_str(path)) else {
        return Ok(false);
    };
    Ok([
        ("CFBundleIdentifier", "dev.sandhill.ide"),
        ("CFBundleExecutable", "sandhill"),
        ("CFBundlePackageType", "APPL"),
    ]
    .into_iter()
    .all(|(key, expected)| {
        bundle
            .objectForInfoDictionaryKey(&NSString::from_str(key))
            .and_then(|value| value.downcast::<NSString>().ok())
            .is_some_and(|value| *value == *NSString::from_str(expected))
    }))
}

fn bundle_bytes(path: &Path) -> Option<u64> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_dir() {
        return Some(meta.len());
    }
    path.read_dir().ok()?.try_fold(0_u64, |sum, entry| {
        Some(sum.saturating_add(bundle_bytes(&entry.ok()?.path())?))
    })
}

// ---- Helpers -------------------------------------------------------------

fn can_run(review: &Reviewed) -> bool {
    review
        .plan
        .as_ref()
        .is_ok_and(|plan| plan.refused.is_none())
}

fn confirmed(result: &Result<UninstallReport, String>) -> bool {
    result
        .as_ref()
        .is_ok_and(|report| report.success && report.left.is_empty())
}

fn local_first(devices: &BTreeMap<String, Device>) -> Vec<(String, Device)> {
    devices
        .get_key_value(LOCAL)
        .into_iter()
        .chain(devices.iter().filter(|(host, _)| host.as_str() != LOCAL))
        .map(|(h, d)| (h.clone(), d.clone()))
        .collect()
}

fn external_installs(footprint: &Footprint) -> impl Iterator<Item = &QuickInstalled> {
    footprint.installed.iter().filter(|item| {
        !matches!(
            item.kind.as_str(),
            "agent" | "own-environment" | "agent-folder" | "agent-setting"
        )
    })
}

fn installed_key(item: &QuickInstalled) -> InstalledKey {
    InstalledKey {
        kind: item.kind.clone(),
        name: item.name.clone(),
        place: item.place.clone(),
    }
}

fn install_name(item: &QuickInstalled) -> &str {
    match (item.kind.as_str(), item.name.as_str()) {
        ("agent", "claude") => "Claude Code",
        ("agent", "codex") => "Codex",
        (_, name) => name,
    }
}

fn install_choice_label(item: &QuickInstalled) -> String {
    let name = install_name(item);
    if item.kind != "agent" && !item.place.is_empty() {
        format!("{name} ({})", item.place)
    } else {
        name.into()
    }
}

fn size_mb(mb: u64) -> String {
    if mb >= 1024 {
        format!("{:.1} GB", mb as f64 / 1024.)
    } else if mb == 0 {
        "Less than 1 MB".into()
    } else {
        format!("{mb} MB")
    }
}

// ---- Drawing -------------------------------------------------------------

fn title(s: impl Into<String>) -> Text {
    text(s.into()).font_weight(FontWeight::SEMIBOLD)
}

fn detail(s: impl Into<String>) -> Text {
    widgets::small(s, wp().muted)
}

fn path_line(s: impl Into<String>) -> Text {
    detail(s).font_family(look::mono_family)
}

/// A settings row: name, path and note under it, size, and Show in Finder
/// for this Mac's absolute paths.
fn path_row(name: &str, path: &str, size: Option<String>, note: &str, local: bool) -> AnyElement {
    let mut under = view().gap(px(look::GAP_2));
    if !path.is_empty() {
        under = under.child(path_line(path));
    }
    if !note.is_empty() {
        under = under.child(detail(note));
    }
    let mut row = view()
        .flex_row()
        .items_center()
        .w_full()
        .min_h(move || px(look::row()))
        .gap(px(look::GAP_12))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_2))
                .child(text(name.to_string()))
                .child(under),
        )
        .child(size.map(|s| detail(s).flex_shrink_0()));
    if local && Path::new(path).is_absolute() {
        let shown = path.to_string();
        row = row.child(
            widgets::button("Show in Finder", None, Kind::Plain, Size::Card)
                .on_press(move || show_in_finder(&shown)),
        );
    }
    row.into_element()
}

/// Show in Finder.
fn show_in_finder(path: &str) {
    let path = PathBuf::from(path);
    crate::tasks::lasting(async move {
        let _ = reveal_path(path).await;
    });
}

fn item_row(item: &FootprintItem, local: bool) -> AnyElement {
    path_row(
        &item.what,
        &item.path,
        item.size_mb.map(size_mb),
        &item.note,
        local,
    )
}

fn install_row(item: &QuickInstalled, local: bool) -> AnyElement {
    let name = if item.version.is_empty() {
        install_name(item).to_string()
    } else {
        format!("{} {}", install_name(item), item.version)
    };
    let tool = match item.tool.as_str() {
        "brew" => "Homebrew",
        "r" => "R's own installer",
        "conda" => "mamba or conda",
        "native" => "Official installer",
        tool => tool,
    };
    let changed = if item.ours {
        ""
    } else {
        "Changed since Sandhill installed it. It stays."
    };
    let note = [tool, &item.date, &item.reason, changed]
        .into_iter()
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    path_row(&name, &item.place, None, &note, local)
}

fn plain_row(label: &str) -> AnyElement {
    widgets::settings_row(label, None).into_element()
}

/// Sandhill's Files: the device chosen in Welcome, named in the title, with
/// the device tabs of every page about one device, and Back to Resources
/// and Storage at its foot, as Explore a Table has to Start an Analysis
/// (Juanjose, 2026-11-27).
pub fn page(w: &Welcome) -> AnyElement {
    let f = w.footprint.clone();
    let _ = w.machines.get();
    untracked(|| f.sync(w));
    let devices = f.devices.get();
    let phase = f.phase.get();
    let current = w.selected_host.get();
    let mut column = view().w_full().gap(px(look::GAP_12)).child(
        text(format!("What Sandhill Has Put on {}", host_label(&current)))
            .text_size(move || px(look::page_title()))
            .line_height(look::page_title_line())
            .font_weight(FontWeight::BOLD)
            .test_id("footprint-title"),
    );
    if phase == Phase::Choose {
        column = column
            .child(super::devices::device_tabs(w, false))
            .child(inventory(w, &f, &current, &devices));
    }
    column = column.child(uninstall_card(w, &f, &devices, &phase));
    // An uninstall keeps Welcome here until its report is read.
    if !f.running() {
        let back = w.clone();
        column = column.child(
            view().flex_row().child(
                widgets::button("Back", None, Kind::Plain, Size::Row)
                    .test_id("footprint-back")
                    .on_press(move || back.show_page(super::Page::Resources)),
            ),
        );
    }
    column.into_element()
}

fn inventory(
    w: &Welcome,
    f: &FootprintPage,
    host: &str,
    devices: &BTreeMap<String, Device>,
) -> View {
    let p = wp();
    let local = host == LOCAL;
    // A server not connected now isn't listed: say so, and offer to
    // connect it, rather than show another device.
    let Some(device) = devices.get(host) else {
        let message = match w.machine(host).map(|m| m.link) {
            Some(super::Link::Connecting) => "Connecting…".to_string(),
            Some(super::Link::Failed(error)) => error,
            _ => "This device isn't connected. Connect to see what Sandhill put here.".into(),
        };
        return view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .test_id("footprint-not-connected")
            .child(text(message).flex_1().min_w(px(0.0)).text_color(p.muted))
            .child(super::devices::connection_button(w, host, "Connect"));
    };
    let reading = device.link.is_some() && device.footprint.is_none();
    let reload = device.link.is_some().then(|| {
        let (page, host) = (f.clone(), host.to_string());
        widgets::enabled(
            widgets::button("Read Again", None, Kind::Plain, Size::Card),
            !reading,
        )
        .on_press(move || {
            let daemon = page.daemons.borrow().get(&host).cloned();
            if let Some(daemon) = daemon {
                page.edit(&host, |d| d.footprint = None);
                page.read(host.clone(), daemon);
            }
        })
    });
    let footprint = match &device.footprint {
        Some(Ok(footprint)) => footprint.clone(),
        other => {
            let message = match other {
                Some(Err(error)) => error.clone(),
                _ if reading => "Reading what Sandhill put here…".into(),
                _ => "This device isn't connected. Connect to see what Sandhill put here.".into(),
            };
            return view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(text(message).flex_1().min_w(px(0.0)).text_color(p.muted))
                .child(reload);
        }
    };
    let app = if local { f.app.get() } else { None };
    let total = footprint.size_mb.saturating_add(match &app {
        Some(AppRemoval::Trash {
            size: Some(bytes), ..
        }) => bytes.div_ceil(1024 * 1024),
        _ => 0,
    });
    let mut head = view()
        .flex_row()
        .items_center()
        .w_full()
        .gap(px(look::GAP_8))
        .child(
            text(format!(
                "Sandhill's folder: {}. Listed files: {}.",
                footprint.folder,
                size_mb(total)
            ))
            .flex_1()
            .min_w(px(0.0)),
        );
    if local {
        let folder = footprint.folder.clone();
        head = head.child(
            widgets::button("Show in Finder", None, Kind::Plain, Size::Card)
                .on_press(move || show_in_finder(&folder)),
        );
    }
    let mut inv = view().gap(px(look::GAP_12)).child(head.child(reload));
    let mut reads = super::footprint_reads::rows(f, host, &device.reads);
    for (kind, label) in [
        (FootprintKind::Folder, "Sandhill's folder"),
        (FootprintKind::System, "Placed by the system"),
        (FootprintKind::AgentSetting, "Agent settings"),
        (FootprintKind::OldPlace, "Old places"),
    ] {
        let mut rows: Vec<_> = footprint
            .items
            .iter()
            .filter(|i| i.kind == kind)
            .map(|i| item_row(i, local))
            .collect();
        if kind == FootprintKind::Folder {
            rows.append(&mut reads.folder);
        }
        if !rows.is_empty() {
            inv = inv.child(widgets::settings_group(label, rows));
        }
        if kind == FootprintKind::Folder {
            if !reads.references.is_empty() {
                inv = inv.child(widgets::settings_group(
                    "References",
                    std::mem::take(&mut reads.references),
                ));
            }
            if !reads.work_folders.is_empty() {
                inv = inv.child(widgets::settings_group(
                    "Work folders",
                    std::mem::take(&mut reads.work_folders),
                ));
            }
            if let Some(error) = reads.error.take() {
                inv = inv.child(text(error).text_color(p.err));
            }
        }
    }
    if let Some(AppRemoval::Trash { path, size }) = &app {
        inv = inv.child(widgets::settings_group(
            "The app",
            vec![path_row(
                "Sandhill.app",
                path,
                size.map(|b| size_mb(b / (1024 * 1024))),
                "",
                true,
            )],
        ));
    }
    let mut installed: Vec<_> = external_installs(&footprint)
        .map(|i| install_row(i, local))
        .collect();
    if installed.is_empty() {
        installed.push(plain_row("No installs recorded"));
    }
    // R and Python lists them, for this computer or the server.
    let record = (w.clone(), host.to_string());
    installed.push(
        widgets::settings_row("Remove only some of these installs", None)
            .child(
                widgets::button("What Sandhill Installed", None, Kind::Plain, Size::Card)
                    .on_press(move || super::ready::show_record(&record.0, &record.1)),
            )
            .into_element(),
    );
    let agents = if footprint.agents.is_empty() {
        vec![plain_row("No agents recorded")]
    } else {
        footprint
            .agents
            .iter()
            .map(|i| install_row(i, local))
            .collect()
    };
    inv.child(widgets::settings_group(
        "Installed into your R and Python",
        installed,
    ))
    .child(widgets::settings_group("Agents Sandhill installed", agents))
}

fn uninstall_card(
    w: &Welcome,
    f: &FootprintPage,
    devices: &BTreeMap<String, Device>,
    phase: &Phase,
) -> View {
    let p = wp();
    let mut card = view()
        .gap(px(look::GAP_12))
        .p(px(look::PANE_PAD_X))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .test_id("uninstall-card")
        .child(title("Uninstall Sandhill"));
    if let Some(m) = f.message.get() {
        card = card.child(text(m).text_color(p.err));
    }
    match phase {
        Phase::Choose => card.child(choices(w, f, devices)),
        Phase::Reviewing => card.child(text("Preparing a review for each ticked device…")),
        Phase::Review(reviewed) => card.child(review(w, f, reviewed)),
        Phase::Running => card.child(text(
            "Saving edited files and uninstalling Sandhill. Please keep this window open.",
        )),
        Phase::Report(results, exit) => card.child(report(w, f, results, *exit)),
    }
}

fn choices(w: &Welcome, f: &FootprintPage, devices: &BTreeMap<String, Device>) -> View {
    let mut ticks = view().flex_row().flex_wrap().gap(px(look::GAP_8));
    let mut lists = view().gap(px(look::GAP_12));
    let mut ready = true;
    let mut selected = 0;
    for (host, device) in local_first(devices) {
        let (page, pick) = (f.clone(), host.clone());
        ticks = ticks.child(widgets::checkbox(
            device.selected,
            &host_label(&host),
            move |on| page.edit(&pick, |d| d.selected = on),
        ));
        if !device.selected {
            continue;
        }
        selected += 1;
        let Some(Ok(footprint)) = &device.footprint else {
            ready = false;
            let state = if device.link.is_none() {
                "Not connected. Connect or untick this device."
            } else if device.footprint.is_some() {
                "Couldn't read the installs. Choose this device above and click Read Again."
            } else {
                "Reading its installs…"
            };
            lists = lists.child(detail(format!("{}: {state}", host_label(&host))));
            continue;
        };
        let mut installs = view().gap(px(look::GAP_6)).child(title(host_label(&host)));
        let external: Vec<&QuickInstalled> = external_installs(footprint).collect();
        if !external.is_empty() {
            installs = installs.child(detail("Remove from your R and Python"));
            for item in external {
                let key = installed_key(item);
                let tick = !device.skipped.contains(&key);
                let (page, pick) = (f.clone(), host.clone());
                installs = installs.child(widgets::checkbox(
                    tick,
                    &install_choice_label(item),
                    move |on| {
                        page.edit(&pick, |d| {
                            if on {
                                d.skipped.remove(&key);
                            } else {
                                d.skipped.insert(key.clone());
                            }
                        })
                    },
                ));
            }
        }
        if !footprint.agents.is_empty() {
            installs = installs.child(detail(
                "Remove agents Sandhill installed. Your sign-ins stay.",
            ));
            for item in &footprint.agents {
                let (page, pick, agent) = (f.clone(), host.clone(), item.name.clone());
                installs = installs.child(widgets::checkbox(
                    device.agents.contains(&agent),
                    &install_choice_label(item),
                    move |on| {
                        page.edit(&pick, |d| {
                            if on {
                                d.agents.insert(agent.clone());
                            } else {
                                d.agents.remove(&agent);
                            }
                        })
                    },
                ));
            }
        }
        if external_installs(footprint).next().is_none() && footprint.agents.is_empty() {
            installs = installs.child(detail("No optional installs to remove."));
        }
        lists = lists.child(installs);
    }
    let local_selected = devices.get(LOCAL).is_some_and(|d| d.selected);
    let app = f.app.get();
    let history = f.delete_history;
    let (rev_f, rev_w) = (f.clone(), w.clone());
    view()
        .gap(px(look::GAP_12))
        .child(text("Sandhill stops background work and removes its files from the ticked devices. Your projects, data and results stay."))
        .child(title("Devices"))
        .child(ticks)
        .child(lists)
        .child(widgets::checkbox(
            history.get(),
            "Also delete Sandhill's history (conversations, file history, outputs)?",
            move |on| history.set(on),
        ))
        .child(detail(if local_selected {
            app.as_ref()
                .map_or_else(|| "Checking this copy of Sandhill…".into(), AppRemoval::line)
        } else {
            "Sandhill stays on this computer.".into()
        }))
        .child(widgets::dialog_buttons(vec![
            widgets::enabled(
                widgets::button("Review…", None, Kind::Primary, Size::Card),
                ready && selected > 0 && app.is_some(),
            )
            .test_id("uninstall-review")
            .on_press(move || rev_f.review(&rev_w)),
        ]))
}

fn plan_items(label: &str, items: &[FootprintItem], app: Option<&AppRemoval>) -> View {
    let mut v = view().gap(px(look::GAP_4)).child(title(label));
    if items.is_empty() && app.is_none() {
        v = v.child(detail("Nothing"));
    }
    for item in items {
        let mut entry = view().child(text(item.what.clone()));
        if !item.path.is_empty() {
            entry = entry.child(path_line(item.path.clone()));
        }
        if !item.note.is_empty() {
            entry = entry.child(detail(item.note.clone()));
        }
        v = v.child(entry);
    }
    match app {
        Some(AppRemoval::Trash { path, .. }) => {
            v.child(text("Sandhill.app")).child(path_line(path.clone()))
        }
        Some(other) => v.child(detail(other.line())),
        None => v,
    }
}

fn review(w: &Welcome, f: &FootprintPage, reviewed: &[Reviewed]) -> View {
    let p = wp();
    let shown = f.commands.get();
    let app = f.app.get();
    let mut v = view()
        .gap(px(look::GAP_12))
        .child(title("Review before uninstalling"));
    for Reviewed { host, plan } in reviewed {
        let mut device = view().gap(px(look::GAP_8)).child(title(host_label(host)));
        match plan {
            Ok(plan) => {
                let local_app = if host == LOCAL { app.as_ref() } else { None };
                device = device
                    .child(plan_items("Will remove", &plan.remove, local_app))
                    .child(plan_items("Will keep", &plan.keep, None));
                for note in &plan.notes {
                    device = device.child(detail(note.clone()));
                }
                if let Some(reason) = &plan.refused {
                    device = device.child(text(reason.clone()).text_color(p.err));
                }
                if !plan.steps.is_empty() {
                    let open = shown.contains(host);
                    let (commands, target) = (f.commands, host.clone());
                    device = device.child(
                        view().flex_row().child(
                            widgets::button(
                                if open {
                                    "Hide commands"
                                } else {
                                    "Show commands"
                                },
                                None,
                                Kind::Plain,
                                Size::Card,
                            )
                            .on_press(move || {
                                commands.update(|c| {
                                    if !c.remove(&target) {
                                        c.insert(target.clone());
                                    }
                                })
                            }),
                        ),
                    );
                    if open {
                        for step in &plan.steps {
                            device = device.child(
                                view()
                                    .gap(px(look::GAP_4))
                                    .child(detail(step.what.clone()))
                                    .child(super::install_confirm::command_block(&step.command)),
                            );
                        }
                    }
                }
            }
            Err(error) => device = device.child(text(error.clone()).text_color(p.err)),
        }
        v = v.child(device);
    }
    let (cancel_f, cancel_w, run_f, run_w) = (f.clone(), w.clone(), f.clone(), w.clone());
    v.child(widgets::dialog_buttons(vec![
        widgets::button("Cancel", None, Kind::Plain, Size::Card)
            .on_press(move || cancel_f.reset(&cancel_w)),
        widgets::enabled(
            widgets::button("Uninstall", None, Kind::Danger, Size::Card),
            reviewed.iter().all(can_run),
        )
        .test_id("uninstall-confirm")
        .on_press(move || run_f.run(&run_w)),
    ]))
}

fn report(w: &Welcome, f: &FootprintPage, results: &[DeviceResult], exit: Option<Exit>) -> View {
    let p = wp();
    let local = results.iter().find(|(host, _)| host == LOCAL);
    let all_done = results.iter().all(|(_, r)| confirmed(r));
    let mut v = view()
        .gap(px(look::GAP_12))
        .child(title("Uninstall report"));
    for (host, result) in results {
        let mut device = view().gap(px(look::GAP_6)).child(title(host_label(host)));
        match result {
            Ok(report) => {
                if !report.removed.is_empty() {
                    device = device.child(title("Removed"));
                    for path in &report.removed {
                        device = device.child(path_line(path.clone()));
                    }
                }
                if !report.left.is_empty() {
                    device = device.child(plan_items("Couldn't remove", &report.left, None));
                } else if !report.success {
                    device = device.child(detail("This device did not confirm removal."));
                }
                if !report.finishing.is_empty() {
                    device = device.child(title(if host == LOCAL {
                        "Finishes after Sandhill quits"
                    } else {
                        "Scheduled for removal after the server connection closes"
                    }));
                    for path in &report.finishing {
                        device = device.child(path_line(path.clone()));
                    }
                }
            }
            Err(error) => device = device.child(text(error.clone()).text_color(p.err)),
        }
        v = v.child(device);
    }
    if results
        .iter()
        .any(|(_, r)| r.as_ref().is_ok_and(|r| !r.finishing.is_empty()))
    {
        v = v.child(detail("If anything cannot be removed after Sandhill quits, look for sandhill-uninstall-leftovers.txt on that device's Desktop (Mac) or in its home folder (Linux)."));
    }
    if local.is_none() {
        let servers = results
            .iter()
            .filter(|(_, r)| confirmed(r))
            .map(|(host, _)| host_label(host))
            .collect::<Vec<_>>();
        v = v.child(detail(if servers.is_empty() {
            "Sandhill stays on this computer.".to_string()
        } else {
            format!(
                "Sandhill stays on this computer. Removal was confirmed on {}.",
                servers.join(", ")
            )
        }));
    } else if !all_done {
        v = v.child(detail("The app stays in place because not every ticked device confirmed removal. Review the reasons above before trying again."));
    } else if let Some(app) = f.app.get() {
        v = v.child(detail(app.line()));
    }
    let button = match exit {
        Some(exit) => {
            let page = f.clone();
            widgets::button(
                match exit {
                    Exit::Trash => "Move to Trash and Quit",
                    Exit::Quit => "Quit Sandhill",
                },
                None,
                Kind::Primary,
                Size::Card,
            )
            .on_press(move || page.finish(exit))
        }
        None => {
            let (page, w) = (f.clone(), w.clone());
            widgets::button("Done", None, Kind::Plain, Size::Card).on_press(move || page.reset(&w))
        }
    };
    v.child(widgets::dialog_buttons(vec![button]))
}

#[cfg(test)]
mod tests {
    use super::{Device, bundle_for_executable, confirmed, installed_key};
    use sandhill_proto::{
        Footprint, FootprintItem, FootprintKind, QuickInstalled, UninstallChoice, UninstallReport,
    };

    fn installed(kind: &str, name: &str) -> QuickInstalled {
        QuickInstalled {
            kind: kind.into(),
            name: name.into(),
            version: String::new(),
            place: "/example".into(),
            ours: true,
            date: String::new(),
            tool: String::new(),
            reason: String::new(),
        }
    }

    #[test]
    fn choices_default_to_external_installs_but_leave_agents_and_history() {
        let package = installed("r-package", "jsonlite");
        let key = installed_key(&package);
        let mut device = Device {
            footprint: Some(Ok(Footprint {
                folder: "/example/.sandhill".into(),
                size_mb: 1,
                items: Vec::new(),
                installed: vec![package, installed("own-environment", "sandhill")],
                agents: vec![installed("agent", "codex")],
            })),
            ..Device::default()
        };
        assert_eq!(
            device.choice(true),
            Some(UninstallChoice {
                installed: vec![key.clone()],
                agents: Vec::new(),
                keep_history: true,
            })
        );
        device.skipped.insert(key);
        device.agents.insert("codex".into());
        assert_eq!(
            device.choice(false),
            Some(UninstallChoice {
                installed: Vec::new(),
                agents: vec!["codex".into()],
                keep_history: false,
            })
        );
    }

    #[test]
    fn trash_requires_confirmed_removal_without_leftovers() {
        let mut report = UninstallReport {
            removed: Vec::new(),
            left: Vec::new(),
            finishing: vec!["/example/.sandhill".into()],
            success: false,
        };
        assert!(!confirmed(&Err("Offline".into())));
        assert!(!confirmed(&Ok(report.clone())));
        report.success = true;
        assert!(confirmed(&Ok(report.clone())));
        report.left.push(FootprintItem {
            path: "/example/left".into(),
            what: "An install".into(),
            kind: FootprintKind::OldPlace,
            size_mb: None,
            note: "Could not remove".into(),
        });
        assert!(!confirmed(&Ok(report)));
    }

    #[test]
    fn a_development_build_is_never_offered_for_the_trash() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("target/debug/sandhill");
        assert_eq!(bundle_for_executable(&exe), Ok(None));
        let other = dir.path().join("Other.app/Contents/MacOS/other");
        assert_eq!(bundle_for_executable(&other), Ok(None));
    }
}
