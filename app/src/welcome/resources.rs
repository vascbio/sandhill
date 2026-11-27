//! Resources and Storage: explicit, device-scoped maintenance
//! (`app/src/welcome/resource_manager.rs`; `docs/decisions/devices.md`,
//! Device management). The ticked devices' work and storage show as cards,
//! then the actions: stop background work, clean ticked storage. Reading
//! never connects a device that isn't ticked; a device that isn't
//! connected is only connected by Read.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_link::Target;
use sandhill_proto::Call;
use serde_json::{Value, json};

use super::widgets::{self, Kind, Size, Tip as _, wp};
use super::{Link, Page, Welcome, device_icon, host_label, prefs};
use crate::daemon::Daemon;
use crate::icons::icon;
use crate::look;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Stop,
    Force,
    Clean,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Stop => "Stop all background resources",
            Self::Force => "Force stop all background resources",
            Self::Clean => "Clean selected storage",
        }
    }
}

#[derive(Clone)]
struct Device {
    selected: bool,
    daemon: Option<Rc<Daemon>>,
    resources: Option<Value>,
    storage: Option<Value>,
    projects: Vec<String>,
    status: String,
    errors: Vec<String>,
    force_available: bool,
}

impl PartialEq for Device {
    fn eq(&self, o: &Self) -> bool {
        self.selected == o.selected
            && match (&self.daemon, &o.daemon) {
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
            && self.resources == o.resources
            && self.storage == o.storage
            && self.projects == o.projects
            && self.status == o.status
            && self.errors == o.errors
            && self.force_available == o.force_available
    }
}

/// Devices being stopped (`active`) or stopped and not reconnected by
/// themselves (`blocked`).
#[derive(Default)]
struct Maintenance {
    blocked: BTreeSet<String>,
    active: BTreeSet<String>,
}

/// The page's state, kept while it is shown or while an action runs.
#[derive(Clone)]
pub struct Resources {
    devices: Signal<BTreeMap<String, Device>>,
    categories: Signal<BTreeSet<String>>,
    confirm: Signal<Option<Action>>,
    busy: Signal<bool>,
    message: Signal<Option<String>>,
    /// Opened lists: a device's projects (its host) or a storage category
    /// (`host\0category`).
    expanded: Signal<BTreeSet<String>>,
    maintenance: Rc<RefCell<Maintenance>>,
    /// Welcome's: the page's reads and actions run to their end, though the
    /// row, button or card that started them is drawn again at once.
    owner: Owner,
}

impl Default for Resources {
    fn default() -> Self {
        Self::new()
    }
}

impl Resources {
    pub fn new() -> Self {
        Resources {
            devices: signal(BTreeMap::new()),
            categories: signal(BTreeSet::new()),
            confirm: signal(None),
            busy: signal(false),
            message: signal(None),
            expanded: signal(BTreeSet::new()),
            maintenance: Rc::default(),
            owner: Owner::current(),
        }
    }

    /// Runs `future` under Welcome's owner: nsh ends a task with the owner
    /// it was started under, and a press runs under the part of the page
    /// that drew its button, which the sidebar or the page draws again as
    /// soon as the page or `busy` changes.
    fn task(&self, future: impl std::future::Future<Output = ()> + 'static) {
        self.owner.run(|| {
            spawn(future);
        });
    }

    /// A device Welcome must not connect to by itself.
    pub fn blocked(&self, host: &str) -> bool {
        prefs::server_uninstalled(host) || self.maintenance.borrow().blocked.contains(host)
    }

    /// Lets an explicit Connect through, unless the device is being
    /// stopped now.
    pub fn allow(&self, host: &str) -> bool {
        let mut m = self.maintenance.borrow_mut();
        if m.active.contains(host) {
            return false;
        }
        m.blocked.remove(host);
        true
    }

    fn hold(&self, host: &str) -> bool {
        let mut m = self.maintenance.borrow_mut();
        if m.active.contains(host) {
            return false;
        }
        m.blocked.insert(host.into());
        m.active.insert(host.into());
        true
    }

    /// An action or inventory read is under way.
    pub fn busy(&self) -> bool {
        self.busy.get_untracked()
    }

    /// Holds a device for maintenance (an uninstall): Welcome doesn't
    /// reconnect it by itself. False when another is maintaining it.
    pub fn hold_device(&self, host: &str) -> bool {
        self.hold(host)
    }

    pub fn release_device(&self, host: &str) {
        self.release(host)
    }

    fn release(&self, host: &str) {
        self.maintenance.borrow_mut().active.remove(host);
    }

    /// Leaving the page drops its state, unless an action runs.
    pub fn leave(&self) {
        if !self.busy.get_untracked() {
            batch(|| {
                self.devices.set(BTreeMap::new());
                self.categories.set(BTreeSet::new());
                self.confirm.set(None);
                self.message.set(None);
                self.expanded.set(BTreeSet::new());
            });
        }
    }

    /// Opens the page for `current`: every known device listed, only
    /// `current` ticked, and the connected ones read.
    pub fn open(&self, w: &Welcome, current: String) {
        if self.busy.get_untracked() || !self.devices.with_untracked(BTreeMap::is_empty) {
            return;
        }
        let mut hosts: BTreeSet<String> = prefs::servers().into_iter().collect();
        hosts.extend(w.connected_daemons().into_iter().map(|(h, _)| h));
        hosts.insert(sandhill_link::LOCAL.into());
        hosts.insert(current.clone());
        let devices = hosts
            .into_iter()
            .map(|host| {
                let daemon = device_daemon(w, &host);
                let status = if daemon.is_some() {
                    "Connected. Inventory not read."
                } else {
                    "Not connected. Select and read inventory to connect explicitly."
                }
                .into();
                let device = Device {
                    selected: host == current,
                    daemon,
                    resources: None,
                    storage: (host == sandhill_link::LOCAL).then(prefs::storage_inventory),
                    projects: Vec::new(),
                    status,
                    errors: Vec::new(),
                    force_available: false,
                };
                (host, device)
            })
            .collect();
        self.devices.set(devices);
        self.read(false);
    }

