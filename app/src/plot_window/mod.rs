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

pub(crate) use save::GuideFigure;
pub(crate) use ui::copy;
pub use ui::window;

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

    /// A picture as an output holds it: `run` names it when `session` is
    /// empty (a saved figure's or a document's path), and `near` is the
    /// document its blob is kept beside.
    pub fn picture(session: &str, run: &str, mime: &str, image: Value, near: Option<&str>) -> Self {
        Self {
            session: session.into(),
            plot: Plot {
                run: run.into(),
                seq: 0,
                ts_ms: 0,
                cell: near.map(|file| sandhill_proto::CellRef {
                    file: file.into(),
                    cell_id: String::new(),
                }),
                by: None,
                code: String::new(),
                data: json!({}),
                metadata: json!({}),
            },
            mime: mime.into(),
            image,
            index: 0,
        }
    }

    pub fn origin(&self) -> String {
        if self.session.is_empty() {
            // An agent's picture says whose; a file's, its name.
            return self.plot.by.clone().unwrap_or_else(|| {
                self.plot
                    .run
                    .rsplit('/')
                    .next()
                    .unwrap_or("Figure")
                    .to_string()
            });
        }
        self.plot
            .cell
            .as_ref()
            .map(|c| c.file.rsplit('/').next().unwrap_or(&c.file).to_string())
            .or_else(|| self.plot.by.clone())
            .unwrap_or_else(|| "Console".into())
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

/// Who the daemon says ran the Guide's and Explore's own code
/// (`crates/daemon/src/server/quick_calls.rs`).
const SANDHILL: &str = "Sandhill";

/// A press on a Guide or Explore button that draws (question 825): the
/// session it draws in and the newest plot that session had, so the plot
/// it makes opens once its work is done.
#[derive(Clone, Debug, PartialEq)]
struct Press {
    session: String,
    /// The `seq` of the session's newest plot at the press, once read.
    before: Option<i64>,
}

#[derive(Clone)]
pub struct PlotWindow {
    /// The plot shown, by its key; none while the window is closed.
    zoomed: Signal<Option<String>>,
    /// Every plot of the shown plot's session, oldest first, that Previous
    /// and Next go through (Juanjose, 2026-12-07, question 823); empty for
    /// a picture with no session behind it.
    list: Signal<Vec<Item>>,
    /// A press whose plot opens once its work is done.
    press: Signal<Option<Press>>,
    save: save::Save,
    /// Bumped when the workbench empties, so a read still on its way
    /// opens nothing.
    epoch: Signal<u64>,
}

impl Default for PlotWindow {
    fn default() -> Self {
        Self {
            zoomed: signal(None),
            list: signal(Vec::new()),
            press: signal(None),
            save: Default::default(),
            epoch: signal(0),
        }
    }
}

impl PlotWindow {
    pub fn reset(&self) {
        self.epoch.update(|n| *n += 1);
        self.press.set(None);
        self.close();
    }

    pub fn close(&self) {
        self.save.close();
        self.zoomed.set(None);
        self.list.set(Vec::new());
    }

    /// Follows the Guide's and Explore's work, so the plot a press drew
    /// opens when that work is done. Called once, when the window is made.
    pub fn bind(&self, wb: &Workbench) {
        let busy_wb = wb.clone();
        let busy = computed(move || {
            busy_wb
                .quick
                .with(|q| q.as_ref().is_some_and(|q| q.busy.is_some()))
        });
        let (window, wb) = (self.clone(), wb.clone());
        effect(move || {
            if busy.get() {
                return;
            }
            if let Some(press) = window.press.get_untracked() {
                window.press.set(None);
                window.open_pressed(&wb, press);
            }
        });
    }

    /// A press on a Guide or Explore button that draws a plot: `draw` does
    /// what the button does, and the plot it makes opens here once drawn
    /// (Juanjose, 2026-12-07, question 825). Plots Sandhill or an agent
    /// draws on their own never come here, so nothing opens over the Guide
    /// by itself.
    pub fn after_press(&self, wb: &Workbench, draw: impl FnOnce()) {
        // Busy with other work, the press does nothing; not ready, nothing
        // is drawn.
        let session = wb
            .with_quick_untracked(|q| q.loaded_in.clone().filter(|_| q.busy.is_none()))
            .flatten();
        let Some(session) = session else {
            return draw();
        };
        // The session's newest plot before the press, asked first, so the
        // plot the press makes is the first one after it.
        let daemon = wb.daemon();
        let before = daemon.as_ref().map(|daemon| {
            daemon.call::<SessionPlots>(Call::SessionPlots {
                session: session.clone(),
                limit: Some(1),
            })
        });
        self.press.set(None);
        draw();
        // Nothing started (the press found something missing): nothing to
        // wait for.
        let started = wb
            .with_quick_untracked(|q| q.busy.is_some())
            .unwrap_or(false);
        let Some(before) = before.filter(|_| started) else {
            return;
        };
        self.press.set(Some(Press {
            session: session.clone(),
            before: None,
        }));
        let window = self.clone();
        wb.task(async move {
            let newest = before
                .await
                .ok()
                .map(|plots| plots.plots.iter().map(|p| p.seq).max().unwrap_or(0));
            window.press.update(|press| {
                if let Some(press) = press.as_mut().filter(|p| p.session == session) {
                    press.before = newest;
                }
            });
        });
    }

    /// The newest plot Sandhill drew after `press`, in the plot window.
    fn open_pressed(&self, wb: &Workbench, press: Press) {
        let (Some(before), Some(daemon)) = (press.before, wb.daemon()) else {
            return;
        };
        let reply = daemon.call::<SessionPlots>(Call::SessionPlots {
            session: press.session,
            limit: Some(LIMIT),
        });
        let (window, wb) = (self.clone(), wb.clone());
        let epoch = self.epoch.get_untracked();
        wb.clone().task(async move {
            let Ok(response) = reply.await else { return };
            if window.epoch.get_untracked() != epoch {
                return;
            }
            let all = items(response);
            let Some(made) = all
                .iter()
                .rev()
                .find(|item| item.plot.seq > before && item.plot.by.as_deref() == Some(SANDHILL))
                .cloned()
            else {
                return;
            };
            fetch(&wb, std::slice::from_ref(&made));
            window.list.set(all);
            window.show(&wb, &made);
        });
    }

    /// Shows `item`, leaving the list Previous and Next go through.
    fn show(&self, wb: &Workbench, item: &Item) {
        self.save.start(wb, item);
        self.zoomed.set(Some(item.key()));
    }

    /// Opens `item`, with every plot of its session for Previous and Next.
    pub(crate) fn open(&self, wb: &Workbench, item: &Item) {
        self.show(wb, item);
        self.list.set(Vec::new());
        if item.session.is_empty() {
            return;
        }
        let Some(daemon) = wb.daemon() else { return };
        let reply = daemon.call::<SessionPlots>(Call::SessionPlots {
            session: item.session.clone(),
            limit: Some(LIMIT),
        });
        let window = self.clone();
        let (epoch, key) = (self.epoch.get_untracked(), item.key());
        wb.task(async move {
            let Ok(response) = reply.await else { return };
            if window.epoch.get_untracked() == epoch
                && window.zoomed.get_untracked().as_deref() == Some(key.as_str())
            {
                window.list.set(items(response));
            }
        });
    }

    /// A picture with no session behind it, shown and saved as drawn:
    /// `reason` says why.
    pub(crate) fn open_drawn(&self, wb: &Workbench, item: Item, reason: &str) {
        fetch(wb, std::slice::from_ref(&item));
        self.open(wb, &item);
        self.save.can.set(Some(sandhill_proto::PlotRedraw {
            can: false,
            reason: Some(reason.into()),
            png: None,
        }));
    }

    /// A Console plot's Zoom: the run's picture `key`, from the session's
    /// plots.
    pub fn zoom_output(&self, wb: &Workbench, session: &str, run: String, key: String) {
        self.find(wb, session, Some(run), Some(key), Vec::new());
    }

    /// The newest plot of `session` (the check aid's `plot-open`).
    pub(crate) fn open_newest(&self, wb: &Workbench, session: &str) {
        self.find(wb, session, None, None, Vec::new());
    }

    /// Zoom on a plot under a notebook cell or a Quarto chunk (Juanjose,
    /// 2026-12-07, question 826). Sandhill keeps which session ran a cell
    /// but not which run, so the plot is found in that session's plots by
    /// its picture, and can be drawn again at any size. One kept in the
    /// file, with no live session behind it (`session` empty, or the
    /// session no longer has it), is shown and saved as drawn.
    pub(crate) fn zoom_picture(&self, wb: &Workbench, session: &str, drawn: Item) {
        const KEPT: &str = "it was kept in the file, with no session to draw it again";
        let Some(daemon) = wb.daemon().filter(|_| !session.is_empty()) else {
            return self.open_drawn(wb, drawn, KEPT);
        };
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
            let key = notebook::image_key(&drawn.image);
            let all = answer.map(items).unwrap_or_default();
            match all
                .iter()
                .rev()
                .find(|item| notebook::image_key(&item.image) == key)
                .cloned()
            {
                Some(item) => {
                    fetch(&wb, std::slice::from_ref(&item));
                    window.list.set(all);
                    window.show(&wb, &item);
                }
                None => window.open_drawn(&wb, drawn, KEPT),
            }
        });
    }

    /// Opens a plot an agent's run made, by its run: from the Console's
    /// kernel or the project's others.
    pub fn open_run(&self, wb: &Workbench, run: &str) {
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
                Some((first, rest)) => window.find(&wb, first, Some(run), None, rest.to_vec()),
                None => wb
                    .notice
                    .problem("The plot is no longer in the kernel's history."),
            }
        });
    }

    /// Opens the last plot `run` drew in `session`.
    pub(crate) fn open_run_of(&self, wb: &Workbench, session: &str, run: &str) {
        self.find(wb, session, Some(run.into()), None, Vec::new());
    }

    /// Reads `session`'s plots and opens `run`'s picture `key` (else its
    /// last; any run's with no `run`), looking in the sessions of `rest`
    /// when this one hasn't it.
    fn find(
        &self,
        wb: &Workbench,
        session: &str,
        run: Option<String>,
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
            let all = items(response);
            let found = all
                .iter()
                .rev()
                .find(|item| {
                    run.as_ref().is_none_or(|run| &item.plot.run == run)
                        && key
                            .as_ref()
                            .is_none_or(|key| key == &notebook::image_key(&item.image))
                })
                .cloned();
            if let Some(item) = found {
                fetch(&wb, std::slice::from_ref(&item));
                window.list.set(all);
                window.show(&wb, &item);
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
        let mut item = Item::picture("", file, "image/png", Value::String(base64), None);
        item.plot.ts_ms = mtime_ms.unwrap_or(0);
        self.open_drawn(wb, item, "this figure is a saved PNG");
    }

    /// Explore's Compare Groups figure (statistics and graphs, phase 1):
    /// shown as it was drawn (`base64`, a PNG); its Save
    /// draws `request` again at the size, resolution and format picked,
    /// TIFF and the journal widths included (Q1076). `drawn_high`: its height
    /// where that isn't the request's own.
    pub(crate) fn open_compare_png(
        &self,
        wb: &Workbench,
        file: &str,
        base64: String,
        drawn_high: Option<f64>,
        title: String,
        request: sandhill_proto::QuickRequest,
    ) {
        // Drawn at the request's own size (5 by 4 inches on the page).
        let (width, height) = match &request {
            sandhill_proto::QuickRequest::CompareGroups { spec, .. } => spec
                .figure
                .as_ref()
                .map_or((5.0, 4.0), |f| (f.width, f.height)),
            // A figure page keeps its own size (phase 5).
            sandhill_proto::QuickRequest::FigurePage { spec } => spec
                .figure
                .as_ref()
                .map_or((7.2, 5.5), |f| (f.width, f.height)),
            _ => (5.0, 4.0),
        };
        let size = (width, drawn_high.unwrap_or(height));
        let mut note = if matches!(request, sandhill_proto::QuickRequest::FigurePage { .. }) {
            "Drawn again at the page’s own size, every word one size.".to_string()
        } else {
            "Drawn again by Compare Groups with this figure's options.".to_string()
        };
        // Several measures (Juanjose, 2026-12-29).
        if matches!(&request, sandhill_proto::QuickRequest::CompareGroups { spec, .. } if spec.measures.len() > 1)
        {
            note.push_str(" Where one row would cut a p-value or a name, its measures take two rows, and the height grows with them. A height you type is kept.");
        }
        self.open_guide_png(
            wb,
            file,
            base64,
            None,
            save::GuideFigure {
                step: sandhill_proto::GuidedStepId::CompareGroups,
                title,
                file: file.to_string(),
                note,
                size,
                explore: Some(Box::new(request)),
            },
        );
    }

    /// A Guide figure (`docs/design/figure-options-plan.md`, phase 4): shown
    /// as its step saved it; its Save draws it again with the step's code
    /// and the figure's options.
    pub(crate) fn open_guide_png(
        &self,
        wb: &Workbench,
        file: &str,
        base64: String,
        mtime_ms: Option<i64>,
        guide: save::GuideFigure,
    ) {
        let mut item = Item::picture("", file, "image/png", Value::String(base64), None);
        item.plot.ts_ms = mtime_ms.unwrap_or(0);
        // Titled by its name and step, not its file (the genome browser's
        // drawing `figure`).
        item.plot.by = Some(guide.title.clone());
        self.open_drawn(wb, item, "this figure is a saved PNG");
        self.save.guide(guide);
    }

    /// Where the plot shown is among its session's plots, from 1, and how
    /// many there are: "3 of 12" (tracked).
    fn place(&self) -> Option<(usize, usize)> {
        let key = self.zoomed.get()?;
        self.list.with(|list| {
            list.iter()
                .position(|item| item.key() == key)
                .map(|at| (at + 1, list.len()))
        })
    }

    /// The plot before or after the one shown, among its session's plots.
    fn step(&self, wb: &Workbench, change: isize) {
        let Some(key) = self.zoomed.get_untracked() else {
            return;
        };
        let next = self.list.with_untracked(|list| {
            let at = list.iter().position(|item| item.key() == key)?;
            list.get(at.checked_add_signed(change)?).cloned()
        });
        if let Some(next) = next {
            fetch(wb, std::slice::from_ref(&next));
            self.show(wb, &next);
        }
    }

    /// The check aid's `plot-export`: the Save's format, and its size in
    /// inches at `dpi`, as typed in its column.
    pub(crate) fn check_export(
        &self,
        wb: &Workbench,
        format: &str,
        width: &str,
        height: &str,
        dpi: &str,
    ) {
        let (format, width, height, dpi) = (
            format.to_string(),
            width.to_string(),
            height.to_string(),
            dpi.to_string(),
        );
        self.save.update(
            wb,
            move |o| {
                o.format = format;
                o.follow = false;
                o.unit = save::Unit::Inches;
                o.column = None;
                o.width = width;
                o.height = height;
                o.height_typed = true;
                o.dpi = dpi;
            },
            false,
        );
    }

    pub(crate) fn check_save(&self, wb: &Workbench) {
        self.save.save(wb);
    }

    pub(crate) fn check_step(&self, wb: &Workbench, next: bool) {
        self.step(wb, if next { 1 } else { -1 });
    }

    /// "3 of 12", for the check aid.
    pub(crate) fn check_place(&self) -> String {
        untracked(|| self.place()).map_or_else(String::new, |(at, of)| format!("{at} of {of}"))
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
