//! Devices: connecting, the Connect to Server dialog, renaming, the device
//! menu and Remove from List (`app/src/welcome/start_screen/devices.rs`).
//! The links themselves are the app's list of devices' (`crate::devices`);
//! Welcome's presses reach it from here, its problems shown on the page.

use nsh_core::prelude::*;

use crate::welcome::widgets::Tip as _;
use sandhill_link::Target;

use super::widgets::{self, Kind, Size, wp};
use super::{Dialog, Link, Page, Welcome, device_icon, host_label, prefs};
use crate::daemon::Daemon;
use crate::icons::icon;
use crate::look;

impl Welcome {
    /// A device tab's press ([`device_tabs`]): `host` becomes the device
    /// chosen in Welcome, shown by every page about one device, and is
    /// connected unless it is. Not a server Sandhill was uninstalled from,
    /// nor one under maintenance: connecting would install Sandhill there
    /// again, which only the page's own Connect does. R and Python can't
    /// leave a device while something runs there.
    pub fn choose_device(&self, host: &str) {
        if self.page.get_untracked() == Page::Ready && !self.ready.show_host(host) {
            return;
        }
        self.selected_host.set(host.to_string());
        self.connect_machine(host, false);
        self.clear_problem();
    }

    /// Connects the list to `host` unless it is connected or connecting
    /// ([`crate::devices::Devices::connect`]); a problem shows on this page.
    pub fn connect_machine(&self, host: &str, explicit: bool) {
        self.devices.connect(host, explicit, Some(self.reporter()));
    }

    /// Connect, Reconnect or Try Again.
    pub fn reconnect(&self, host: &str) {
        self.devices.reconnect(host, Some(self.reporter()));
    }

    // ---- Connect to Server -------------------------------------------

    pub fn ask_server(&self) {
        batch(|| {
            self.menu.set(None);
            self.server_text.set(String::new());
            self.server_problem.set(None);
            self.connecting_server.set(None);
            self.dialog.set(Some(Dialog::Server));
        });
    }

    pub fn close_dialog(&self) {
        self.inner
            .server_attempt
            .set(self.inner.server_attempt.get() + 1);
        batch(|| {
            self.dialog.set(None);
            self.connecting_server.set(None);
            self.server_problem.set(None);
        });
    }

    /// Connects to a new server, and keeps it in the list once it answers.
    pub fn add_server(&self, host: String) {
        let host = host.trim().to_string();
        if host.is_empty()
            || self.connecting_server.get_untracked().is_some()
            || self.dialog.get_untracked() != Some(Dialog::Server)
        {
            return;
        }
        let target = match Target::parse(&host) {
            Ok(Target::Local) => {
                self.server_problem
                    .set(Some("\"local\" is this Mac".into()));
                return;
            }
            Ok(target) => target,
            Err(err) => {
                self.server_problem.set(Some(err.to_string()));
                return;
            }
        };
        if !self.resources.allow(&host) {
            self.server_problem.set(Some(
                "Sandhill cannot connect to this server right now.".into(),
            ));
            return;
        }
        self.server_problem.set(None);
        self.connecting_server.set(Some(host.clone()));
        let attempt = self.inner.server_attempt.get() + 1;
        self.inner.server_attempt.set(attempt);
        let report = self.reporter();
        let connect = Daemon::connect(target);
        let w = self.clone();
        // The dialog's Connect is drawn again as it turns to Connecting….
        self.task(async move {
            let result = connect.await;
            if w.dialog.get_untracked() != Some(Dialog::Server)
                || w.inner.server_attempt.get() != attempt
            {
                return;
            }
            w.connecting_server.set(None);
            match result {
                Ok((daemon, events)) => {
                    match w.devices.add_server(&host, daemon, events, Some(report)) {
                        Ok(()) => {
                            w.selected_host.set(host.clone());
                            w.close_dialog();
                            // From the main window: the server comes to the
                            // front, on its Start page (stage 3 of
                            // `docs/design/welcome-to-main-window-plan.md`).
                            if w.is_start()
                                && let Some(shell) = crate::shell::Shell::current_shell()
                            {
                                shell.show_device(&host);
                            }
                        }
                        Err(err) => w.server_problem.set(Some(err)),
                    }
                }
                Err(err) => w.server_problem.set(Some(format!("{err:#}"))),
            }
        });
    }

    /// Remove from List: forgets the server here; nothing on it changes.
    pub fn remove_server(&self, host: &str) {
        match self.devices.remove_server(host) {
            Ok(()) => {
                if self.selected_host.get_untracked() == host {
                    self.selected_host.set(sandhill_link::LOCAL.into());
                }
            }
            Err(err) => self.problem.set(Some(err)),
        }
    }