    fn edit(&self, host: &str, f: impl FnOnce(&mut Device)) {
        self.devices.update(|d| {
            if let Some(device) = d.get_mut(host) {
                f(device);
            }
        });
    }

    /// A device's tick (the check aid's `resources-host`).
    pub fn toggle_host(&self, _w: &Welcome, host: &str) {
        if self.busy.get_untracked() {
            return;
        }
        self.edit(host, |d| d.selected = !d.selected);
        self.confirm.set(None);
    }

    /// A removable storage category's tick.
    pub fn toggle_category(&self, category: &str) {
        if self.busy.get_untracked() {
            return;
        }
        self.categories.update(|c| {
            if !c.remove(category) {
                c.insert(category.to_string());
            }
        });
        self.confirm.set(None);
    }

    pub fn cancel_question(&self) {
        if !self.busy.get_untracked() {
            self.confirm.set(None);
        }
    }

    /// Asks before an action (the check aid's `resources-ask`).
    pub fn ask(&self, _w: &Welcome, action: &str) -> Result<(), String> {
        self.request(match action {
            "stop" => Action::Stop,
            "force" => Action::Force,
            "clean" => Action::Clean,
            other => return Err(format!("no action {other:?}")),
        });
        Ok(())
    }

    /// Reads the ticked devices: what runs, what is stored, the projects.
    /// With `connect`, a ticked device that isn't connected is connected.
    fn read(&self, connect: bool) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.confirm.set(None);
        let mut selected = Vec::new();
        self.devices.update(|devices| {
            for (host, device) in devices.iter_mut().filter(|(_, d)| d.selected) {
                device.errors.clear();
                device.status = "Reading inventory…".into();
                selected.push((host.clone(), device.daemon.clone()));
            }
        });
        let r = self.clone();
        self.task(async move {
            for (host, existing) in selected {
                let blocked = r.maintenance.borrow().blocked.contains(&host);
                let restarting = existing.is_none() && blocked && connect;
                let daemon: Result<Rc<Daemon>, String> = match existing {
                    Some(daemon) => Ok(daemon),
                    None if prefs::server_uninstalled(&host) => Err("Use Connect on this server's device page before reading its inventory. Connecting installs Sandhill again.".into()),
                    None if blocked && !connect => Err("This device was stopped. Click Read selected inventories to explicitly restart only its daemon for inspection or cleanup.".into()),
                    None if connect => match Target::parse(&host) {
                        Ok(target) => Daemon::connect(target)
                            .await
                            .map(|(daemon, _)| Rc::new(daemon))
                            .map_err(|error| format!("{error:#}")),
                        Err(error) => Err(error.to_string()),
                    },
                    None => Err("Not connected. Read selected inventories to explicitly connect this device. Connecting can install or start its backend.".into()),
                };
                match daemon {
                    Ok(daemon) => {
                        let resources = daemon
                            .call_within::<Value>(Call::ResourceInventory, Duration::from_secs(30))
                            .await;
                        let storage = daemon
                            .call_within::<Value>(Call::StorageInventory, Duration::from_secs(30))
                            .await;
                        let projects = daemon
                            .call_within::<Vec<sandhill_proto::ProjectInfo>>(
                                Call::ListRecentProjects,
                                Duration::from_secs(10),
                            )
                            .await;
                        let allowed = !restarting || r.allow(&host);
                        r.edit(&host, |device| {
                            if !allowed {
                                device.errors.push("Another window is maintaining this device; it remains blocked.".into());
                            }
                            device.daemon = Some(daemon);
                            device.status = "Inventory read".into();
                            match resources {
                                Ok(value) => {
                                    device.errors.extend(strings(&value["errors"]));
                                    device.resources = Some(value);
                                }
                                Err(error) => {
                                    device.resources = None;
                                    device.errors.push(format!("Resources: {error:#}"));
                                }
                            }
                            match storage {
                                Ok(mut value) => {
                                    if host == sandhill_link::LOCAL {
                                        let mut local = prefs::storage_inventory();
                                        for key in ["entries", "locations", "notes"] {
                                            if let Value::Array(mut items) = local[key].take() {
                                                if let Some(all) = value[key].as_array_mut() {
                                                    all.append(&mut items);
                                                } else {
                                                    value[key] = Value::Array(items);
                                                }
                                            }
                                        }
                                        device.errors.extend(strings(&local["errors"]));
                                    }
                                    device.errors.extend(strings(&value["errors"]));
                                    device.storage = Some(value);
                                }
                                Err(error) => {
                                    device.storage = (host == sandhill_link::LOCAL)
                                        .then(prefs::storage_inventory);
                                    device.errors.push(format!("Storage: {error:#}"));
                                }
                            }
                            match projects {
                                Ok(projects) => {
                                    device.projects =
                                        projects.into_iter().map(|p| p.path).collect()
                                }
                                Err(error) => device.errors.push(format!("Projects: {error:#}")),
                            }
                        });
                    }
                    Err(error) => r.edit(&host, |device| {
                        device.status = "Not connected".into();
                        device.errors.push(error);
                        if host == sandhill_link::LOCAL {
                            device.storage = Some(prefs::storage_inventory());
                        }
                    }),
                }
            }
            r.busy.set(false);
        });
    }

    fn request(&self, action: Action) {
        if self.busy.get_untracked() {
            return;
        }
        let devices = self.devices.get_untracked();
        let categories = self.categories.get_untracked();
        let selected: Vec<_> = devices.iter().filter(|(_, d)| d.selected).collect();
        let local_only = action == Action::Clean && local_categories_only(&categories);
        let message = if selected.is_empty()
            || selected.iter().any(|(host, d)| {
                d.daemon.is_none() && !(local_only && host.as_str() == sandhill_link::LOCAL)
            }) {
            Some(
                "Read the inventory of every selected device first. Disconnected devices cannot be reported as successful.",
            )
        } else if action == Action::Clean && categories.is_empty() {
            Some("Select at least one removable storage category.")
        } else if action == Action::Force && !selected.iter().any(|(_, d)| d.force_available) {
            Some(
                "Try Stop resources first. Force only targets selected devices whose graceful stop was not confirmed.",
            )
        } else {
            None
        };
        batch(|| match message {
            Some(m) => self.message.set(Some(m.into())),
            None => {
                self.message.set(None);
                self.confirm.set(Some(action));
            }
        });
    }

