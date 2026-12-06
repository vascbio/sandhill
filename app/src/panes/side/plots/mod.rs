//! Plot history, Console forwarding, and the zoom and save card.

mod fit;
mod save;
mod ui;

use nsh_core::prelude::*;
use sandhill_daemon::outputs::ImageDisplaySize;
use sandhill_proto::{Blob, Call, Plot, SessionPlots};
use serde_json::{Value, json};

use crate::{layout::RightTab, notebook, settings, workbench::Workbench};

const LIMIT: u32 = 100;
const MIMES: [&str; 4] = ["image/png", "image/svg+xml", "image/jpeg", "image/gif"];

pub(super) fn contains_image(data: &Value) -> bool {
    MIMES.iter().any(|mime| data.get(mime).is_some())
}

#[derive(Debug, Clone, PartialEq)]
struct Item {
    session: String,
    plot: Plot,
    mime: String,
    image: Value,
    index: u32,
}

impl Item {
    fn display_size(&self) -> ImageDisplaySize {
        ImageDisplaySize::from_metadata(&self.plot.metadata, &self.mime)
    }

    fn key(&self) -> String {
        format!("{}:{}", self.plot.run, notebook::image_key(&self.image))
    }

    fn preference_key(&self) -> String {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let key = if let Some(hash) = self.image[sandhill_proto::BLOB_KEY].as_str() {
            hash.to_string()
        } else {
            let mut hash = DefaultHasher::new();
            self.image.to_string().hash(&mut hash);
            format!("inline-{:x}", hash.finish())
        };
        format!("{}:{key}", self.plot.run)
    }

    fn filename(&self) -> String {
        // A saved figure is named after its file (its `run` holds the path).
        let saved = self.session.is_empty().then(|| {
            std::path::Path::new(&self.plot.run)
                .file_stem()
                .and_then(|s| s.to_str())
        });
        let file = saved
            .flatten()
            .or_else(|| {
                self.plot
                    .cell
                    .as_ref()
                    .and_then(|c| std::path::Path::new(&c.file).file_stem())
                    .and_then(|s| s.to_str())
            })
            .unwrap_or("plot");
        let name = if self.index == 0 {
            file.to_string()
        } else {
            format!("{file}-{}", self.index + 1)
        };
        let mut name: String = name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        // A plot made with the agent's own code says so in its default
        // export name too (docs/decisions/agents.md, Juanjose, 2026-11-19).
        if self.plot.by.as_deref() == Some(sandhill_proto::QUICK_AI_CODE) {
            name.push_str("-made-by-AI-code");
        }
        name
    }

    fn origin(&self) -> String {
        if self.session.is_empty() {
            return self
                .plot
                .run
                .rsplit('/')
                .next()
                .unwrap_or("Figure")
                .to_string();
        }
        self.plot
            .cell
            .as_ref()
            .map(|c| c.file.rsplit('/').next().unwrap_or(&c.file).to_string())
            .or_else(|| self.plot.by.clone())
            .unwrap_or_else(|| "Console".into())
    }

    fn notebook(&self) -> bool {
        self.plot.cell.as_ref().is_some_and(|c| {
            let file = c.file.to_lowercase();
            [".ipynb", ".qmd", ".rmd"]
                .iter()
                .any(|ext| file.ends_with(ext))
        })
    }

    fn original_format(&self) -> &'static str {
        match self.mime.as_str() {
            "image/svg+xml" => "svg",
            "image/jpeg" => "jpg",
            "image/gif" => "gif",
            _ => "png",
        }
    }
}