    // ---- Renaming ------------------------------------------------------

    /// Opens the rename dialog for a device, with its name now.
    pub fn ask_rename(&self, host: String) {
        batch(|| {
            self.menu.set(None);
            self.rename_text
                .set(prefs::device_name(&host).unwrap_or_default());
            self.dialog.set(Some(Dialog::Rename(host)));
        });
    }

    pub fn save_rename(&self) {
        let Some(Dialog::Rename(host)) = self.dialog.get_untracked() else {
            return;
        };
        prefs::save_device_name(&host, &self.rename_text.get_untracked());
        self.close_dialog();
        self.bump();
    }
}

/// Connect, Disconnect or Connecting…, as a device's page and the Agents
/// page show it.
/// The device tabs of every Welcome page about one device: Agents and its
/// tabs, R and Python, and Sandhill's Files (Juanjose, 2026-11-27, the
/// device rule). This Mac, then each saved server, the device chosen in
/// Welcome picked; choosing one chooses it for all of them. While `held`
/// (R and Python while something runs on its device), the others are faded
/// and take no presses.
pub fn device_tabs(w: &Welcome, held: bool) -> View {
    let p = wp();
    let current = w.selected_host.get();
    let mut tabs = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_6))
        .test_id("device-tabs");
    for host in w.hosts() {
        let label = host_label(&host);
        let picked = current == host;
        let mut tab = look::tab_with_icon(
            &label,
            picked,
            Some(icon(device_icon(&host), look::icon, p.text).into_element()),
        )
        .role(AccessibilityRole::Button)
        .label(label)
        .accessibility_state(AccessibilityState {
            selected: picked,
            ..Default::default()
        })
        .test_id(&format!("device-tab-{host}"));
        if held && !picked {
            tab = tab.opacity(0.5).disabled(true);
        } else {
            let w = w.clone();
            tab = tab
                .cursor_pointer()
                .on_press(move || w.choose_device(&host));
        }
        tabs = tabs.child(tab);
    }
    tabs
}

pub fn connection_button(w: &Welcome, host: &str, connect_label: &str) -> View {
    let link = w.machine(host).map(|m| m.link);
    let connected = link == Some(Link::Ready);
    let connecting = link == Some(Link::Connecting);
    let project_open = connected && {
        let _ = w.open.get();
        w.host_has_project(host)
    };
    let label = if connected {
        "Disconnect"
    } else if connecting {
        "Connecting…"
    } else {
        connect_label
    };
    let mut b = widgets::enabled(
        widgets::button(label, None, Kind::Plain, Size::Card),
        !(connecting || project_open),
    )
    .test_id("host-connection");
    if project_open {
        b = b.tip("Close projects on this server before disconnecting Welcome.");
    }
    let (w, host) = (w.clone(), host.to_string());
    b.on_press(move || {
        w.menu.set(None);
        if connected {
            w.disconnect(&host);
        } else {
            w.reconnect(&host);
        }
    })
}

/// A device's right-click menu: Rename…, then for a server Connect or
/// Disconnect and Remove from List.
pub fn device_menu(w: &Welcome, host: String, at: Point<Points>) -> AnyElement {
    let link = w.machine(&host).map(|m| m.link);
    let connected = link == Some(Link::Ready);
    let connecting = link == Some(Link::Connecting);
    let blocked = connected && w.host_has_project(&host);
    let local = host == sandhill_link::LOCAL;
    let rename = (w.clone(), host.clone());
    let mut items = vec![widgets::menu_item(
        "edit.rename",
        "Rename…",
        true,
        move || rename.0.ask_rename(rename.1.clone()),
    )];
    if !local {
        let connect = (w.clone(), host.clone());
        let remove = (w.clone(), host.clone());
        items.push(widgets::menu_separator());
        items.push(
            widgets::menu_item(
                if connected { "close" } else { "device.server" },
                if connected { "Disconnect" } else { "Connect" },
                !(blocked || connecting),
                move || {
                    connect.0.menu.set(None);
                    if connected {
                        connect.0.disconnect(&connect.1);
                    } else {
                        connect.0.reconnect(&connect.1);
                    }
                },
            )
            .tip(if blocked {
                "Close projects on this server before disconnecting Welcome."
            } else if connecting {
                "Connecting…"
            } else if connected {
                "Disconnect Welcome only. Server work keeps running."
            } else {
                "Connect to this server"
            }),
        );
        items.push(widgets::menu_separator());
        items.push(widgets::menu_item(
            "delete",
            "Remove from List",
            true,
            move || {
                remove.0.menu.set(None);
                remove.0.remove_server(&remove.1);
            },
        ));
    }
    let close = w.clone();
    widgets::popup_menu(at, items, move || close.menu.set(None))
}