    fn run(&self, w: &Welcome) {
        let Some(action) = self.confirm.get_untracked() else {
            return;
        };
        if self.busy.get_untracked() {
            return;
        }
        batch(|| {
            self.confirm.set(None);
            self.busy.set(true);
        });
        let mut selected: Vec<(String, Option<Rc<Daemon>>)> = self
            .devices
            .get_untracked()
            .into_iter()
            .filter(|(_, d)| d.selected && (action != Action::Force || d.force_available))
            .map(|(host, d)| (host, d.daemon))
            .collect();
        // Remote errors must prevent local app settings removal.
        selected.sort_by_key(|(host, _)| host == sandhill_link::LOCAL);
        let categories = self.categories.get_untracked();
        let (r, w) = (self.clone(), w.clone());
        r.message
            .set(Some("Saving edited documents before maintenance…".into()));
        let dirty: Vec<_> = w
            .projects_open()
            .into_iter()
            .map(|(wb, ..)| wb)
            .filter(|wb| wb.any_unsaved())
            .collect();
        self.task(async move {
            // Edited documents are saved first; if any stays unsaved,
            // nothing is sent (as today's).
            for wb in &dirty {
                let (tx, rx) = tokio::sync::oneshot::channel();
                wb.save_all_then(move |saved| {
                    let _ = tx.send(saved);
                });
                let _ = rx.await;
            }
            if dirty.iter().any(|wb| wb.any_unsaved()) {
                batch(|| {
                    r.message.set(Some(
                        "Could not save every edited document. No maintenance request was sent."
                            .into(),
                    ));
                    r.busy.set(false);
                });
                return;
            }
            let mut all_success = true;
            let mut local_settings_cleaned = false;
            for (host, daemon) in selected {
                let local_only = host == sandhill_link::LOCAL
                    && action == Action::Clean
                    && local_categories_only(&categories);
                if w.machine(&host).is_some_and(|m| m.link == Link::Connecting) {
                    all_success = false;
                    r.edit(&host, |d| {
                        d.status = "Not changed".into();
                        d.errors
                            .push("A connection is still opening. Wait before maintenance.".into());
                    });
                    continue;
                }
                let teardown = matches!(action, Action::Stop | Action::Force);
                if teardown && !r.hold(&host) {
                    all_success = false;
                    r.edit(&host, |d| {
                        d.status = "Not changed".into();
                        d.errors
                            .push("Another window is already maintaining this device.".into());
                    });
                    continue;
                }
                let call = match action {
                    Action::Stop | Action::Force => Call::StopResources {
                        force: action == Action::Force,
                    },
                    Action::Clean => Call::CleanStorage {
                        categories: categories
                            .iter()
                            .filter(|c| !matches!(c.as_str(), "app_settings" | "media_previews"))
                            .cloned()
                            .collect(),
                    },
                };
                let mut result: Result<Value, String> = if local_only {
                    Ok(
                        json!({"success": true, "results": [], "errors": [], "backend_requested": false}),
                    )
                } else if let Some(daemon) = &daemon {
                    daemon
                        .call_within::<Value>(call, Duration::from_secs(120))
                        .await
                        .map_err(|error| format!("{error:#}"))
                } else {
                    Err("Not connected. No backend operation was requested.".into())
                };
                let mut success = result.as_ref().is_ok_and(|value| match action {
                    Action::Stop | Action::Force => resources_stopped(value),
                    Action::Clean => operation_succeeded(value),
                });
                if host == sandhill_link::LOCAL
                    && action == Action::Clean
                    && categories.contains("app_settings")
                {
                    if all_success && success {
                        let value = prefs::clean_storage();
                        local_settings_cleaned = operation_succeeded(&value);
                        success &= local_settings_cleaned;
                        if let Ok(result) = &mut result {
                            result["local_settings"] = value;
                        }
                    } else {
                        success = false;
                        if let Ok(result) = &mut result {
                            result["local_settings"] = json!({"success": false, "errors": ["Preserved settings because another selected operation failed"]});
                        }
                    }
                }
                if teardown
                    && success
                    && let Some(daemon) = &daemon
                    && let Err(error) = daemon.stop_confirmed().await
                {
                    success = false;
                    if let Ok(value) = &mut result {
                        value["daemon_stop_error"] = json!(format!("{error:#}"));
                    }
                }
                all_success &= success;
                let detach = teardown && success;
                if detach {
                    w.forget_host(&host);
                }
                if teardown {
                    r.release(&host);
                }
                r.edit(&host, |device| {
                    device.status = if success {
                        format!("{}: confirmed", action.label())
                    } else {
                        format!("{}: not fully confirmed", action.label())
                    };
                    device.errors.clear();
                    match result {
                        Ok(value) => {
                            if teardown {
                                device.force_available = !success;
                                device.resources = Some(
                                    json!({"resources": value["remaining"], "errors": value["errors"]}),
                                );
                                if !resources_stopped(&value) {
                                    device.errors.push(stop_failure(&value));
                                }
                                if let Some(error) = value["daemon_stop_error"].as_str() {
                                    device.errors.push(format!(
                                        "Resources stopped, but daemon stop was not confirmed: {error}"
                                    ));
                                }
                            } else {
                                device.errors.push(
                                    serde_json::to_string_pretty(&value)
                                        .unwrap_or_else(|_| value.to_string()),
                                );
                                device.storage = None;
                            }
                        }
                        Err(error) => {
                            device.errors.push(format!(
                                "Disconnected or request failed. Completion is unknown: {error}"
                            ));
                            device.force_available = teardown;
                        }
                    }
                    if detach {
                        device.daemon = None;
                    }
                });
            }
            batch(|| {
                r.busy.set(false);
                r.message.set(Some(if all_success {
                    "Completed on every selected device. Review the per-device results below."
                        .into()
                } else {
                    "Not every selected operation succeeded. Review the per-device results below."
                        .into()
                }));
            });
            // Cleaning the app's settings closes it, as today's does.
            if local_settings_cleaned {
                nsh_core::element::desktop::quit();
            }
        });
    }
}

