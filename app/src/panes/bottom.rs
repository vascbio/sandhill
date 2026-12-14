//! The Console, Terminal and Jobs under the document area.

pub(crate) mod checks;
pub mod console;
pub mod jobs;
mod terminal_links;
pub mod terminals;

use nsh_core::prelude::*;
use sandhill_proto::{Call, Event, TerminalEvent};
use serde_json::Value;

use crate::{look, workbench::Workbench};

use crate::layout::ConsoleTab as Tab;
use crate::layout::Panel;

#[derive(Clone)]
pub struct Bottom {
    pub tab: Signal<Tab>,
    pub console: console::Console,
    pub terminals: terminals::Terminals,
    pub jobs: jobs::Jobs,
    epoch: Signal<u64>,
    owner: Owner,
}

impl Bottom {
    pub fn new(tab: Signal<Tab>) -> Self {
        Self {
            tab,
            console: console::Console::new(),
            terminals: terminals::Terminals::new(),
            jobs: jobs::Jobs::new(),
            epoch: signal(0),
            owner: Owner::current(),
        }
    }

    pub fn bind(&self, wb: &Workbench) {
        let wb = wb.clone();
        effect(move || {
            wb.bottom.tab.get();
            wb.bottom.opened(&wb);
        });
    }

    pub fn epoch(&self) -> u64 {
        self.epoch.get_untracked()
    }

    pub fn reset(&self, wb: &Workbench) {
        self.epoch.update(|n| *n += 1);
        self.console.reset(wb);
        self.terminals.reset(wb);
        self.jobs.reset(wb);
    }

    pub fn opened(&self, wb: &Workbench) {
        match self.tab.get_untracked() {
            Tab::Console => self.console.refresh_sessions(wb),
            Tab::Terminal => {
                self.terminals.open(wb);
                let terminals = self.terminals.clone();
                request_animation_frame(move |_| {
                    if let Some(api) = terminals.active_api() {
                        api.focus();
                    }
                });
            }
            Tab::Jobs => self.jobs.open(wb),
        }
    }

    pub fn choose(&self, wb: &Workbench, tab: Tab) {
        self.tab.set(tab);
        wb.layout.reveal(Panel::Console);
        self.opened(wb);
    }

    pub fn terminal_event(&self, wb: &Workbench, event: TerminalEvent) {
        self.terminals.event(wb, &event);
        self.jobs.event(wb, &event);
    }

    pub fn session_event(&self, wb: &Workbench, event: &Event) {
        self.console.event(wb, event);
        crate::panes::packages::session_event(wb, event);
    }
}

pub(super) fn pane(wb: &Workbench, tab: Tab) -> View {
    match tab {
        Tab::Console => console::pane(wb),
        Tab::Terminal => terminals::pane(wb),
        Tab::Jobs => jobs::pane(wb),
    }
}

pub fn console_tools(wb: &Workbench) -> View {
    console::tools(wb)
}

/// What the Terminal puts in the panel's bar: "+" and, from two terminals
/// on, their tabs (`terminals::tools`).
pub fn terminal_tools(wb: &Workbench) -> View {
    terminals::tools(wb)
}

fn icon_button(name: &str, label: &'static str) -> View {
    look::icon_button(name, false, || false)
        .tooltip(look::tip(label))
        .label(label)
}

fn note(message: impl Into<String>, color: AdaptiveColor) -> Text {
    text(message.into())
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .text_size(move || px(look::small()))
        .text_color(color)
}

fn require_trust(wb: &Workbench, action: &str) -> bool {
    if wb.project_path().is_none() {
        return false;
    }
    if wb.trusted() {
        return true;
    }
    wb.notice
        .notice(format!("Restricted Mode: trust this folder to {action}."));
    wb.asking_trust.set(true);
    false
}

fn unsubscribe_terminal(wb: &Workbench, id: String) {
    if let Some(daemon) = wb.daemon() {
        let reply = daemon.call_in_order::<Value>(Call::UnsubscribeTerminal { terminal: id });
        spawn(async move {
            let _ = reply.await;
        });
    }
}

fn in_window(owner: Owner, task: impl std::future::Future<Output = ()> + 'static) {
    owner.run(|| {
        spawn(task);
    });
}
