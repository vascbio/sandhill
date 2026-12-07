//! Plot history and Console forwarding: the Plots pane's list. Its plots
//! open in the plot window (`crate::plot_window`).

mod fit;
mod ui;

use nsh_core::prelude::*;
use sandhill_proto::{Call, SessionPlots};
use serde_json::{Value, json};

use crate::{
    layout::RightTab,
    notebook,
    plot_window::{Item, LIMIT, fetch, items},
    settings,
    workbench::Workbench,
};

pub(super) use crate::plot_window::contains_image;

#[derive(Clone)]
pub struct Plots {
    items: Signal<Vec<Item>>,
    selected: Signal<Option<String>>,
    cleared: Signal<Option<i64>>,
    auto: Signal<bool>,
    epoch: Signal<u64>,
    confirm_clear: Signal<bool>,
    fit: fit::Fit,
}

impl Default for Plots {
    fn default() -> Self {
        Self {
            items: signal(Default::default()),
            selected: signal(Default::default()),
            cleared: signal(Default::default()),
            auto: signal(Default::default()),
            epoch: signal(Default::default()),
            confirm_clear: signal(Default::default()),
            fit: Default::default(),
        }
    }
}

#[derive(Clone)]
enum Read {
    History,
    Finished(String),
    Send {
        run: Option<String>,
        key: Option<String>,
    },
}

impl Plots {
    pub fn read_sizing(&self, wb: &Workbench) {
        self.fit.sizing.set(fit::Sizing::read(wb));
    }

    pub fn bind(&self, wb: &Workbench, session: Option<&str>) {
        self.auto.set(
            settings::side_preference("consolePlots")[&wb.host]
                .as_bool()
                .unwrap_or(false),
        );
        if let Some(session) = session {
            self.read(wb, session, Read::History);
        }
    }

    pub fn reset(&self) {
        self.epoch.update(|n| *n += 1);
        self.items.set(Vec::new());
        self.selected.set(None);
        self.cleared.set(None);
        self.fit.reset();
        self.confirm_clear.set(false);
    }

    pub fn finished(&self, wb: &Workbench, session: &str, run: Option<&str>) {
        if let Some(run) = run {
            self.read(wb, session, Read::Finished(run.into()));
        }
    }

    pub fn send(&self, wb: &Workbench, session: &str, run: Option<String>, key: Option<String>) {
        self.read(wb, session, Read::Send { run, key });
    }

    /// The first plot of the list that `pick` takes.
    pub(crate) fn find(&self, pick: impl Fn(&Item) -> bool) -> Option<Item> {
        self.items
            .with_untracked(|items| items.iter().find(|item| pick(item)).cloned())
    }

    /// The newest plot of the list that `pick` takes.
    pub(crate) fn find_newest(&self, pick: impl Fn(&Item) -> bool) -> Option<Item> {
        self.items
            .with_untracked(|items| items.iter().rev().find(|item| pick(item)).cloned())
    }

    /// The plot `change` places from the one keyed `key` in the list.
    pub(crate) fn neighbour(&self, key: &str, change: isize) -> Option<Item> {
        self.items.with_untracked(|items| {
            let i = items.iter().position(|i| i.key() == key)?;
            items.get(i.checked_add_signed(change)?).cloned()
        })
    }

    fn read(&self, wb: &Workbench, session: &str, purpose: Read) {
        let Some(daemon) = wb.daemon() else { return };
        let reply = daemon.call::<SessionPlots>(Call::SessionPlots {
            session: session.into(),
            limit: Some(LIMIT),
        });
        let state = self.clone();
        let wb = wb.clone();
        let epoch = state.epoch.get_untracked();
        wb.clone().task(async move {
            let answer = reply.await;
            if state.epoch.get_untracked() != epoch {
                return;
            }
            let response = match answer {
                Ok(response) => response,
                Err(e) => {
                    if matches!(purpose, Read::Send { .. }) {
                        wb.notice
                            .problem(format!("Could not read the plots: {e:#}"));
                    }
                    return;
                }
            };
            let auto = state.auto.get_untracked();
            let notebook = settings::side_preference("notebookPlots")
                .as_bool()
                .unwrap_or(false);
            let old = settings::side_preference("sentConsolePlots");
            let mut found = Vec::new();
            for item in items(response) {
                let was_sent = old.as_array().is_some_and(|all| {
                    all.iter().any(|known| {
                        known[0] == wb.host
                            && known[1] == item.session
                            && known[2] == item.preference_key()
                    })
                });
                let normal = if item.notebook() {
                    notebook
                } else {
                    item.plot.cell.is_some() || auto || was_sent
                };
                let keep = match &purpose {
                    Read::History => normal,
                    Read::Finished(run) => normal && &item.plot.run == run,
                    Read::Send { run, key } => {
                        !item.notebook()
                            && run.as_ref().is_none_or(|id| id == &item.plot.run)
                            && key
                                .as_ref()
                                .is_none_or(|key| key == &notebook::image_key(&item.image))
                    }
                };
                if keep {
                    found.push(item);
                }
            }
            let manual = matches!(purpose, Read::Send { .. });
            if let Some(cleared) = state.cleared.get_untracked().filter(|_| !manual) {
                found.retain(|item| item.plot.ts_ms > cleared);
            }
            if found.is_empty() {
                return;
            }
            if manual || auto {
                state.remember(&wb.host, &found);
            }
            fetch(&wb, &found);
            let selected = found.last().map(Item::key);
            state.items.update(|items| {
                for item in found {
                    let key = item.key();
                    if let Some(old) = items.iter_mut().find(|old| old.key() == key) {
                        *old = item;
                    } else {
                        items.push(item);
                    }
                }
                items.sort_by_key(|item| (item.plot.ts_ms, item.plot.seq));
                items.drain(..items.len().saturating_sub(LIMIT as usize));
            });
            if manual || matches!(purpose, Read::Finished(_)) {
                state.selected.set(selected);
                wb.layout.pick(RightTab::Plots);
            }
        });
    }