/// The link Resources uses for a device: Welcome's, else a project
/// window's.
fn device_daemon(w: &Welcome, host: &str) -> Option<Rc<Daemon>> {
    w.daemon(host).or_else(|| {
        w.projects_open()
            .into_iter()
            .find(|(wb, h, _)| h == host && wb.daemon().is_some())
            .and_then(|(wb, ..)| wb.daemon())
    })
}

impl Welcome {
    /// After a device's work was stopped: Welcome shows it stopped, and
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
}

pub fn resources_stopped(value: &Value) -> bool {
    value["stopped"].as_bool() == Some(true)
        && value["remaining"].as_array().is_some_and(Vec::is_empty)
        && value["errors"].as_array().is_some_and(Vec::is_empty)
}

fn operation_succeeded(value: &Value) -> bool {
    value["success"].as_bool() == Some(true)
        && value["errors"].as_array().is_some_and(Vec::is_empty)
        && value
            .get("remaining")
            .is_none_or(|remaining| remaining.as_array().is_some_and(Vec::is_empty))
        && value.get("results").is_none_or(|results| {
            results.as_array().is_some_and(|results| {
                results.iter().all(|result| {
                    result["removed"].as_bool() != Some(false)
                        && result.get("error").is_none_or(Value::is_null)
                })
            })
        })
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .map(|value| {
            value
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| value.to_string())
        })
        .collect()
}

pub fn stop_failure(value: &Value) -> String {
    let mut detail = strings(&value["errors"]);
    for resource in value["remaining"].as_array().into_iter().flatten() {
        detail.push(format!(
            "{}: {} ({})",
            text_of(resource, "kind"),
            text_of(resource, "label"),
            text_of(resource, "state")
        ));
    }
    if detail.is_empty() {
        detail.push("The daemon did not confirm an empty resource inventory".into());
    }
    detail.join("\n")
}

fn text_of(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or("").to_string()
}

fn local_categories_only(categories: &BTreeSet<String>) -> bool {
    !categories.is_empty()
        && categories
            .iter()
            .all(|category| matches!(category.as_str(), "app_settings" | "media_previews"))
}

/// "Media previews" for `media_previews`.
fn category_label(category: &str) -> String {
    let words = category.replace('_', " ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// A resource's icon by its kind: a kernel, the Terminal, a job or an agent.
fn kind_icon(kind: &str) -> &'static str {
    match kind {
        "kernel" => "cpu",
        sandhill_proto::TERMINAL_JOB => "run",
        sandhill_proto::TERMINAL_SHELL => "terminal",
        _ => "agent",
    }
}

// ---- Drawing -----------------------------------------------------------

/// Welcome's Resources and Storage page: the ticked devices' work and
/// storage as cards, then the actions, each with what it does.
pub fn page(w: &Welcome) -> AnyElement {
    let p = wp();
    let r = w.resources.clone();
    let devices = r.devices.get();
    if devices.is_empty() {
        return text("Reading devices…").text_color(p.muted).into_element();
    }
    let busy = r.busy.get();
    let mut ticks = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_8))
        .flex_1()
        .min_w(px(0.0));
    for (host, device) in &devices {
        let (tr, host_c) = (r.clone(), host.clone());
        let tw = w.clone();
        ticks = ticks.child(widgets::enabled(
            widgets::checkbox(device.selected, &host_label(host), move |_| {
                tr.toggle_host(&tw, &host_c)
            })
            .test_id(&format!("resources-tick-{host}")),
            !busy,
        ));
    }
    let read_r = r.clone();
    let header = view()
        .gap(px(look::GAP_8))
        .child(widgets::page_head(
            "Resources and Storage",
            "Only the devices you tick are affected. Project folders are never removed.",
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .w_full()
                .gap(px(look::GAP_8))
                .child(ticks)
                .child(
                    widgets::enabled(
                        widgets::button(
                            if busy { "Working…" } else { "Read" },
                            None,
                            Kind::Plain,
                            Size::Card,
                        ),
                        !busy,
                    )
                    .tip("Read the ticked devices. A device that isn't connected is connected now, which can install or start its backend.")
                    .test_id("resources-read")
                    .on_press(move || read_r.read(true)),
                ),
        );
    let mut column = view()
        .w_full()
        .gap(px(look::GAP_12))
        .on_key_down({
            let r = r.clone();
            move |e: &KeyEvent| {
                if e.key == "Escape" {
                    r.cancel_question();
                }
            }
        })
        .child(header);
    let mut none = true;
    for (host, device) in &devices {
        if device.selected {
            none = false;
            column = column.child(device_card(&r, host, device));
        }
    }
    if none {
        column = column.child(
            text("Tick a device to see what runs there and what it stores.").text_color(p.muted),
        );
    }
    column.child(actions(w, &r)).into_element()
}

fn section(title: &str, extra: String) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .child(text(title.to_string()).font_weight(FontWeight::SEMIBOLD))
        .child(widgets::small(extra, wp().muted))
}

