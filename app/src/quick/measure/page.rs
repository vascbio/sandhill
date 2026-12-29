//! The figure page (phase 5 of `docs/design/stats-graphs-plan.md`,
//! Q1208–Q1211): the session's figures on one page at a journal's width,
//! lettered, each drawn again by its table's own request at its place's
//! size so every word is one size. A page lives in the session under its
//! tables (`QuickCard::pages`); its panels are tables whose figure was
//! drawn once (`MeasureFacts::drawn`), each by the request its table makes
//! now: a name that has changed since is that name on the page. A table
//! that waits for an answer, or whose result is out of date, is left off,
//! and the page says why. The engine draws the page (`sandhill_page$run`),
//! Save… draws it again at its own size, and Script and Methods… gives its
//! script and the figure's legend.

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, CompareFigure, CompareSpec, FigurePage, FigurePageSpec, MeasureFacts, PageLetters,
    PagePanel, PageResult, QuickCardTable, QuickRequest, QuickResult,
};
use serde_json::Value;

use super::grid::Grid;
use super::{session, spec, words};
use crate::workbench::Workbench;

/// What a panel says whose table has no figure yet.
pub const NOT_DRAWN: &str = "compare it first, then it is drawn here";

/// The page shown: its picture and what the engine said.
#[derive(Clone, Copy)]
pub struct PageUi {
    /// The page's picture, as a `data:` URL.
    pub figure: Signal<Option<String>>,
    pub result: Signal<Option<PageResult>>,
    /// The request the picture was drawn by (for Save… and the script).
    pub drawn: Signal<Option<FigurePageSpec>>,
    /// The page's tables that it was drawn without, each with why.
    pub off: Signal<Vec<(String, String)>>,
    pub running: Signal<bool>,
    pub error: Signal<Option<super::Failed>>,
    /// Each run's number: only the newest is shown.
    pub revision: Signal<u64>,
    /// Script and Methods… is open.
    pub methods: Signal<bool>,
    /// What Save Script wrote, for the footer.
    pub saved: Signal<Option<String>>,
}

impl PageUi {
    pub fn new() -> Self {
        PageUi {
            figure: signal(None),
            result: signal(None),
            drawn: signal(None),
            off: signal(Vec::new()),
            running: signal(false),
            error: signal(None),
            revision: signal(0),
            methods: signal(false),
            saved: signal(None),
        }
    }
}

impl Default for PageUi {
    fn default() -> Self {
        Self::new()
    }
}

/// A page's file stem: "Figure 2" → `figure-2`.
pub fn stem(name: &str) -> String {
    let s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "figure".into() } else { s }
}

/// The request a table's panel is drawn by, as the table is now, or why it
/// is left off the page.
pub fn panel_of(file: &str, facts: &MeasureFacts, grid: &Grid) -> Result<CompareSpec, String> {
    if facts.drawn.is_none() {
        return Err(NOT_DRAWN.into());
    }
    if facts.outdated.is_some() {
        return Err("its result is out of date. Open the table: it says why.".into());
    }
    spec::compare_spec(file, facts, grid, env!("CARGO_PKG_VERSION")).ok_or_else(|| {
        spec::waiting(facts, grid).map_or_else(
            || "it can’t be compared now. Open the table: it says why.".into(),
            |w| words::waiting_footer(&w),
        )
    })
}

/// The request for `page` with `panels` on it, in the page's order.
pub fn page_spec(page: &FigurePage, panels: Vec<PagePanel>) -> FigurePageSpec {
    FigurePageSpec {
        panels,
        width_mm: page.width_mm,
        columns: page.columns,
        text_pt: page.text_pt,
        letters: page.letters,
        figure: Some(CompareFigure {
            file: format!("results/figures/{}.png", stem(&page.name)),
            format: "png".into(),
            width: page.width_mm / 25.4,
            height: page.width_mm / 25.4,
            grows: false,
            dpi: 150,
            label: page.name.clone(),
            relative: String::new(),
        }),
        sandhill: Some(env!("CARGO_PKG_VERSION").to_string()),
    }
}

