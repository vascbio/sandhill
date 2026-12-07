//! The plot window: one plot over the window, moved by its title and
//! resized by any edge, saved as PNG, SVG or PDF at any size with its
//! recipe (`docs/decisions/editor-and-kernels.md`, Plots). Every place a
//! plot shows opens it here.

mod save;
mod ui;

use nsh_core::prelude::*;
use sandhill_daemon::outputs::ImageDisplaySize;
use sandhill_proto::{Blob, Call, Plot, SessionPlots};
use serde_json::{Value, json};

use crate::{notebook, workbench::Workbench};

pub(crate) use save::redraw;
pub use ui::window;
pub(crate) use ui::{copy, image_of};

/// How many of a session's plots are read: the daemon keeps its latest 100.
pub(crate) const LIMIT: u32 = 100;
const MIMES: [&str; 4] = ["image/png", "image/svg+xml", "image/jpeg", "image/gif"];

pub(crate) fn contains_image(data: &Value) -> bool {
    MIMES.iter().any(|mime| data.get(mime).is_some())
}

/// One picture a session drew (or a saved figure, with no session).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Item {
    pub session: String,
    pub plot: Plot,
    pub mime: String,
    pub image: Value,
    /// Which of its run's pictures it is, from 0.
    pub index: u32,
}

impl Item {
    pub fn display_size(&self) -> ImageDisplaySize {
        ImageDisplaySize::from_metadata(&self.plot.metadata, &self.mime)
    }

    pub fn key(&self) -> String {
        format!("{}:{}", self.plot.run, notebook::image_key(&self.image))
    }

    pub fn preference_key(&self) -> String {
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

    pub fn filename(&self) -> String {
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

    pub fn origin(&self) -> String {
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

    pub fn notebook(&self) -> bool {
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

/// A session's plots as the daemon lists them, oldest first, each knowing
/// which of its run's pictures it is.
pub(crate) fn items(response: SessionPlots) -> Vec<Item> {
    let mut counts = std::collections::HashMap::<String, u32>::new();
    let mut found = Vec::new();
    for plot in response.plots {
        let Some(mime) = MIMES.into_iter().find(|mime| plot.data.get(mime).is_some()) else {
            continue;
        };
        let n = counts.entry(plot.run.clone()).or_default();
        found.push(Item {
            session: response.session.clone(),
            mime: mime.into(),
            image: plot.data[mime].clone(),
            index: *n,
            plot,
        });
        *n += 1;
    }
    found
}

/// Has the workbench make pictures of `found`.
pub(crate) fn fetch(wb: &Workbench, found: &[Item]) {
    let outputs = found
        .iter()
        .map(|it| {
            json!({"output_type": "display_data", "data": {(&it.mime): it.image},
                   "metadata": it.plot.metadata})
        })
        .collect::<Vec<_>>();
    wb.fetch_pictures(&outputs);
}

#[derive(Clone)]
pub struct PlotWindow {
    /// The plot shown, by its key; none while the window is closed.
    zoomed: Signal<Option<String>>,
    save: save::Save,
    /// Bumped when the workbench empties, so a read still on its way
    /// opens nothing.
    epoch: Signal<u64>,
}

impl Default for PlotWindow {
    fn default() -> Self {
        Self {
            zoomed: signal(None),
            save: Default::default(),
            epoch: signal(0),
        }
    }
}

impl PlotWindow {
    pub fn reset(&self) {
        self.epoch.update(|n| *n += 1);
        self.close();
    }

    pub fn close(&self) {
        self.save.close();
        self.zoomed.set(None);
    }

    pub(crate) fn open(&self, wb: &Workbench, item: &Item) {
        self.save.start(wb, item);
        self.zoomed.set(Some(item.key()));
    }

    /// A Console plot's Zoom: the run's picture `key`, from Plots if it is
    /// there, else from the session's plots.
    pub fn zoom_output(&self, wb: &Workbench, session: &str, run: String, key: String) {
        if let Some(item) = wb
            .side
            .plots
            .find(|item| item.plot.run == run && notebook::image_key(&item.image) == key)
        {
            self.open(wb, &item);
        } else {
            self.find(wb, session, run, Some(key), Vec::new());
        }
    }

    /// Opens a plot an agent's run made, by its run: from Plots if it is
    /// there, else from the Console's kernel or the project's others.
    pub fn open_run(&self, wb: &Workbench, run: &str) {
        if let Some(item) = wb.side.plots.find_newest(|item| item.plot.run == run) {
            self.open(wb, &item);
            return;
        }
        // The Console's session first, then the project's others the
        // daemon runs: the agent's run may have gone to any of them.
        let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
            return;
        };
        let listed = daemon.call::<Vec<sandhill_proto::SessionInfo>>(Call::ListSessions);
        let (window, wb, run) = (self.clone(), wb.clone(), run.to_string());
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
                Some((first, rest)) => window.find(&wb, first, run, None, rest.to_vec()),
                None => wb
                    .notice
                    .problem("The plot is no longer in the kernel's history."),
            }
        });
    }

    /// Reads `session`'s plots and opens `run`'s picture `key` (else its
    /// last), looking in the sessions of `rest` when this one hasn't it.
    fn find(
        &self,
        wb: &Workbench,
        session: &str,
        run: String,
        key: Option<String>,
        rest: Vec<String>,
    ) {
        let Some(daemon) = wb.daemon() else { return };
        let reply = daemon.call::<SessionPlots>(Call::SessionPlots {
            session: session.into(),
            limit: Some(LIMIT),
        });
        let (window, wb) = (self.clone(), wb.clone());
        let epoch = self.epoch.get_untracked();
        wb.clone().task(async move {
            let answer = reply.await;
            if window.epoch.get_untracked() != epoch {
                return;
            }
            let response = match answer {
                Ok(response) => response,
                Err(e) => {
                    wb.notice
                        .problem(format!("Could not read the plots: {e:#}"));
                    return;
                }
            };
            let found: Vec<Item> = items(response)
                .into_iter()
                .filter(|item| {
                    item.plot.run == run
                        && key
                            .as_ref()
                            .is_none_or(|key| key == &notebook::image_key(&item.image))
                })
                .collect();
            if let Some(item) = found.last() {
                fetch(&wb, &found);
                window.open(&wb, item);
            } else if let Some((next, rest)) = rest.split_first() {
                window.find(&wb, next, run, key, rest.to_vec());
            } else {
                wb.notice
                    .problem("The plot is no longer in the kernel's history.");
            }
        });
    }

    /// A saved figure (a guided step's PNG) in the plot window: no session
    /// behind it, so it is saved as drawn.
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

    /// The plot before or after the one shown, in Plots' list.
    fn step(&self, wb: &Workbench, change: isize) {
        let current = self.zoomed.get_untracked();
        if let Some(next) = current.and_then(|key| wb.side.plots.neighbour(&key, change)) {
            self.open(wb, &next);
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.zoomed.with_untracked(Option::is_some)
    }

    pub(crate) fn check_save(&self, wb: &Workbench) {
        self.save.save(wb);
    }

    pub(crate) fn check_step(&self, wb: &Workbench, next: bool) {
        self.step(wb, if next { 1 } else { -1 });
    }
}

/// The picture as its session drew it: from the daemon's blobs, else the
/// value itself.
pub(crate) async fn original(
    daemon: &crate::daemon::Daemon,
    item: &Item,
) -> anyhow::Result<String> {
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