/// One ticked device: what runs, what is stored, and its projects.
fn device_card(r: &Resources, host: &str, device: &Device) -> View {
    let p = wp();
    let busy = r.busy.get();
    let categories = r.categories.get();
    let expanded = r.expanded.get();
    let mut card = view()
        .w_full()
        .gap(px(look::GAP_12))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .rounded(px(look::RADIUS))
        .border_1()
        .border_color(p.line)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(icon(device_icon(host), look::icon_large, p.text))
                .child(text(host_label(host)).font_weight(FontWeight::SEMIBOLD))
                .child(view().flex_1())
                .child(widgets::small(device.status.clone(), p.muted)),
        );
    for error in &device.errors {
        // Storage cleanup reports its per-item results as JSON.
        card = card.child(if error.trim_start().starts_with('{') {
            scroll()
                .max_h(px(160.0))
                .rounded(px(4.0))
                .bg(p.chunk)
                .child(
                    view().p(px(look::GAP_8)).child(
                        text(error.clone())
                            .font_family(look::mono_family)
                            .text_size(move || px(look::small()))
                            .text_color(p.muted),
                    ),
                )
                .into_element()
        } else {
            text(error.clone()).text_color(p.err).into_element()
        });
    }
    // Running.
    match &device.resources {
        None => {
            card = card.child(
                view()
                    .gap(px(look::GAP_4))
                    .child(section("Running", String::new()))
                    .child(text("Read the device to see what runs there.").text_color(p.muted)),
            )
        }
        Some(resources) => {
            let resources: Vec<&Value> = resources["resources"]
                .as_array()
                .into_iter()
                .flatten()
                .collect();
            let mut list = view()
                .gap(px(look::GAP_2))
                .child(section("Running", resources.len().to_string()));
            if resources.is_empty() {
                list = list.child(text("Nothing running").text_color(p.muted));
            }
            for resource in resources {
                list = list.child(
                    view()
                        .flex_row()
                        .items_center()
                        .w_full()
                        .min_h(px(look::row() - 6.0))
                        .gap(px(look::GAP_4))
                        .child(icon(
                            kind_icon(&text_of(resource, "kind")),
                            look::icon_small,
                            p.muted,
                        ))
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(widgets::line(text_of(resource, "label")))
                                .child(resource["project"].as_str().map(|path| {
                                    widgets::line(path.to_string())
                                        .text_size(move || px(look::small()))
                                        .font_family(look::mono_family)
                                        .text_color(p.muted)
                                })),
                        )
                        .child(widgets::small(text_of(resource, "state"), p.muted)),
                );
            }
            card = card.child(list);
        }
    }
    // Storage.
    if let Some(storage) = &device.storage {
        let entries = storage["entries"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let sum = |keep: &dyn Fn(&Value) -> bool| -> u64 {
            entries
                .iter()
                .filter(|e| keep(e))
                .filter_map(|e| e["bytes"].as_u64())
                .sum()
        };
        let total = sum(&|_| true);
        let removable = sum(&|e| e["removable"].as_bool() == Some(true));
        let active = sum(&|e| e["active"].as_bool() == Some(true));
        let protected = total.saturating_sub(removable).saturating_sub(active);
        let protected_color = p.ink(28.0);
        let share = |part: u64| (part as f32 / total.max(1) as f32).clamp(0.0, 1.0);
        let legend = |color: AdaptiveColor, label: String| {
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(look::dot(color))
                .child(widgets::small(label, p.muted))
        };
        let mut list = view()
            .gap(px(look::GAP_6))
            .child(section("Storage", crate::units::file_size(total)));
        if total > 0 {
            list = list.child(
                view()
                    .flex_row()
                    .w_full()
                    .h(px(6.0))
                    .rounded_full()
                    .overflow_hidden()
                    .bg(p.ink(8.0))
                    .child(view().h_full().w(percentage(share(removable))).bg(p.accent))
                    .child(view().h_full().w(percentage(share(active))).bg(p.busy))
                    .child(
                        view()
                            .h_full()
                            .w(percentage(share(protected)))
                            .bg(protected_color),
                    ),
            );
        }
        list = list.child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(look::GAP_12))
                .child(legend(
                    p.accent,
                    format!("{} removable", crate::units::file_size(removable)),
                ))
                .child(legend(
                    p.busy,
                    format!("{} in use", crate::units::file_size(active)),
                ))
                .child(legend(
                    protected_color,
                    format!("{} protected", crate::units::file_size(protected)),
                )),
        );
        for location in storage["locations"].as_array().into_iter().flatten() {
            list = list.child(
                view()
                    .flex_row()
                    .w_full()
                    .gap(px(look::GAP_4))
                    .child(widgets::small(
                        format!("{}:", text_of(location, "label")),
                        p.muted,
                    ))
                    .child(
                        widgets::line(text_of(location, "path"))
                            .flex_1()
                            .text_size(move || px(look::small()))
                            .text_color(p.muted)
                            .font_family(look::mono_family),
                    ),
            );
        }
        for note in storage["notes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            list = list.child(widgets::small(note.to_string(), p.muted));
        }
        // One row per category, its items listed when opened.
        let mut groups: Vec<(String, Vec<&Value>)> = Vec::new();
        for entry in entries {
            let category = text_of(entry, "category");
            match groups.iter_mut().find(|(c, _)| *c == category) {
                Some((_, items)) => items.push(entry),
                None => groups.push((category, vec![entry])),
            }
        }
        for (category, items) in groups {
            let size: u64 = items.iter().filter_map(|e| e["bytes"].as_u64()).sum();
            let is_removable = items.iter().any(|e| e["removable"].as_bool() == Some(true));
            let in_use = items.iter().any(|e| e["active"].as_bool() == Some(true));
            let checked = categories.contains(&category);
            let key = format!("{host}\u{0}{category}");
            let open = expanded.contains(&key);
            let summary = if items.len() == 1 {
                text_of(items[0], "path")
            } else {
                format!("{} items", items.len())
            };
            let (tick_r, tick_c) = (r.clone(), category.clone());
            let open_r = r.clone();
            let mut tick = view()
                .w(move || px(look::control_row()))
                .flex_shrink_0()
                .pt(px(look::GAP_2));
            if is_removable {
                tick = tick.child(widgets::enabled(
                    widgets::checkbox(checked, "", move |_| tick_r.toggle_category(&tick_c))
                        .label(category_label(&category))
                        .test_id(&format!("category-{category}")),
                    !busy,
                ));
            }
            let mut size_col = view()
                .flex_shrink_0()
                .items_end()
                .child(text(crate::units::file_size(size)).tabular_nums());
            if !is_removable {
                size_col = size_col.child(widgets::small(
                    if in_use { "In use" } else { "Protected" },
                    p.muted,
                ));
            }
            let mut block = view()
                .w_full()
                .pt(px(look::GAP_8))
                .border_t(px(1.0))
                .border_t_color(p.line)
                .child(
                    view()
                        .flex_row()
                        .items_start()
                        .w_full()
                        .min_h(move || px(look::row()))
                        .gap(px(look::GAP_8))
                        .child(tick)
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .rounded(px(look::CONTROL_RADIUS))
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
                                .child(text(category_label(&category)))
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .min_w(px(0.0))
                                        .gap(px(look::GAP_4))
                                        .child(icon(
                                            if open {
                                                "chevron.down"
                                            } else {
                                                "chevron.right"
                                            },
                                            look::icon_small,
                                            p.muted,
                                        ))
                                        .child({
                                            let s = widgets::line(summary)
                                                .text_size(move || px(look::small()))
                                                .text_color(p.muted);
                                            if items.len() == 1 {
                                                s.font_family(look::mono_family)
                                            } else {
                                                s
                                            }
                                        }),
                                )
                                .on_press(move || {
                                    open_r.expanded.update(|e| {
                                        if !e.remove(&key) {
                                            e.insert(key.clone());
                                        }
                                    })
                                }),
                        )
                        .child(size_col),
                );
            if open {
                let mut details = view()
                    .pl(px(look::control_row() + look::GAP_8))
                    .pt(px(look::GAP_6))
                    .gap(px(look::GAP_6));
                for item in items {
                    details = details.child(
                        view()
                            .child(
                                view()
                                    .flex_row()
                                    .gap(px(look::GAP_8))
                                    .child(
                                        widgets::line(text_of(item, "path"))
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .font_family(look::mono_family)
                                            .text_size(move || px(look::small()))
                                            .text_color(p.muted),
                                    )
                                    .child(widgets::small(
                                        crate::units::file_size(
                                            item["bytes"].as_u64().unwrap_or(0),
                                        ),
                                        p.muted,
                                    )),
                            )
                            .child(
                                item["reason"]
                                    .as_str()
                                    .map(|reason| widgets::small(reason.to_string(), p.muted)),
                            ),
                    );
                }
                block = block.child(details);
            }
            list = list.child(block);
        }
        for error in storage["errors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            list = list
                .child(text(format!("Storage measurement incomplete: {error}")).text_color(p.err));
        }
        card = card.child(list);
    }
    // Projects: never removed, so one line unless opened.
    if !device.projects.is_empty() {
        let open = expanded.contains(host);
        let (toggle_r, toggle) = (r.clone(), host.to_string());
        let mut block = view().gap(px(look::GAP_4)).child(
            view()
                .flex_row()
                .items_center()
                .min_h(move || px(look::row()))
                .gap(px(look::GAP_4))
                .rounded(px(look::CONTROL_RADIUS))
                .cursor_pointer()
                .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
                .child(icon(
                    if open {
                        "chevron.down"
                    } else {
                        "chevron.right"
                    },
                    look::icon_small,
                    p.muted,
                ))
                .child(
                    text(format!(
                        "{} project{}, never removed",
                        device.projects.len(),
                        if device.projects.len() == 1 { "" } else { "s" }
                    ))
                    .text_color(p.muted),
                )
                .on_press(move || {
                    toggle_r.expanded.update(|e| {
                        if !e.remove(&toggle) {
                            e.insert(toggle.clone());
                        }
                    })
                }),
        );
        if open {
            for path in &device.projects {
                block = block.child(
                    widgets::small(path.clone(), p.muted)
                        .pl(move || px(look::icon() + look::GAP_4))
                        .font_family(look::mono_family),
                );
            }
        }
        card = card.child(block);
    }
    card
}