#[derive(Clone)]
pub struct Plots {
    items: Signal<Vec<Item>>,
    selected: Signal<Option<String>>,
    cleared: Signal<Option<i64>>,
    auto: Signal<bool>,
    epoch: Signal<u64>,
    zoomed: Signal<Option<String>>,
    confirm_clear: Signal<bool>,
    zoom_save: save::Save,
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
            zoomed: signal(Default::default()),
            confirm_clear: signal(Default::default()),
            zoom_save: Default::default(),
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
    Zoom {
        run: String,
        /// The run's image, else its last.
        key: Option<String>,
        /// The other sessions to look in when this one hasn't it.
        rest: Vec<String>,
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
        self.zoomed.set(None);
        self.zoom_save.close();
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

    pub fn zoom_output(&self, wb: &Workbench, session: &str, run: String, key: String) {
        if let Some(item) = self.items.with_untracked(|items| {
            items
                .iter()
                .find(|item| item.plot.run == run && notebook::image_key(&item.image) == key)
                .cloned()
        }) {
            self.open(wb, &item);
        } else {
            self.read(
                wb,
                session,
                Read::Zoom {
                    run,
                    key: Some(key),
                    rest: Vec::new(),
                },
            );
        }
    }

    /// Opens a plot an agent's run made, by its run, in the zoom card:
    /// from Plots if it is there, else from the Console's kernel.
    pub fn open_run(&self, wb: &Workbench, run: &str) {
        if let Some(item) = self.items.with_untracked(|items| {
            items
                .iter()
                .rev()
                .find(|item| item.plot.run == run)
                .cloned()
        }) {
            self.open(wb, &item);
            return;
        }
        // The Console's session first, then the project's others the
        // daemon runs: the agent's run may have gone to any of them.
        let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
            return;
        };
        let listed = daemon.call::<Vec<sandhill_proto::SessionInfo>>(Call::ListSessions);
        let (state, wb, run) = (self.clone(), wb.clone(), run.to_string());
        wb.clone().task(async move {
            let mut sessions: Vec<String> = wb.bottom.console.shown_session().into_iter().collect();
            for info in listed.await.unwrap_or_default() {
                if info.status == sandhill_proto::SessionStatus::Running
                    && info.project.as_deref() == Some(project.as_str())
                    && !sessions.contains(&info.id)
                {
                    sessions.push(info.id);
                }
            }
            match sessions.split_first() {
                Some((first, rest)) => state.read(
                    &wb,
                    first,
                    Read::Zoom {
                        run,
                        key: None,
                        rest: rest.to_vec(),
                    },
                ),
                None => wb
                    .notice
                    .problem("The plot is no longer in the kernel's history."),
            }
        });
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
                    if matches!(purpose, Read::Send { .. } | Read::Zoom { .. }) {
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
            let mut counts = std::collections::HashMap::<String, u32>::new();
            let mut found = Vec::new();
            for plot in response.plots {
                let Some(mime) = MIMES.into_iter().find(|mime| plot.data.get(mime).is_some())
                else {
                    continue;
                };
                let n = counts.entry(plot.run.clone()).or_default();
                let item = Item {
                    session: response.session.clone(),
                    mime: mime.into(),
                    image: plot.data[mime].clone(),
                    index: *n,
                    plot,
                };
                *n += 1;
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
                    Read::Zoom { run, key, .. } => {
                        &item.plot.run == run
                            && key
                                .as_ref()
                                .is_none_or(|key| key == &notebook::image_key(&item.image))
                    }
                };
                if keep {
                    found.push(item);
                }
            }
            if let Read::Zoom { run, key, rest } = &purpose {
                if let Some(item) = found.last() {
                    state.fetch(&wb, &found);
                    state.open(&wb, item);
                } else if let Some((next, rest)) = rest.split_first() {
                    state.read(
                        &wb,
                        next,
                        Read::Zoom {
                            run: run.clone(),
                            key: key.clone(),
                            rest: rest.to_vec(),
                        },
                    );
                } else {
                    wb.notice
                        .problem("The plot is no longer in the kernel's history.");
                }
                return;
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
            state.fetch(&wb, &found);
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

    fn fetch(&self, wb: &Workbench, found: &[Item]) {
        let outputs = found
            .iter()
            .map(|it| {
                json!({"output_type": "display_data", "data": {(&it.mime): it.image},
                       "metadata": it.plot.metadata})
            })
            .collect::<Vec<_>>();
        wb.fetch_pictures(&outputs);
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
        self.open(wb, &item);
        Some(())
    }

    pub(crate) fn check_save(&self, wb: &Workbench) {
        self.zoom_save.save(wb);
    }

    pub(crate) fn check_step(&self, wb: &Workbench, next: bool) {
        self.step(
            if next { 1 } else { -1 },
            self.zoomed.with_untracked(Option::is_some),
            wb,
        );
    }

    pub(crate) fn check_close(&self) {
        self.zoom_save.close();
        self.zoomed.set(None);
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

    /// A saved figure (a guided step's PNG) in the zoom window, as today's
    /// `open_saved_plot_png`: no session behind it, so it is saved as drawn.
    pub fn open_saved_png(
        &self,
        wb: &Workbench,
        file: &str,
        base64: String,
        mtime_ms: Option<i64>,
    ) {
        let Ok(plot) = serde_json::from_value::<Plot>(json!({
            "run": file, "seq": 0, "ts_ms": mtime_ms.unwrap_or(0), "code": "",
            "data": {}, "metadata": {},
        })) else {
            return;
        };
        let image = Value::String(base64);
        let key = notebook::image_key(&image);
        if !wb.pictures.with_untracked(|p| p.contains_key(&key)) {
            let data = notebook::multiline(&image);
            let picture = crate::workbench::Picture::Ready(
                crate::workbench::data_url("image/png", &data),
                crate::plot_image::intrinsic_size("image/png", &data),
            );
            wb.pictures.update(|p| {
                p.insert(key, picture);
            });
        }
        let item = Item {
            session: String::new(),
            plot,
            mime: "image/png".into(),
            image,
            index: 0,
        };
        self.open(wb, &item);
    }

    fn open(&self, wb: &Workbench, item: &Item) {
        self.zoom_save.start(wb, item);
        self.zoomed.set(Some(item.key()));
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

    fn step(&self, change: isize, zoom: bool, wb: &Workbench) {
        let current = if zoom {
            self.zoomed.get_untracked()
        } else {
            self.current(false).map(|i| i.key())
        };
        let Some(next) = self.items.with_untracked(|items| {
            let i = items.iter().position(|i| Some(i.key()) == current)?;
            items.get(i.checked_add_signed(change)?).cloned()
        }) else {
            return;
        };
        if zoom {
            self.open(wb, &next);
        } else {
            self.selected.set(Some(next.key()));
        }
    }
}

async fn original(daemon: &crate::daemon::Daemon, item: &Item) -> anyhow::Result<String> {
    if let Some(hash) = item.image[sandhill_proto::BLOB_KEY].as_str() {
        let near = item.plot.cell.as_ref().map(|c| c.file.clone());
        return Ok(daemon
            .call::<Blob>(Call::GetBlob {
                hash: hash.into(),
                near,
            })
            .await?
            .data);
    }
    let data = notebook::multiline(&item.image);
    anyhow::ensure!(!data.is_empty(), "the plot has no image");
    Ok(data)
}

pub use ui::{pane, tools, zoom};

#[cfg(test)]
mod name_tests {
    #[test]
    fn a_plot_made_by_ai_code_says_so_in_its_export_name() {
        let plot: sandhill_proto::Plot = serde_json::from_value(serde_json::json!({
            "run": "r1", "seq": 1, "ts_ms": 0, "code": "plot(1)",
            "data": {}, "metadata": {}, "by": sandhill_proto::QUICK_AI_CODE,
        }))
        .unwrap();
        let mut item = super::Item {
            session: "s".into(),
            plot,
            mime: "image/png".into(),
            image: serde_json::Value::Null,
            index: 0,
        };
        assert_eq!(item.filename(), "plot-made-by-AI-code");
        item.plot.by = None;
        assert_eq!(item.filename(), "plot");
    }

    /// A saved figure (a guided step's PNG, no session) is named after its
    /// file and says where it is, not "plot" (e0d0f79e).
    #[test]
    fn a_saved_figure_is_named_after_its_file() {
        let plot: sandhill_proto::Plot = serde_json::from_value(serde_json::json!({
            "run": "results/figures/TP53_volcano.png", "seq": 1, "ts_ms": 0, "code": "",
            "data": {}, "metadata": {},
        }))
        .unwrap();
        let item = super::Item {
            session: String::new(),
            plot,
            mime: "image/png".into(),
            image: serde_json::Value::Null,
            index: 0,
        };
        assert_eq!(item.filename(), "TP53_volcano");
        assert_eq!(item.origin(), "TP53_volcano.png");
    }
}
