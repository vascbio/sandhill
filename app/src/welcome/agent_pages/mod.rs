//! Welcome's per-device AI settings and tools.

mod accounts;
mod connectors;
mod skills;
mod usage;

use nsh_core::prelude::*;
use std::rc::Rc;

use crate::{
    daemon::Daemon,
    icons::icon,
    look,
    welcome::{
        self, Link, Page, Welcome,
        widgets::{self, Kind, Size, wp},
    },
};

pub(super) use accounts::{Login, login_event};

#[derive(Clone)]
struct Device {
    w: Welcome,
    host: String,
    daemon: Rc<Daemon>,
    owner: Owner,
}

impl Device {
    fn task(&self, future: impl std::future::Future<Output = ()> + 'static) {
        self.owner.run(|| {
            spawn(future);
        });
    }

    fn targets(&self) -> Vec<(String, Rc<Daemon>)> {
        self.w
            .connected_daemons()
            .into_iter()
            .filter(|(host, _)| host != &self.host)
            .collect()
    }
}

type DeviceKey = (String, Option<(u64, Link)>);

pub(super) fn page(w: &Welcome, page: Page) -> AnyElement {
    let welcome = w.clone();
    let state = w.clone();
    let label = match page {
        Page::Accounts => (
            "Agents",
            "Choose which agents Sandhill offers, and the accounts they run on.",
        ),
        Page::Skills => ("Skills", "Skills the agents can use."),
        Page::Connectors => ("Connectors", "Connectors the agents can use."),
        Page::Usage => ("Usage", "What the agents in Sandhill’s conversations used."),
        _ => unreachable!("an agent page"),
    };
    view()
        .w_full()
        .gap(px(look::GAP_12))
        .child(widgets::page_head(label.0, label.1))
        .child(dynamic(move || device_picker(&welcome)))
        .child(each(
            move || {
                let host = state.selected_host.get();
                let machine = state.machine(&host);
                vec![(host, machine.map(|machine| (machine.attempt, machine.link)))]
            },
            |key: &DeviceKey| key.clone(),
            {
                let state = w.clone();
                move |key: ReadSignal<DeviceKey>, _| {
                    let (host, link) = key.get_untracked();
                    let Some(daemon) = state.daemon(&host) else {
                        let wb = state.clone();
                        return widgets::list_box()
                            .child(widgets::note(match link {
                                Some((_, Link::Connecting)) => "Connecting…".into(),
                                Some((_, Link::Failed(err))) => err,
                                _ => format!(
                                    "Connect to {} to use this page.",
                                    welcome::host_label(&host)
                                ),
                            }))
                            .child(button("Connect", move || wb.reconnect(&host)))
                            .into_element();
                    };
                    let device = Device {
                        w: state.clone(),
                        host,
                        daemon,
                        owner: Owner::current(),
                    };
                    match page {
                        Page::Accounts => accounts::page(device),
                        Page::Skills => skills::page(device),
                        Page::Connectors => connectors::page(device),
                        Page::Usage => usage::page(device),
                        _ => unreachable!(),
                    }
                }
            },
        ))
        .into_element()
}

fn device_picker(w: &Welcome) -> View {
    let mut picker = row().flex_wrap();
    let current = w.selected_host.get();
    for host in w.hosts() {
        let w = w.clone();
        let label = welcome::host_label(&host);
        let selected = current == host;
        picker = picker.child(
            look::tab_with_icon(
                &label,
                selected,
                Some(icon(welcome::device_icon(&host), look::ICON, wp().text).into_element()),
            )
            .cursor_pointer()
            .role(AccessibilityRole::Button)
            .label(label.clone())
            .test_id("agent-device")
            .on_press(move || {
                w.selected_host.set(host.clone());
                w.connect_machine(&host, true);
            }),
        );
    }
    picker
}

fn row() -> View {
    view().flex_row().items_center().gap(px(look::GAP_6))
}
fn card() -> View {
    widgets::list_box().p(px(look::GAP_12)).gap(px(look::GAP_8))
}
fn column() -> View {
    view().w_full().gap(px(look::GAP_8))
}
fn muted(what: impl Into<String>) -> Text {
    widgets::small(what, wp().muted)
}
fn error(what: impl Into<String>) -> Text {
    widgets::small(what, wp().err)
}
fn caption(what: impl Into<String>) -> Text {
    widgets::small(what, wp().text).style_with(|style| style.font_weight(FontWeight::SEMIBOLD))
}
fn button(label: &str, action: impl Fn() + 'static) -> View {
    widgets::button(label, None, Kind::Plain, Size::Row).on_press(action)
}
fn primary(label: &str, action: impl Fn() + 'static) -> View {
    widgets::button(label, None, Kind::Primary, Size::Card).on_press(action)
}
fn danger(label: &str, action: impl Fn() + 'static) -> View {
    widgets::button(label, None, Kind::Danger, Size::Row).on_press(action)
}

fn inline_confirm(
    label: String,
    verb: &str,
    cancel: impl Fn() + 'static,
    confirm: impl Fn() + 'static,
) -> View {
    confirm_row(label, verb, true, cancel, confirm)
}

/// A question asked in its row (the shared rules): what will happen,
/// Cancel, then the verb, red only when it removes or stops something.
fn confirm_row(
    label: String,
    verb: &str,
    destructive: bool,
    cancel: impl Fn() + 'static,
    confirm: impl Fn() + 'static,
) -> View {
    // Escape is Cancel (the shared rules).
    let cancel = std::rc::Rc::new(cancel);
    let escape = cancel.clone();
    look::on_escape(move || escape());
    row()
        .flex_wrap()
        .child(muted(label).flex_1())
        .child(button("Cancel", move || cancel()))
        .child(if destructive {
            danger(verb, confirm)
        } else {
            widgets::button(verb, None, Kind::Primary, Size::Row).on_press(confirm)
        })
}