/// The actions, each beside what it does, or the confirmation of one.
fn actions(w: &Welcome, r: &Resources) -> View {
    let p = wp();
    let busy = r.busy.get();
    let devices = r.devices.get();
    let categories = r.categories.get();
    let mut column = view()
        .gap(px(look::GAP_12))
        .child(text("Actions").font_weight(FontWeight::SEMIBOLD))
        .child(r.message.get().map(|m| text(m).text_color(p.muted)));
    let asking = r.confirm.get();
    let row = |title: &str, detail: String, buttons: Vec<View>| {
        let mut right = view().flex_row().flex_shrink_0().gap(px(look::GAP_8));
        for b in buttons {
            right = right.child(b);
        }
        view()
            .flex_row()
            .items_start()
            .w_full()
            .gap(px(look::GAP_12))
            .p(px(look::GAP_12))
            .rounded(px(look::RADIUS))
            .border_1()
            .border_color(p.line)
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(look::GAP_4))
                    .child(text(title.to_string()).font_weight(FontWeight::SEMIBOLD))
                    .child(widgets::small(detail, p.muted)),
            )
            .child(right)
    };
    let force_available = devices.values().any(|d| d.selected && d.force_available);
    let stop_r = r.clone();
    let mut stop_buttons = vec![
        widgets::enabled(
            widgets::button("Stop…", None, Kind::Plain, Size::Card),
            !busy,
        )
        .test_id("resources-stop")
        .on_press(move || stop_r.request(Action::Stop)),
    ];
    if force_available {
        let force_r = r.clone();
        stop_buttons.push(
            widgets::enabled(
                widgets::button("Force Stop…", None, Kind::Danger, Size::Card),
                !busy,
            )
            .on_press(move || force_r.request(Action::Force)),
        );
    }
    column = column.child(row(
        "Stop background work",
        "Stops kernels, terminals, jobs and agents on the ticked devices, then their backend. Nothing is deleted. Read restarts only the backend.".into(),
        stop_buttons,
    ));
    let ticked: u64 = devices
        .values()
        .filter(|d| d.selected)
        .filter_map(|d| d.storage.as_ref())
        .flat_map(|s| s["entries"].as_array().into_iter().flatten())
        .filter(|e| categories.contains(&text_of(e, "category")))
        .filter_map(|e| e["bytes"].as_u64())
        .sum();
    let clean_detail = if categories.is_empty() {
        "Tick removable storage above. History needs its own tick; cleaning app settings closes Sandhill.".to_string()
    } else {
        format!(
            "{}: {} on the ticked devices. Ticked history cannot be recovered.",
            categories
                .iter()
                .map(|c| category_label(c))
                .collect::<Vec<_>>()
                .join(", "),
            crate::units::file_size(ticked)
        )
    };
    let clean_r = r.clone();
    column = column.child(row(
        "Clean ticked storage",
        clean_detail,
        vec![
            widgets::enabled(
                widgets::button("Clean…", None, Kind::Plain, Size::Card),
                !(busy || categories.is_empty()),
            )
            .test_id("resources-clean")
            .on_press(move || clean_r.request(Action::Clean)),
        ],
    ));
    // Stop, Force Stop and Clean affect everything on the ticked devices,
    // so they ask on a card over the dimmed window (Juanjose, 2026-11-26).
    column =
        column.child(asking.map(|action| question(w, r, action, &devices, &categories, ticked)));
    // Sandhill's Files opens with this page still selected, for the device
    // chosen in Welcome (Juanjose, 2026-11-27: it was a row of its own).
    let open_w = w.clone();
    column.child(row(
        "Sandhill’s Files",
        "See Sandhill’s files and installs, or review what uninstalling would remove.".into(),
        vec![
            widgets::enabled(
                widgets::button("Open", None, Kind::Plain, Size::Card),
                !busy,
            )
            .test_id("resources-files-open")
            .on_press(move || open_w.show_page(Page::Footprint)),
        ],
    ))
}