    fn remember(&self, host: &str, plots: &[Item]) {
        let mut seen = settings::side_preference("sentConsolePlots")
            .as_array()
            .cloned()
            .unwrap_or_default();
        for item in plots.iter().filter(|item| !item.notebook()) {
            let key = json!([host, item.session, item.preference_key()]);
            if !seen.contains(&key) {
                seen.push(key);
            }
        }
        seen.drain(..seen.len().saturating_sub(3_000));
        settings::save_side_preference("sentConsolePlots", json!(seen));
    }

    pub fn toggle_auto(&self, wb: &Workbench) {
        self.auto.update(|auto| *auto = !*auto);
        let mut all = settings::side_preference("consolePlots")
            .as_object()
            .cloned()
            .unwrap_or_default();
        all.insert(wb.host.clone(), self.auto.get_untracked().into());
        settings::save_side_preference("consolePlots", Value::Object(all));
    }

    pub fn auto(&self) -> bool {
        self.auto.get()
    }

    pub(crate) fn check_open(&self, wb: &Workbench) -> Option<()> {
        let item = self.current(false)?;
        wb.plot_window.open(wb, &item);
        Some(())
    }

    /// Picks the plot before or after the one picked in the list.
    pub(crate) fn check_step(&self, next: bool) {
        let Some(current) = self.current(false) else {
            return;
        };
        if let Some(next) = self.neighbour(&current.key(), if next { 1 } else { -1 }) {
            self.selected.set(Some(next.key()));
        }
    }

    /// The size menu's As drawn or Fit to pane, as picking it does.
    pub(crate) fn check_sizing(&self, wb: &Workbench, value: &str) -> Result<(), String> {
        let sizing = match value {
            "drawn" => fit::Sizing::Drawn,
            "fit" => fit::Sizing::Fit,
            _ => return Err("Expected drawn or fit.".into()),
        };
        self.fit.set(wb, sizing);
        Ok(())
    }

    /// The size menu, at the pointer, or at `X Y` points in the window
    /// (where its button is), so the pointer can stay where it is.
    pub(crate) fn check_size_menu(&self, wb: &Workbench, value: &str) -> Result<(), String> {
        let at = match value.split_whitespace().collect::<Vec<_>>()[..] {
            [] => None,
            [x, y] => Some(nsh_core::geometry::point(
                nsh_core::geometry::px(x.parse::<f32>().map_err(|_| "Expected X Y.")?),
                nsh_core::geometry::px(y.parse::<f32>().map_err(|_| "Expected X Y.")?),
            )),
            _ => return Err("Expected X Y.".into()),
        };
        ui::size_menu(wb, at);
        Ok(())
    }

    /// The size picked, how many redraws the newest plot was asked for,
    /// and whether it shows one or the picture as drawn.
    pub(crate) fn check_state(&self) -> String {
        let newest = self.current(false).map(|item| item.key());
        let redrawn = self.fit.displayed.with_untracked(|shown| {
            shown
                .as_ref()
                .is_some_and(|(key, _)| Some(key) == newest.as_ref())
        });
        let (w, h) = self.fit.room.get_untracked();
        format!(
            "sizing {}; redraws asked {}; newest shows {}; room {w}×{h}",
            self.fit.sizing.get_untracked().label(),
            self.fit.redraws.get_untracked(),
            if redrawn { "a redraw" } else { "as drawn" },
        )
    }

    fn current(&self, tracked: bool) -> Option<Item> {
        let picked = if tracked {
            self.selected.get()
        } else {
            self.selected.get_untracked()
        };
        let row = |items: &[Item]| {
            picked
                .as_ref()
                .and_then(|key| items.iter().find(|it| it.key() == *key))
                .or_else(|| items.last())
                .cloned()
        };
        if tracked {
            self.items.with(|items| row(items))
        } else {
            self.items.with_untracked(|items| row(items))
        }
    }
}

pub use ui::{pane, tools};
