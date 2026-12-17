//! Welcome's per-device AI settings and tools.

mod accounts;
mod claude_steps;
mod connectors;
mod sign_in;
mod skills;
mod usage;

use nsh_core::prelude::*;
use std::rc::Rc;

use crate::{
    daemon::Daemon,
    look,
    welcome::{
        self, Link, Page, Welcome,
        widgets::{self, Kind, Size, wp},
    },
};

pub(crate) use accounts::{RowQuestion, check};
pub(crate) use sign_in::{Login, login_event};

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

/// Settings → Agents' tabs, in order, with the line under the title for each
/// (Juanjose, 2026-11-27: Skills, Connectors and Usage were rows of their own).
const TABS: [(Page, &str, &str); 4] = [
    (
        Page::Accounts,
        "Agents",
        "Choose which agents Sandhill offers, and the accounts they run on.",
    ),
    (Page::Skills, "Skills", "Skills the agents can use."),
    (
        Page::Connectors,
        "Connectors",
        "Connectors the agents can use.",
    ),
    (
        Page::Usage,
        "Usage",
        "What the agents in Sandhill’s conversations used.",
    ),
];

/// Settings → Agents on one of its tabs: the four tabs at the left, the
/// device tabs at the right, and below them each tab's page as it was.
pub(super) fn page(w: &Welcome, page: Page) -> AnyElement {
    let welcome = w.clone();
    let state = w.clone();
    let (_, _, detail) = TABS
        .iter()
        .find(|(tab, _, _)| *tab == page)
        .expect("an agent page");
    view()
        .w_full()
        .gap(px(look::GAP_12))
        .child(widgets::page_head("Agents", *detail))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .w_full()
                .gap(px(look::GAP_12))
                .child(tabs(w, page))
                .child(view().flex_1())
                .child(dynamic(move || {
                    super::devices::device_tabs(&welcome, false)
                })),
        )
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

/// Agents · Skills · Connectors · Usage, in a tab track, the open one
/// raised (`widgets::choice_tabs`' look).
fn tabs(w: &Welcome, open: Page) -> View {
    let mut track = look::capsule(look::tab_track()).gap(px(1.0));
    for (page, label, _) in TABS {
        let w = w.clone();
        let picked = page == open;
        track = track.child(
            look::tab(label, picked)
                .role(AccessibilityRole::Button)
                .label(label)
                .accessibility_state(AccessibilityState {
                    selected: picked,
                    ..Default::default()
                })
                .test_id(&format!("agents-tab-{}", label.to_lowercase()))
                .on_press(move || w.show_page(page)),
        );
    }
    track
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