/// The tables whose figure can go on a page: drawn, in the session's order.
pub fn drawn_tables(tables: &[QuickCardTable]) -> Vec<(String, String)> {
    tables
        .iter()
        .filter_map(|t| {
            let spec = t.measure.as_ref()?.drawn.as_ref()?;
            let label = spec
                .figure
                .as_ref()
                .map(|f| f.label.clone())
                .filter(|l| !l.is_empty())
                .unwrap_or_else(|| t.name.clone());
            Some((t.name.clone(), label))
        })
        .collect()
}

impl Workbench {
    /// The figure page's screen in place of a table's, when one is shown.
    pub fn page_view(&self, q: &crate::quick::Quick, beside: bool) -> Option<View> {
        let (name, ui) = q.page.as_ref()?;
        let page = q.card.pages.iter().find(|p| &p.name == name)?.clone();
        Some(super::view::page::page(
            self,
            page,
            q.card.tables.clone(),
            *ui,
            beside,
        ))
    }

    /// The page shown, as kept, with its screen state.
    pub fn page_shown(&self) -> Option<(FigurePage, PageUi)> {
        self.with_quick_untracked(|q| {
            let (name, ui) = q.page.as_ref()?;
            let page = q.card.pages.iter().find(|p| &p.name == name)?.clone();
            Some((page, *ui))
        })
        .flatten()
    }

    /// New Figure Page: "Figure 1" (or the next number), opened.
    pub fn page_new(&self) {
        let mut name = String::new();
        self.update_quick(|q| {
            let mut n = q.card.pages.len() + 1;
            while q.card.pages.iter().any(|p| p.name == format!("Figure {n}")) {
                n += 1;
            }
            name = format!("Figure {n}");
            q.card.pages.push(FigurePage::new(name.clone()));
        });
        self.quick_save_card();
        self.page_open(name);
    }

    /// Shows the page `name` in place of a table, drawn afresh.
    pub fn page_open(&self, name: String) {
        let ui = self.in_window(PageUi::new);
        self.update_quick(|q| {
            q.page = Some((name.clone(), ui));
            q.open = None;
        });
        self.page_run();
    }

    /// A change to the page shown, kept and drawn again.
    pub fn page_edit(&self, change: impl FnOnce(&mut FigurePage)) {
        let Some((page, _)) = self.page_shown() else {
            return;
        };
        self.update_quick(|q| {
            if let Some(p) = q.card.pages.iter_mut().find(|p| p.name == page.name) {
                change(p);
            }
        });
        self.quick_save_card();
        self.page_run();
    }

    pub fn page_width(&self, mm: f64) {
        self.page_edit(|p| p.width_mm = mm);
    }

    pub fn page_columns(&self, n: u8) {
        self.page_edit(|p| p.columns = n.clamp(1, 3));
    }

    pub fn page_text(&self, pt: f64) {
        self.page_edit(|p| p.text_pt = pt);
    }

    pub fn page_letters(&self, letters: PageLetters) {
        self.page_edit(|p| p.letters = letters);
    }

    /// A panel taking the page's whole width, or one column.
    pub fn page_wide(&self, i: usize, wide: bool) {
        self.page_edit(|p| {
            if let Some(r) = p.panels.get_mut(i) {
                r.wide = wide;
            }
        });
    }

    pub fn page_remove(&self, i: usize) {
        self.page_edit(|p| {
            if i < p.panels.len() {
                p.panels.remove(i);
            }
        });
    }

    /// A panel moved `by` places (dragged by its grip).
    pub fn page_move(&self, i: usize, by: i64) {
        self.page_edit(|p| {
            if i >= p.panels.len() || by == 0 {
                return;
            }
            let to = (i as i64 + by).clamp(0, p.panels.len() as i64 - 1) as usize;
            let r = p.panels.remove(i);
            p.panels.insert(to, r);
        });
    }

    /// Add a Figure… on the page shown: the table's figure as a panel.
    pub fn page_add(&self, table: String) {
        self.page_edit(|p| {
            if !p.panels.iter().any(|r| r.table == table) {
                p.panels
                    .push(sandhill_proto::PageRef { table, wide: false });
            }
        });
    }

