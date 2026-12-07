//! Variables, Help, Plots and the live Data Explorer for one project window.

pub mod cellmap;
pub(crate) mod checks;
pub mod data;
pub mod help;
pub mod plots;
pub mod variables;

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use nsh_base::{ButtonElement, button};
use nsh_core::element::input;
use nsh_core::prelude::*;
use sandhill_proto::{
    EVENT_RUN_FINISHED, EVENT_RUN_STARTED, EVENT_SESSION_ENDED, EVENT_VIEW, Event,
};

use crate::{layout::LeftTab, look, workbench::Workbench};

#[derive(Clone)]
pub struct Side {
    pub variables: variables::VariablesPane,
    pub data: data::Explorer,
    pub help: help::Help,
    pub plots: plots::Plots,
    pub editor_link: Signal<Option<(String, u32, u32)>>,
    runs: Rc<RefCell<HashMap<(String, String), bool>>>,
}

impl Default for Side {
    fn default() -> Self {
        Self {
            data: data::Explorer::new(),
            variables: Default::default(),
            help: Default::default(),
            plots: Default::default(),
            editor_link: signal(None),
            runs: Rc::default(),
        }
    }
}

impl Side {
    pub fn bind(&self, wb: &Workbench) {
        let w = wb.clone();
        effect(move || {
            w.project.get();
            w.side.plots.read_sizing(&w);
        });
        let workbench = wb.clone();
        let kernel = computed(move || workbench.bottom.console.kernel());
        let plots = wb.clone();
        effect(move || {
            let kernel = kernel.get();
            plots
                .side
                .plots
                .bind(&plots, kernel.as_ref().map(|(id, _)| id.as_str()));
        });
        let wb = wb.clone();
        effect(move || {
            let kernel = kernel.get();
            wb.side.variables.follow(kernel.as_ref().map(|(id, _)| id));
            wb.side.help.follow(kernel);
            if wb.layout.left_tab.get() == LeftTab::Variables {
                wb.side.variables.refresh(&wb);
            }
        });
    }

    pub fn reset(&self) {
        self.data.close_all();
        self.editor_link.set(None);
        self.runs.borrow_mut().clear();
        self.plots.reset();
    }

    pub fn event(&self, wb: &Workbench, event: &Event) {
        let key = || {
            event
                .run
                .as_ref()
                .map(|run| (event.session.clone(), run.clone()))
        };
        match event.msg_type.as_str() {
            EVENT_RUN_STARTED if event.content["quiet"].as_bool() != Some(true) => {
                if let Some(key) = key() {
                    self.runs.borrow_mut().entry(key).or_insert(false);
                }
            }
            "display_data" | "execute_result" | "update_display_data" => {
                if plots::contains_image(&event.content["data"])
                    && let Some(key) = key()
                    && let Some(has_plot) = self.runs.borrow_mut().get_mut(&key)
                {
                    *has_plot = true;
                }
            }
            EVENT_RUN_FINISHED => {
                // Only the start event carries `quiet`. Reading Variables
                // or Help emits its own run and must not trigger another read.
                let Some(key) = key() else { return };
                let had_plot = self.runs.borrow_mut().remove(&key);
                if let Some(had_plot) = had_plot {
                    self.variables.finished(wb, &event.session);
                    self.data.finished(wb, &event.session);
                    if had_plot {
                        self.plots
                            .finished(wb, &event.session, event.run.as_deref());
                    }
                }
            }
            EVENT_VIEW => {
                let title = event.content["title"].as_str().unwrap_or_default();
                let language = wb
                    .bottom
                    .console
                    .language_of(&event.session)
                    .unwrap_or_default();
                data::open_from_code(wb, &event.session, &language, title);
            }
            EVENT_SESSION_ENDED => {
                self.runs
                    .borrow_mut()
                    .retain(|(id, _), _| *id != event.session);
                self.data.ended(&event.session);
            }
            _ => {}
        }
    }
}

pub(crate) fn note(message: impl Into<String>, color: AdaptiveColor) -> Text {
    text(message.into())
        .text_color(color)
        .text_size(move || px(look::small()))
}

pub(crate) fn field() -> Input {
    let p = look::palette();
    input()
        .text_size(move || px(look::small()))
        .h(move || px(look::control_card()))
        .px(px(look::GAP_6))
        .border_1()
        .border_color(p.line)
        .rounded(px(look::CONTROL_RADIUS))
}

pub(crate) fn action(label: impl Into<String>) -> ButtonElement {
    // nsh's button lays nothing out itself: without these its label sits
    // at the top, a few points above the row's other words.
    button()
        .flex_row()
        .items_center()
        .h(move || px(look::control_card()))
        .px(px(look::GAP_8))
        .rounded(px(look::CONTROL_RADIUS))
        .text_size(move || px(look::small()))
        .hover(|s| s.bg(look::palette().ink(look::BUTTON_HOVER)))
        .child(text(label.into()))
}

pub(crate) fn icon_action(icon: &str, label: &str) -> View {
    look::icon_button(icon, false, || false)
        .label(label.to_string())
        .tooltip(look::tip(label))
}

pub(crate) fn tool_row() -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .px(px(look::PANE_PAD_X))
        .py(px(look::GAP_4))
        .flex_none()
}