/// Connect to Server: an ssh name, what Sandhill does with it, and the
/// problem when it fails.
pub fn server_dialog(w: &Welcome) -> AnyElement {
    let p = wp();
    let (submit, connect_w, cancel_w, close_w) = (w.clone(), w.clone(), w.clone(), w.clone());
    let connecting = w.connecting_server;
    let problem = w.server_problem;
    let typed = w.server_text;
    let card = view()
        .child(widgets::dialog_title("Connect to Server"))
        .child(
            widgets::on_escape(
                widgets::field(w.server_text, "lab, or you@server.example.org"),
                {
                    let w = w.clone();
                    move || w.close_dialog()
                },
            )
                .auto_focus(true)
                .test_id("server-field")
                .readonly(move || connecting.get().is_some())
                .on_submit(move |t: &str| submit.add_server(t.to_string())),
        )
        .child(text("Sandhill connects with ssh, using your ~/.ssh/config and keys, so a name from there works. The first time, it installs sandhilld in ~/.local/bin on the server.").text_color(p.muted))
        .child(dynamic(move || {
            problem
                .get()
                .map(|error| text(error).text_color(p.err).test_id("server-problem"))
        }))
        .child(dynamic(move || {
            let (cancel_w, connect_w) = (cancel_w.clone(), connect_w.clone());
            let busy = connecting.get().is_some();
            let empty = typed.with(|t| t.trim().is_empty());
            widgets::dialog_buttons(vec![
                widgets::button("Cancel", None, Kind::Plain, Size::Card)
                    .on_press(move || cancel_w.close_dialog()),
                widgets::enabled(
                    widgets::button(
                        if busy { "Connecting…" } else { "Connect" },
                        None,
                        Kind::Primary,
                        Size::Card,
                    ),
                    !(empty || busy),
                )
                .test_id("server-connect")
                .on_press(move || connect_w.add_server(connect_w.server_text.get_untracked())),
            ])
        }));
    widgets::dialog(card, move || close_w.close_dialog())
}

/// Renaming a device: the name shows only in Sandhill on this Mac.
pub fn rename_dialog(w: &Welcome, host: String) -> AnyElement {
    let p = wp();
    let (submit, save, cancel, close) = (w.clone(), w.clone(), w.clone(), w.clone());
    let detail = if host == sandhill_link::LOCAL {
        "The name shows only in Sandhill on this Mac. Leave it empty for the default.".to_string()
    } else {
        format!(
            "The name shows only in Sandhill on this Mac; Sandhill still connects to {host}. Leave it empty for the default."
        )
    };
    let placeholder = if host == sandhill_link::LOCAL {
        "This Mac".to_string()
    } else {
        host.clone()
    };
    let card = view()
        .child(widgets::dialog_title(format!(
            "Rename {}",
            host_label(&host)
        )))
        .child(
            widgets::on_escape(widgets::field(w.rename_text, &placeholder), {
                let w = w.clone();
                move || w.close_dialog()
            })
            .auto_focus(true)
            .test_id("rename-field")
            .on_submit(move |_: &str| submit.save_rename()),
        )
        .child(text(detail).text_color(p.muted))
        .child(widgets::dialog_buttons(vec![
            widgets::button("Cancel", None, Kind::Plain, Size::Card)
                .on_press(move || cancel.close_dialog()),
            widgets::button("Rename", None, Kind::Primary, Size::Card)
                .test_id("rename-save")
                .on_press(move || save.save_rename()),
        ]));
    widgets::dialog(card, move || close.close_dialog())
}

/// Open Folder on a device that is still connecting: Connecting…, or why
/// it failed.
pub fn pending_folder_dialog(w: &Welcome, host: String) -> AnyElement {
    let p = wp();
    let machines = w.machines;
    let state_host = host.clone();
    let (cancel, close) = (w.clone(), w.clone());
    let card = view()
        .child(widgets::dialog_title(format!(
            "Open Folder on {}",
            host_label(&host)
        )))
        .child(dynamic(move || {
            let error = machines.with(|m| match m.get(&state_host).map(|m| &m.link) {
                Some(Link::Failed(error)) => Some(error.clone()),
                _ => None,
            });
            let color = if error.is_some() { p.err } else { p.muted };
            text(error.unwrap_or_else(|| "Connecting…".into())).text_color(color)
        }))
        .child(widgets::dialog_buttons(vec![
            widgets::button("Cancel", None, Kind::Plain, Size::Card)
                .on_press(move || cancel.close_dialog()),
        ]));
    widgets::dialog(card, move || close.close_dialog())
}