/// What a Stop stops on the ticked devices that have been read ("2
/// kernels, 1 terminal and 1 agent", or "Nothing"); none before a read.
fn running_summary(devices: &BTreeMap<String, Device>) -> Option<String> {
    let mut read = false;
    // Kernels, jobs, terminals, agents.
    let mut counts = [0usize; 4];
    for device in devices.values().filter(|d| d.selected) {
        let Some(resources) = &device.resources else {
            continue;
        };
        read = true;
        for resource in resources["resources"].as_array().into_iter().flatten() {
            let kind = text_of(resource, "kind");
            counts[match kind.as_str() {
                "kernel" => 0,
                k if k == sandhill_proto::TERMINAL_JOB => 1,
                k if k == sandhill_proto::TERMINAL_SHELL => 2,
                _ => 3,
            }] += 1;
        }
    }
    read.then(|| {
        let names = [
            ("kernel", "kernels"),
            ("job", "jobs"),
            ("terminal", "terminals"),
            ("agent", "agents"),
        ];
        let parts: Vec<String> = counts
            .iter()
            .zip(names)
            .filter(|(n, _)| **n > 0)
            .map(|(n, (one, many))| format!("{n} {}", if *n == 1 { one } else { many }))
            .collect();
        match parts.as_slice() {
            [] => "Nothing".to_string(),
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        }
    })
}

/// The words of `action`'s card: its question, what will stop or be
/// deleted, and its verb.
fn question_words(
    action: Action,
    devices: &str,
    running: Option<String>,
    categories: &str,
    size: &str,
) -> (String, Vec<String>, &'static str) {
    let stops = match running.as_deref() {
        None => "Kernels, terminals, jobs and agents stop, then the backend.".to_string(),
        Some("Nothing") => "Nothing is running; the backend stops.".to_string(),
        Some(running) => format!("{running} stop, then the backend."),
    };
    match action {
        Action::Stop => (
            format!("Stop background work on {devices}?"),
            vec![stops, "Nothing is deleted.".to_string()],
            "Stop",
        ),
        Action::Force => (
            format!("Force stop on {devices}?"),
            vec![
                stops,
                "Work held in memory can be lost. Use it only when Stop didn't finish.".to_string(),
            ],
            "Force Stop",
        ),
        Action::Clean => (
            format!("Clean {categories} on {devices}?"),
            vec![
                format!("{size} of ticked files are deleted."),
                "History can't be brought back, and cleaning app settings closes Sandhill."
                    .to_string(),
            ],
            "Clean",
        ),
    }
}

/// An action's card (the card rule: it affects everything running on the
/// device): its question, what will stop or be deleted, then Cancel and
/// the red verb.
fn question_card(
    title: String,
    lines: Vec<String>,
    verb: &'static str,
    cancel: impl Fn() + 'static,
    go: impl Fn() + 'static,
) -> View {
    let p = wp();
    let mut card = view()
        .test_id("resources-confirm")
        .child(widgets::dialog_title(title));
    for line in lines {
        card = card.child(text(line).text_color(p.muted));
    }
    card.child(widgets::dialog_buttons(vec![
        widgets::button("Cancel", None, Kind::Plain, Size::Card)
            .test_id("resources-confirm-cancel")
            .on_press(cancel),
        widgets::button(verb, None, Kind::Danger, Size::Card)
            .test_id("resources-confirm-go")
            .on_press(go),
    ]))
}

/// Stop's, Force Stop's or Clean's card over the dimmed window: Escape or
/// a press on the dimmed window is Cancel (Juanjose, 2026-11-26; they were
/// asked in the action's row).
fn question(
    w: &Welcome,
    r: &Resources,
    action: Action,
    devices: &BTreeMap<String, Device>,
    categories: &BTreeSet<String>,
    ticked: u64,
) -> AnyElement {
    let selected = devices
        .iter()
        .filter(|(_, d)| d.selected && (action != Action::Force || d.force_available))
        .map(|(host, _)| host_label(host))
        .collect::<Vec<_>>()
        .join(", ");
    let categories = categories
        .iter()
        .map(|c| category_label(c))
        .collect::<Vec<_>>()
        .join(", ");
    let (title, lines, verb) = question_words(
        action,
        &selected,
        running_summary(devices),
        &categories,
        &crate::units::file_size(ticked),
    );
    let (cancel_r, run_r, run_w, close_r) = (r.clone(), r.clone(), w.clone(), r.clone());
    widgets::dialog(
        question_card(
            title,
            lines,
            verb,
            move || cancel_r.cancel_question(),
            move || run_r.run(&run_w),
        ),
        move || close_r.cancel_question(),
    )
}