    /// Add to Page beside a figure's Options…: onto the newest page, or a
    /// new one; the figure stays shown.
    pub fn page_add_from_table(&self, table: String) {
        self.update_quick(|q| {
            if q.card.pages.is_empty() {
                q.card.pages.push(FigurePage::new("Figure 1".into()));
            }
            let p = q.card.pages.last_mut().expect("a page");
            if !p.panels.iter().any(|r| r.table == table) {
                p.panels.push(sandhill_proto::PageRef {
                    table: table.clone(),
                    wide: false,
                });
            }
        });
        self.quick_save_card();
    }

    /// The page a table's figure is on, if any.
    pub fn page_of_table(&self, table: &str) -> Option<String> {
        self.with_quick_untracked(|q| {
            q.card
                .pages
                .iter()
                .find(|p| p.panels.iter().any(|r| r.table == table))
                .map(|p| p.name.clone())
        })
        .flatten()
    }

    /// [`panel_of`] the table `name`, as it is typed now or, when it isn't
    /// open, as its file holds it.
    async fn page_panel(&self, name: &str) -> Result<CompareSpec, String> {
        let table = self
            .with_quick_untracked(|q| q.card.tables.iter().find(|t| t.name == name).cloned())
            .flatten()
            .ok_or("the session has no such table now")?;
        let mut facts = table.measure.clone().ok_or(NOT_DRAWN)?;
        let grid = match self.measure_ui_of(name) {
            Some(ui) => {
                let grid = ui.effective_with(&mut facts);
                // R reads the file, and what was just typed may not be there.
                self.measure_write(&table.file, &grid)
                    .await
                    .map_err(|err| format!("it couldn’t be saved: {err:#}"))?;
                grid
            }
            None => {
                let mut grid = self
                    .measure_read(&table)
                    .await
                    .map_err(|err| format!("{} can’t be read: {err:#}", table.file))?;
                session::opened(&mut facts, &mut grid);
                grid
            }
        };
        panel_of(&table.file, &facts, &grid)
    }

    /// Draws the page shown in the session's R; the newest run's picture
    /// and result are shown.
    pub fn page_run(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some((page, ui)) = self.page_shown() else {
            return;
        };
        let Some(Some(session)) = self.with_quick_untracked(|q| q.loaded_in.clone()) else {
            return;
        };
        let mut revision = 0;
        ui.revision.update(|r| {
            *r += 1;
            revision = *r;
        });
        ui.running.set(!page.panels.is_empty());
        ui.error.set(None);
        let wb = self.clone();
        self.task(async move {
            let (mut panels, mut off) = (Vec::new(), Vec::new());
            for r in &page.panels {
                match wb.page_panel(&r.table).await {
                    Ok(spec) => panels.push(PagePanel { spec, wide: r.wide }),
                    Err(why) => off.push((r.table.clone(), why)),
                }
            }
            if wb.project_path().as_deref() != Some(&project)
                || ui.revision.get_untracked() != revision
            {
                return;
            }
            ui.off.set(off);
            if panels.is_empty() {
                ui.figure.set(None);
                ui.result.set(None);
                ui.running.set(false);
                return;
            }
            let spec = page_spec(&page, panels);
            let reply = daemon
                .call::<QuickResult>(Call::QuickRun {
                    session,
                    project: project.clone(),
                    request: QuickRequest::FigurePage {
                        spec: Box::new(spec.clone()),
                    },
                    guided_step: None,
                })
                .await;
            if wb.project_path().as_deref() != Some(&project)
                || ui.revision.get_untracked() != revision
            {
                return;
            }
            ui.running.set(false);
            match reply {
                Ok(r) => {
                    let result: PageResult =
                        serde_json::from_value(r.facts.clone()).unwrap_or_default();
                    if !result.can_draw {
                        ui.error.set(Some(super::Failed {
                            said: if result.why.is_empty() {
                                "The page could not be drawn.".to_string()
                            } else {
                                super::words::typographic(&result.why)
                            },
                            r_words: result.r_words.clone(),
                            asked: None,
                        }));
                        return;
                    }
                    let file = r.figures.first().map(|f| f.file.clone());
                    ui.result.set(Some(result));
                    ui.drawn.set(Some(spec));
                    if let Some(path) =
                        file.and_then(|f| crate::guide::figures::figure_path(&project, &f))
                        && let Ok(url) = crate::guide::figures::read_picture(&daemon, path).await
                    {
                        ui.figure.set(Some(url));
                    }
                }
                Err(err) => ui.error.set(Some(crate::quick::plain_error(&err).into())),
            }
        });
    }