#[cfg(test)]
mod tests {
    use super::{
        Action, local_categories_only, operation_succeeded, question_words, resources_stopped,
    };
    use serde_json::json;

    /// Each card says what will stop or be deleted, and its verb.
    #[test]
    fn each_card_says_what_happens() {
        let (title, lines, verb) = question_words(
            Action::Stop,
            "This Mac",
            Some("2 kernels and 1 terminal".into()),
            "",
            "",
        );
        assert_eq!(title, "Stop background work on This Mac?");
        assert_eq!(
            lines,
            [
                "2 kernels and 1 terminal stop, then the backend.",
                "Nothing is deleted."
            ]
        );
        assert_eq!(verb, "Stop");
        let (_, lines, _) = question_words(Action::Stop, "This Mac", None, "", "");
        assert_eq!(
            lines[0],
            "Kernels, terminals, jobs and agents stop, then the backend."
        );
        let (_, lines, verb) = question_words(Action::Force, "lab", Some("Nothing".into()), "", "");
        assert_eq!(lines[0], "Nothing is running; the backend stops.");
        assert_eq!(verb, "Force Stop");
        let (title, lines, verb) =
            question_words(Action::Clean, "This Mac", None, "Media previews", "12 MB");
        assert_eq!(title, "Clean Media previews on This Mac?");
        assert_eq!(lines[0], "12 MB of ticked files are deleted.");
        assert_eq!(verb, "Clean");
    }

    #[test]
    fn stop_requires_explicit_empty_inventory_and_no_errors() {
        assert!(resources_stopped(
            &json!({"stopped":true,"remaining":[],"errors":[]})
        ));
        assert!(!resources_stopped(
            &json!({"stopped":true,"remaining":[{"id":"kernel:1"}],"errors":[]})
        ));
        assert!(!resources_stopped(
            &json!({"stopped":true,"remaining":[],"errors":["unconfirmed"]})
        ));
        assert!(!resources_stopped(&json!({"stopped":true})));
    }

    #[test]
    fn storage_cleanup_leftovers_or_unknown_results_are_not_success() {
        assert!(operation_succeeded(
            &json!({"success":true,"remaining":[],"errors":[]})
        ));
        assert!(!operation_succeeded(
            &json!({"success":true,"remaining":["daemon"],"errors":[]})
        ));
        assert!(!operation_succeeded(
            &json!({"success":true,"errors":["disconnected"]})
        ));
        assert!(!operation_succeeded(
            &json!({"success":true,"remaining":[],"errors":[],"results":[{"id":"daemon","removed":false}]})
        ));
        assert!(!operation_succeeded(&json!({})));
    }

    #[test]
    fn disconnected_local_cleanup_never_includes_backend_history_or_projects() {
        assert!(!local_categories_only(&Default::default()));
        assert!(local_categories_only(
            &["app_settings".to_string(), "media_previews".to_string()]
                .into_iter()
                .collect()
        ));
        assert!(!local_categories_only(
            &["app_settings".to_string(), "history".to_string()]
                .into_iter()
                .collect()
        ));
        assert!(!local_categories_only(
            &["projects".to_string()].into_iter().collect()
        ));
    }
}

/// Stop's and Clean's card: over the dimmed window, its words, Cancel then
/// the red verb, and Escape or the dimmed window is Cancel (Juanjose,
/// 2026-11-26).
#[cfg(test)]
mod card_tests {
    use std::time::Duration;

    use nsh_core::prelude::*;
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;

    use super::super::widgets;
    use super::question_card;

    #[component]
    fn Card() -> impl IntoElement {
        let open = signal(true);
        let said = signal(String::new());
        view()
            .w_full()
            .h_full()
            .child(dynamic(move || text(format!("said: {}", said.get()))))
            .child(dynamic(move || {
                open.get().then(|| {
                    widgets::dialog(
                        question_card(
                            "Stop background work on This Mac?".into(),
                            vec![
                                "2 kernels and 1 terminal stop, then the backend.".into(),
                                "Nothing is deleted.".into(),
                            ],
                            "Stop",
                            move || {
                                said.set("cancel".into());
                                open.set(false);
                            },
                            move || said.set("stop".into()),
                        ),
                        move || {
                            said.set("closed".into());
                            open.set(false);
                        },
                    )
                })
            }))
    }

    fn start() -> Headless {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<Card>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(900.0), px(600.0));
        let mut app = Headless::start(config).unwrap();
        app.wait_for_within("id:resources-confirm", Duration::from_secs(5))
            .unwrap();
        app
    }

    #[test]
    fn the_card_asks_and_escape_cancels() {
        let limit = Duration::from_secs(5);
        let mut app = start();
        for words in [
            "Stop background work on This Mac?",
            "2 kernels and 1 terminal stop, then the backend.",
            "Nothing is deleted.",
        ] {
            app.wait_for_within(&format!("id:resources-confirm >> text:{words}"), limit)
                .unwrap();
        }
        // Cancel first, then the red verb.
        let x = |app: &Headless, sel: &str| {
            app.screen().layout(sel).unwrap().unwrap().bounds.origin.x.0
        };
        assert!(x(&app, "id:resources-confirm-cancel") < x(&app, "id:resources-confirm-go"));
        // The verb asks for the action; Escape closes the card.
        app.press("id:resources-confirm-go").unwrap();
        app.wait_for_within("text:said: stop", limit).unwrap();
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:resources-confirm", limit).unwrap();
        app.wait_for_within("text:said: closed", limit).unwrap();
        drop(app);
        // Cancel closes it too.
        let mut app = start();
        app.press("id:resources-confirm-cancel").unwrap();
        app.wait_for_gone("id:resources-confirm", limit).unwrap();
        app.wait_for_within("text:said: cancel", limit).unwrap();
    }
}