    /// The check aid's made-up page (`quick figure-page`): `reply` shown
    /// with `png` as the picture, for pictures without R.
    pub fn page_show_reply(&self, reply: &QuickResult, png: Option<String>) -> Result<(), String> {
        let (page, ui) = self.page_shown().ok_or("no figure page is shown")?;
        let tables = self
            .with_quick_untracked(|q| q.card.tables.clone())
            .ok_or("no session")?;
        let drawn = |r: &sandhill_proto::PageRef| {
            let table = tables.iter().find(|t| t.name == r.table)?;
            Some(PagePanel {
                spec: *table.measure.as_ref()?.drawn.clone()?,
                wide: r.wide,
            })
        };
        let spec = page_spec(&page, page.panels.iter().filter_map(drawn).collect());
        let result: PageResult =
            serde_json::from_value(reply.facts.clone()).map_err(|e| e.to_string())?;
        ui.running.set(false);
        ui.error.set(None);
        ui.result.set(Some(result));
        ui.drawn.set(Some(spec));
        ui.figure.set(png);
        Ok(())
    }

    /// Opens the page in the plot window, its Save drawing it again at
    /// its own size (TIFF and PDF included).
    pub fn page_open_figure(&self) {
        let Some((page, ui)) = self.page_shown() else {
            return;
        };
        let (Some(url), Some(mut spec), Some(result)) = (
            ui.figure.get_untracked(),
            ui.drawn.get_untracked(),
            ui.result.get_untracked(),
        ) else {
            return;
        };
        let file = format!("results/figures/{}.png", stem(&page.name));
        if let Some(f) = spec.figure.as_mut() {
            f.width = result.width_mm / 25.4;
            f.height = result.height_mm / 25.4;
        }
        let base64 = url
            .strip_prefix("data:image/png;base64,")
            .unwrap_or(&url)
            .to_string();
        self.plot_window.open_compare_png(
            self,
            &file,
            base64,
            None,
            format!("{} · Figure page", page.name),
            QuickRequest::FigurePage {
                spec: Box::new(spec),
            },
        );
    }

    /// Script and Methods…'s Save Script: the page's script, the engine
    /// beside it.
    pub fn page_save_script(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some((page, ui)) = self.page_shown() else {
            return;
        };
        let Some(spec) = ui.drawn.get_untracked() else {
            return;
        };
        let stem = stem(&page.name);
        let file = format!("scripts/{stem}.R");
        let date = sandhill_daemon::quick::design::today();
        let script = sandhill_daemon::quick::compare_script::page_script(&spec, &stem, &date);
        let write = |path: String, text: String| {
            daemon.call::<Value>(Call::WriteFile {
                path,
                text,
                expected_mtime_ms: None,
                base64: false,
                create: false,
            })
        };
        let script = write(format!("{project}/{file}"), script);
        let engine = write(
            format!("{project}/scripts/sandhill-stats.R"),
            sandhill_daemon::quick::compare_script::STATS_R.to_string(),
        );
        let wb = self.clone();
        self.task(async move {
            match (script.await, engine.await) {
                (Ok(_), Ok(_)) => {
                    ui.saved
                        .set(Some(format!("Saved {file} and scripts/sandhill-stats.R.")));
                    wb.update_quick(|q| q.made = true);
                    wb.quick_save_card();
                }
                (Err(err), _) | (_, Err(err)) => {
                    ui.saved
                        .set(Some(format!("The script couldn't be saved: {err:#}")));
                }
            }
        });
    }
}
