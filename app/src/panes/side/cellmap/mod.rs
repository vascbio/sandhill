//! The cell map: a UMAP (or another embedding) of a single-cell object in
//! a session, drawn by the Mac's graphics card in a tab beside the
//! documents, as a table's tab is (`docs/design/cell-map-plan.md`, step 1).
//!
//! The tabs share the data explorer's row and its numbering
//! (`data::Explorer`): a map's tab and a table's tab are one list to the
//! window. A map reads its object through the daemon's quiet `cellmap_*`
//! calls ([`fetch`]), looks again after each run in its session, and the
//! project keeps its embedding, colouring and zoom.

mod cells;
pub(crate) mod checks;
mod colour;
mod fetch;
mod gpu;
mod made_up;
mod ui;

use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use nsh_core::prelude::*;
use sandhill_proto::{CellMapColumn, CellMapDescription, CellMapFingerprint};
use serde::{Deserialize, Serialize};

use crate::{layout::Panel, workbench::Workbench};
use cells::{MapView, Points, Values};
pub use fetch::Source;
use fetch::{Failure, Reader};
use gpu::{Look, Scene};

pub(crate) use ui::{pane as map_pane, tabs as map_tabs};

/// Up to this many cells, the colouring is read again after every run: a
/// run may change a column without changing what `cellmap_describe` says
/// of it. Past it, only when it says something new.
const ALWAYS_READ: u64 = 500_000;

/// The columns read last, kept so switching back is at once.
const KEPT_COLUMNS: usize = 4;

/// The map tabs of a window.
#[derive(Clone)]
pub struct Maps {
    tabs: Signal<Vec<Map>>,
    /// The data explorer's: which of its tabs or these is shown.
    active: Signal<Option<u64>>,
    /// The data explorer's numbering, so a map and a table never share one.
    next: Signal<u64>,
    owner: Option<Owner>,
}

/// What a map can't show yet, or why it shows nothing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Status {
    /// Reading the object for the first time: its cells, when known.
    Reading(Option<u64>),
    /// The session is running code.
    Waiting,
    Ended,
    NoEmbedding,
    TooLarge(u64),
    Failed(String),
    Shown,
}

/// One map tab.
#[derive(Clone)]
pub(crate) struct Map(Rc<State>);

impl PartialEq for Map {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// The embedding and components the positions shown are of, and the
/// fingerprint they had.
#[derive(Clone, PartialEq)]
struct Shown {
    embedding: String,
    components: [u32; 2],
    fingerprint: CellMapFingerprint,
}

pub(crate) struct State {
    id: u64,
    source: Source,
    path: Vec<String>,
    project: Option<String>,
    /// Where the project keeps this map's view (`cellMaps`).
    key: String,
    description: Signal<Option<CellMapDescription>>,
    embedding: Signal<Option<String>>,
    components: Signal<[u32; 2]>,
    colour: Signal<Option<String>>,
    points: Signal<Option<Arc<Points>>>,
    values: Signal<Option<Arc<Values>>>,
    names: Signal<Option<Arc<Vec<Option<String>>>>>,
    /// A category's values whose cells are hidden, by label.
    hidden: Signal<BTreeSet<String>>,
    /// The legend's value under the pointer: every other cell dims.
    pointed: Signal<Option<u32>>,
    /// The colouring's column opened in the panel (its legend).
    legend: Signal<bool>,
    /// Where the map looks; `None` fits every cell.
    view: Signal<Option<MapView>>,
    /// Fit's short move: the view and dot size it moves from, and a
    /// number that changes with each move.
    motion: Signal<Option<(MapView, f64, u64)>>,
    /// The map's size in points.
    canvas: Signal<(f64, f64)>,
    /// The cell under the pointer and where the pointer is.
    hover: Signal<Option<(u32, (f64, f64))>>,
    status: Signal<Status>,
    /// Reading again while the map shows.
    loading: Signal<bool>,
    /// What the footer says beside the map: waiting, ended, a failure.
    note: Signal<Option<String>>,
    ended: Signal<bool>,
    closed: Cell<bool>,
    /// Each read's number: a newer one cancels the older.
    request: Cell<u64>,
    arranged: Cell<u64>,
    shown: RefCell<Option<Shown>>,
    /// The column the values are of, as it was described: the legend,
    /// the palette and the tooltip follow it, not `colour`, which changes
    /// at once when another column is picked.
    coloured: Signal<Option<CellMapColumn>>,
    kept: RefCell<Vec<(String, Arc<Values>)>>,
    scene: Arc<Scene>,
    /// Changes with the scene: asks the view for a frame.
    drawn: Signal<u64>,
    panel: Signal<bool>,
    query: Signal<String>,
    /// The map has the keyboard: its arrow keys and ⌘0 are bound.
    keys: Signal<bool>,
    /// No graphics card answered in time.
    no_gpu: Signal<bool>,
    saves: Cell<u64>,
    /// The fingerprint of the positions the kept view was saved with,
    /// until the first positions are read.
    saved_positions: Cell<Option<u64>>,
    detached: Signal<bool>,
    window: RefCell<Option<nsh_core::element::desktop::WindowRef>>,
    /// Wheel turns and pinches the map heard (the check aid's).
    wheels: Cell<u64>,
    pinches: Cell<u64>,
}

/// What the project keeps of a map (`cellMaps` → project → key).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    embedding: Option<String>,
    components: Option<[u32; 2]>,
    colour: Option<String>,
    hidden: Vec<String>,
    view: Option<[f64; 3]>,
    /// The fingerprint of the positions the view was saved with, in hex:
    /// a map reopened on other positions fits them instead (Q631).
    positions: Option<String>,
}

impl Maps {
    pub fn new(active: Signal<Option<u64>>, next: Signal<u64>) -> Self {
        Self {
            tabs: signal(Vec::new()),
            active,
            next,
            owner: None,
        }
    }

    /// The window's owner, under which the maps' signals live.
    pub fn owned_by(mut self, owner: Owner) -> Self {
        self.owner = Some(owner);
        self
    }

    pub fn is_empty(&self) -> bool {
        self.tabs.with(Vec::is_empty)
    }

    pub(crate) fn find(&self, id: u64) -> Option<Map> {
        self.tabs
            .with(|tabs| tabs.iter().find(|m| m.0.id == id).cloned())
    }

    pub fn has(&self, id: u64) -> bool {
        self.tabs
            .with_untracked(|tabs| tabs.iter().any(|m| m.0.id == id))
    }

    fn active_map(&self) -> Option<Map> {
        let id = self.active.get_untracked()?;
        self.tabs
            .with_untracked(|tabs| tabs.iter().find(|m| m.0.id == id).cloned())
    }

    /// Opens the map of the object at `path` in `source`, on `embedding`
    /// when given (an embedding's own row), or goes back to its open tab.
    pub fn open(
        &self,
        wb: &Workbench,
        source: Source,
        path: Vec<String>,
        embedding: Option<String>,
    ) {
        let session = matches!(source, Source::Session(_));
        if path.is_empty() || (session && !wb.trusted()) {
            return;
        }
        if let Some(map) = self.tabs.with_untracked(|tabs| {
            tabs.iter()
                .find(|m| m.0.source == source && m.0.path == path)
                .cloned()
        }) {
            self.active.set(Some(map.0.id));
            wb.layout.reveal(Panel::Editor);
            if let Some(name) = embedding
                && map.0.embedding.get_untracked().as_deref() != Some(&name)
            {
                map.set_embedding(wb, name, [1, 2]);
            }
            return;
        }
        self.next.update(|id| *id += 1);
        let id = self.next.get_untracked();
        let language = match &source {
            Source::Session(s) => wb.bottom.console.language_of(s).unwrap_or_default(),
            Source::MadeUp(n) => format!("made-up {n}"),
        };
        let key = format!("{}:{}", language.to_lowercase(), path.join("\u{1f}"));
        let project = wb.project_path();
        let kept = project
            .as_deref()
            .and_then(|p| read_kept(p, &key))
            .unwrap_or_default();
        let saved_positions = kept.saved_positions();
        let make = || {
            Map(Rc::new(State {
                id,
                source,
                path,
                project,
                key,
                description: signal(None),
                embedding: signal(embedding.or(kept.embedding)),
                components: signal(kept.components.unwrap_or([1, 2])),
                colour: signal(kept.colour),
                points: signal(None),
                values: signal(None),
                names: signal(None),
                hidden: signal(kept.hidden.into_iter().collect()),
                pointed: signal(None),
                legend: signal(true),
                view: signal(kept.view.map(|[cx, cy, scale]| MapView { cx, cy, scale })),
                motion: signal(None),
                canvas: signal((0.0, 0.0)),
                hover: signal(None),
                status: signal(Status::Reading(None)),
                loading: signal(false),
                note: signal(None),
                ended: signal(false),
                closed: Cell::new(false),
                request: Cell::new(0),
                arranged: Cell::new(0),
                shown: RefCell::new(None),
                coloured: signal(None),
                kept: RefCell::new(Vec::new()),
                scene: Scene::new(),
                drawn: signal(0),
                // Shown when a map opens; its button only folds it (no new
                // setting: the plan, 5.10).
                panel: signal(true),
                query: signal(String::new()),
                keys: signal(false),
                no_gpu: signal(false),
                saves: Cell::new(0),
                saved_positions: Cell::new(saved_positions),
                detached: signal(false),
                window: RefCell::new(None),
                wheels: Cell::new(0),
                pinches: Cell::new(0),
            }))
        };
        let map = match &self.owner {
            Some(owner) => owner.run(make),
            None => make(),
        };
        batch(|| {
            self.tabs.update(|tabs| tabs.push(map.clone()));
            self.active.set(Some(id));
            wb.layout.reveal(Panel::Editor);
        });
        map.load(wb, true);
    }

    /// Closes map `id`; false when it isn't a map. The tab shown moves to
    /// the one before, as a table's does.
    pub fn close(&self, id: u64) -> bool {
        let mut closed = false;
        batch(|| {
            self.tabs.update(|tabs| {
                if let Some(index) = tabs.iter().position(|m| m.0.id == id) {
                    let map = tabs.remove(index);
                    map.closing();
                    closed = true;
                    if self.active.get_untracked() == Some(id) {
                        self.active
                            .set(tabs.get(index.saturating_sub(1)).map(|m| m.0.id));
                    }
                }
            });
        });
        closed
    }

    pub fn close_all(&self) {
        for map in self.tabs.get_untracked() {
            map.closing();
        }
        self.tabs.set(Vec::new());
    }

    /// After a run in `session`: each of its maps looks whether its object
    /// changed.
    pub fn finished(&self, wb: &Workbench, session: &str) {
        for map in self.of(session) {
            map.load(wb, false);
        }
    }

    /// `session` ended: its maps stay as they are, saying so.
    pub fn ended(&self, session: &str) {
        for map in self.of(session) {
            let s = &map.0;
            s.ended.set(true);
            s.request.set(s.request.get() + 1);
            s.loading.set(false);
            if s.points.with_untracked(Option::is_some) {
                s.note.set(Some("The session has ended".into()));
            } else {
                s.status.set(Status::Ended);
            }
        }
    }

    fn of(&self, session: &str) -> Vec<Map> {
        self.tabs.with_untracked(|tabs| {
            tabs.iter()
                .filter(|m| matches!(&m.0.source, Source::Session(s) if s == session))
                .cloned()
                .collect()
        })
    }
}

impl Map {
    /// The object's name, as Variables shows it.
    fn name(&self) -> String {
        match &self.0.source {
            Source::MadeUp(_) => format!("{} (made up)", self.0.path.join(".")),
            Source::Session(_) => self.0.path.join("."),
        }
    }

    /// The tab's title: "adata · UMAP".
    fn title(&self) -> String {
        match self.0.embedding.get() {
            Some(e) => format!("{} · {}", self.name(), cells::embedding_said(&e)),
            None => self.name(),
        }
    }

    fn closing(&self) {
        let s = &self.0;
        s.closed.set(true);
        // An unfinished read stops at its next piece and lets it go.
        s.request.set(s.request.get() + 1);
        if let Some(window) = s.window.borrow_mut().take() {
            window.close();
        }
        s.detached.set(false);
    }

    fn show_here(&self) {
        if let Some(window) = self.0.window.borrow_mut().take() {
            window.close();
        }
        self.0.detached.set(false);
    }

    fn reader(&self, wb: &Workbench, request: u64) -> Reader {
        let state = Rc::downgrade(&self.0);
        Reader {
            daemon: wb.daemon(),
            source: self.0.source.clone(),
            path: self.0.path.clone(),
            current: Box::new(move || {
                state
                    .upgrade()
                    .is_some_and(|s| s.request.get() == request && !s.closed.get())
            }),
        }
    }

    fn current(&self, request: u64) -> bool {
        self.0.request.get() == request && !self.0.closed.get()
    }

    /// Looks at the object again and reads what changed: its positions
    /// when its fingerprint did or another embedding is wanted, the
    /// colouring when its column did. `all` reads everything (Read Again).
    pub(crate) fn load(&self, wb: &Workbench, all: bool) {
        let s = &self.0;
        if s.ended.get_untracked() || s.closed.get() {
            return;
        }
        let request = s.request.get() + 1;
        s.request.set(request);
        let reader = self.reader(wb, request);
        let map = self.clone();
        wb.task(async move {
            let result = map.read(&reader, request, all).await;
            if !map.current(request) {
                return;
            }
            let s = &map.0;
            s.loading.set(false);
            match result {
                Ok(()) => s.note.set(None),
                Err(Failure::Cancelled) => {}
                Err(failure) => {
                    let (blocking, note) = match failure {
                        Failure::Busy => (Status::Waiting, "Waiting for the session".to_string()),
                        Failure::Other(why) => (
                            Status::Failed(why.clone()),
                            format!("Could not read the object again: {why}"),
                        ),
                        Failure::Cancelled => unreachable!(),
                    };
                    if s.points.with_untracked(Option::is_some) {
                        s.note.set(Some(note));
                    } else {
                        s.status.set(blocking);
                    }
                }
            }
        });
    }

    async fn read(&self, reader: &Reader, request: u64, all: bool) -> Result<(), Failure> {
        let s = &self.0;
        let showing = s.points.with_untracked(Option::is_some);
        if showing {
            s.loading.set(true);
        } else if !matches!(s.status.get_untracked(), Status::Reading(_)) {
            s.status.set(Status::Reading(None));
        }
        let description = reader.describe().await?;
        if !self.current(request) {
            return Err(Failure::Cancelled);
        }
        if description.too_large {
            s.status.set(Status::TooLarge(description.cells));
            s.description.set(Some(description));
            return Ok(());
        }
        let names: Vec<&str> = description
            .embeddings
            .iter()
            .map(|e| e.name.as_str())
            .collect();
        let wanted = s.embedding.get_untracked();
        let embedding = wanted
            .filter(|w| names.contains(&w.as_str()))
            .or_else(|| cells::default_embedding(names.iter().copied()).map(str::to_string));
        let Some(embedding) = embedding else {
            batch(|| {
                s.description.set(Some(description));
                s.points.set(None);
                s.status.set(Status::NoEmbedding);
            });
            *s.shown.borrow_mut() = None;
            return Ok(());
        };
        let entry = description
            .embeddings
            .iter()
            .find(|e| e.name == embedding)
            .cloned()
            .ok_or_else(|| Failure::Other("the embedding went".into()))?;
        let mut components = s.components.get_untracked();
        if components[0] == components[1]
            || components.iter().any(|&c| c == 0 || c > entry.components)
        {
            components = [1, 2];
        }
        let column_names = || {
            description
                .columns
                .iter()
                .map(|c| (c.name.as_str(), c.kind))
        };
        let colour = s
            .colour
            .get_untracked()
            .filter(|c| description.columns.iter().any(|col| &col.name == c))
            .or_else(|| cells::default_colour(column_names()).map(str::to_string));
        let column = colour.as_ref().and_then(|c| {
            description
                .columns
                .iter()
                .find(|col| &col.name == c)
                .cloned()
        });
        let wanted = Shown {
            embedding: embedding.clone(),
            components,
            fingerprint: entry.fingerprint.clone(),
        };
        let moved = positions_changed(s.shown.borrow().as_ref(), &wanted, all);
        let colour_changed = s.colour.get_untracked() != colour;
        batch(|| {
            s.description.set(Some(description.clone()));
            s.embedding.set(Some(embedding.clone()));
            s.components.set(components);
            if colour_changed {
                s.colour.set(colour.clone());
                s.hidden.set(BTreeSet::new());
                s.pointed.set(None);
            }
        });
        let progress = |_: u64, _: u64| {};
        if moved {
            if !showing {
                s.status.set(Status::Reading(Some(description.cells)));
            }
            let points = reader.points(&embedding, components, &progress).await?;
            if !self.current(request) {
                return Err(Failure::Cancelled);
            }
            // The positions the view was of: those shown, or, for a map just
            // reopened, those its kept view was saved with.
            let saved = s.saved_positions.take();
            let before = s
                .points
                .with_untracked(|shown| shown.as_ref().map(|p| p.fingerprint))
                .or(saved);
            let refit = fits_again(before, &points);
            batch(|| {
                if refit {
                    s.view.set(None);
                    s.motion.set(None);
                }
                s.points.set(Some(points));
                s.hover.set(None);
            });
            *s.shown.borrow_mut() = Some(wanted);
            s.kept.borrow_mut().clear();
            s.names.set(None);
        } else {
            // A run may have changed any column.
            s.kept.borrow_mut().clear();
        }
        // The colouring.
        let recolour = moved
            || colour_changed
            || s.coloured.with_untracked(|read| {
                colouring_changed(read.as_ref(), column.as_ref(), description.cells)
            });
        if recolour {
            match (&colour, &column) {
                (Some(name), Some(column)) => {
                    let values = reader.values(name, &progress).await?;
                    if !self.current(request) {
                        return Err(Failure::Cancelled);
                    }
                    self.keep(name, values.clone());
                    batch(|| {
                        s.values.set(Some(values));
                        s.coloured.set(Some(column.clone()));
                    });
                }
                _ => batch(|| {
                    s.values.set(None);
                    s.coloured.set(None);
                }),
            }
        }
        if moved || recolour {
            self.arrange().await;
        }
        if !self.current(request) {
            return Err(Failure::Cancelled);
        }
        s.status.set(Status::Shown);
        s.loading.set(false);
        self.save_soon();
        // The cells' names, for the tooltip; it says each cell's number
        // until they come.
        if s.names.with_untracked(Option::is_none) {
            match reader.names().await {
                Ok(names) if self.current(request) => s.names.set(Some(names)),
                Ok(_) | Err(Failure::Cancelled) => return Err(Failure::Cancelled),
                // Without names the tooltip keeps the numbers.
                Err(_) => {}
            }
        }
        Ok(())
    }

    fn keep(&self, name: &str, values: Arc<Values>) {
        let mut kept = self.0.kept.borrow_mut();
        kept.retain(|(n, _)| n != name);
        kept.push((name.to_string(), values));
        if kept.len() > KEPT_COLUMNS {
            kept.remove(0);
        }
    }

    /// Puts the dots in drawing order with their palette keys, off the
    /// main thread, and gives them to the graphics card.
    async fn arrange(&self) {
        let s = &self.0;
        let Some(points) = s.points.get_untracked() else {
            return;
        };
        let values = s.values.get_untracked();
        let turn = s.arranged.get() + 1;
        s.arranged.set(turn);
        let order = crate::daemon::runtime()
            .spawn_blocking(move || cells::drawn(&points, values.as_deref()))
            .await;
        if s.arranged.get() != turn {
            return;
        }
        if let Ok((xy, keys)) = order {
            s.scene.set_dots(xy, keys);
            s.drawn.update(|n| *n += 1);
        }
    }

    /// Shows embedding `name`'s components `components`.
    fn set_embedding(&self, wb: &Workbench, name: String, components: [u32; 2]) {
        let s = &self.0;
        batch(|| {
            s.embedding.set(Some(name));
            s.components.set(components);
            s.view.set(None);
            s.motion.set(None);
        });
        self.load(wb, false);
    }

    /// Colours the cells by column `name`: at once when it was read
    /// lately, else once the session has sent it.
    fn set_colour(&self, wb: &Workbench, name: &str) {
        let s = &self.0;
        if s.colour.get_untracked().as_deref() == Some(name) {
            s.legend.update(|open| *open = !*open);
            return;
        }
        let kept = s
            .kept
            .borrow()
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone());
        let column = s.description.with_untracked(|d| {
            d.as_ref()
                .and_then(|d| d.columns.iter().find(|c| c.name == name).cloned())
        });
        batch(|| {
            s.colour.set(Some(name.to_string()));
            s.hidden.set(BTreeSet::new());
            s.pointed.set(None);
            s.legend.set(true);
        });
        match kept {
            Some(values) => {
                batch(|| {
                    s.values.set(Some(values));
                    s.coloured.set(column);
                });
                let map = self.clone();
                wb.task(async move { map.arrange().await });
                self.save_soon();
            }
            None => self.load(wb, false),
        }
    }

    /// The scale at which every cell shows, and the view now.
    fn fitted(&self, tracked: bool) -> Option<(MapView, MapView)> {
        let s = &self.0;
        let (canvas, bounds, view) = if tracked {
            (
                s.canvas.get(),
                s.points.with(|p| p.as_ref().map(|p| p.bounds))?,
                s.view.get(),
            )
        } else {
            (
                s.canvas.get_untracked(),
                s.points.with_untracked(|p| p.as_ref().map(|p| p.bounds))?,
                s.view.get_untracked(),
            )
        };
        if canvas.0 < 1.0 || canvas.1 < 1.0 {
            return None;
        }
        let fit = MapView::fit(bounds, canvas);
        Some((fit, view.unwrap_or(fit)))
    }

    /// What the renderer is told: where to look, the dots' size and
    /// opacity, and Fit's move.
    fn look(&self) -> Option<Look> {
        let s = &self.0;
        let (fit, view) = self.fitted(true)?;
        let n = s.points.with(|p| p.as_ref().map_or(0, |p| p.drawn()));
        let (dot, alpha) = cells::dots(n, view.scale / fit.scale);
        let motion = s.motion.get();
        Some(Look {
            view,
            dot,
            alpha,
            from: motion.map(|(m, d, _)| (m, d)),
            motion: motion.map_or(0, |(_, _, n)| n),
        })
    }

    /// Fit (⌘0): every cell again, moving there for about 0.2 seconds.
    pub(crate) fn fit(&self) {
        let s = &self.0;
        let Some((fit, now)) = self.fitted(false) else {
            return;
        };
        if s.view.get_untracked().is_none() {
            return;
        }
        let n = s
            .points
            .with_untracked(|p| p.as_ref().map_or(0, |p| p.drawn()));
        let (dot, _) = cells::dots(n, now.scale / fit.scale);
        batch(|| {
            if crate::look::motion::moves() {
                let number = s.motion.get_untracked().map_or(0, |(_, _, k)| k) + 1;
                s.motion.set(Some((now, dot, number)));
            }
            s.view.set(None);
            s.hover.set(None);
        });
        self.save_soon();
    }

    /// Zoomed by `factor` about `at` (points from the map's top left).
    fn zoom(&self, factor: f64, at: (f64, f64)) {
        let s = &self.0;
        let Some((fit, now)) = self.fitted(false) else {
            return;
        };
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let canvas = s.canvas.get_untracked();
        batch(|| {
            s.view
                .set(Some(now.zoom_about(factor, at, canvas, fit.scale)));
            s.hover.set(None);
        });
        self.save_soon();
    }

    /// Moved so the map follows the fingers by `dx`, `dy` points.
    fn pan(&self, dx: f64, dy: f64) {
        let Some((_, now)) = self.fitted(false) else {
            return;
        };
        self.pan_from(now, dx, dy);
    }

    fn pan_from(&self, from: MapView, dx: f64, dy: f64) {
        let s = &self.0;
        batch(|| {
            s.view.set(Some(from.pan(dx, dy)));
            s.hover.set(None);
        });
        self.save_soon();
    }

    /// The cell nearest the pointer at `at`, within a few points, among
    /// those shown.
    fn point_at(&self, at: (f64, f64)) {
        let s = &self.0;
        let found = (|| {
            let (fit, view) = self.fitted(false)?;
            let points = s.points.get_untracked()?;
            let canvas = s.canvas.get_untracked();
            let (dot, _) = cells::dots(points.drawn(), view.scale / fit.scale);
            let reach = (dot / 2.0 + 4.0) / view.scale;
            let values = s.values.get_untracked();
            let hidden = s.hidden.get_untracked();
            let shown = |cell: u32| match values.as_deref() {
                Some(Values::Category(c)) if !hidden.is_empty() => {
                    match c.codes.get(cell as usize) {
                        Some(&code) if code >= 0 => !hidden.contains(&c.labels[code as usize]),
                        _ => true,
                    }
                }
                _ => true,
            };
            points
                .grid
                .nearest(&points.xy, view.to_map(at, canvas), reach, shown)
        })();
        let next = found.map(|cell| (cell, at));
        if s.hover.get_untracked() != next {
            s.hover.set(next);
        }
    }

    /// The tooltip's words for `cell`: its name (or number) and its value.
    fn said(&self, cell: u32) -> (String, Option<String>) {
        let s = &self.0;
        let name = s
            .names
            .with_untracked(|n| {
                n.as_ref()
                    .and_then(|n| n.get(cell as usize).cloned().flatten())
            })
            .unwrap_or_else(|| {
                format!("Cell {}", crate::images::mix::grouped(u64::from(cell) + 1))
            });
        let value = s
            .values
            .with_untracked(|v| v.as_ref().and_then(|v| v.said(cell as usize)));
        (name, value)
    }

    /// Keeps the map's view for the project a moment after it settles.
    fn save_soon(&self) {
        let s = &self.0;
        let Some(project) = s.project.clone() else {
            return;
        };
        let turn = s.saves.get() + 1;
        s.saves.set(turn);
        let state = Rc::downgrade(&self.0);
        set_timeout(Duration::from_millis(400), move || {
            let Some(s) = state.upgrade() else { return };
            if s.saves.get() != turn || s.closed.get() {
                return;
            }
            write_kept(
                &project,
                &s.key,
                &Kept::of(&s),
                crate::settings::save_side_preference,
            );
        });
    }

    /// Saves what the project keeps of the map at once, even under the
    /// check aid, which otherwise saves nothing (`cellmap keep`).
    pub(crate) fn keep_now(&self) -> Result<(), String> {
        let s = &self.0;
        let project = s.project.clone().ok_or("no project is open")?;
        write_kept(
            &project,
            &s.key,
            &Kept::of(s),
            crate::settings::save_side_preference_for_check,
        );
        Ok(())
    }
}

impl Kept {
    /// What the project keeps of the map `s` now.
    fn of(s: &State) -> Kept {
        let positions = s
            .points
            .with_untracked(|p| p.as_ref().map(|p| p.fingerprint))
            .or(s.saved_positions.get());
        Kept {
            embedding: s.embedding.get_untracked(),
            components: Some(s.components.get_untracked()),
            colour: s.colour.get_untracked(),
            hidden: s.hidden.get_untracked().into_iter().collect(),
            view: s.view.get_untracked().map(|v| [v.cx, v.cy, v.scale]),
            positions: positions.map(|f| format!("{f:016x}")),
        }
    }

    /// The fingerprint of the positions the view was saved with; none for
    /// a view saved before it was kept.
    fn saved_positions(&self) -> Option<u64> {
        u64::from_str_radix(self.positions.as_deref()?, 16).ok()
    }
}

/// Whether the positions are read again: Read Again (`all`), another
/// embedding or components, or the same with another fingerprint (the
/// object changed in a run).
fn positions_changed(shown: Option<&Shown>, wanted: &Shown, all: bool) -> bool {
    all || shown != Some(wanted)
}

/// Whether a map fits every cell again on getting `read`, `before` being
/// the fingerprint of the positions its view was of: those it showed, or,
/// for a map just reopened, those its kept view was saved with. Positions
/// changed in any way fit, whatever the zoom was; the same positions keep
/// the view (Juanjose, Q630). A reopened map whose view was saved without
/// a fingerprint fits too (Juanjose, Q631).
fn fits_again(before: Option<u64>, read: &Points) -> bool {
    before != Some(read.fingerprint)
}

/// Whether the colouring's column is read again after a run: when what
/// `cellmap_describe` says of it changed, and always for an object of up
/// to [`ALWAYS_READ`] cells, as a run may change values without that.
fn colouring_changed(
    read: Option<&CellMapColumn>,
    now: Option<&CellMapColumn>,
    cells: u64,
) -> bool {
    read != now || cells <= ALWAYS_READ
}

fn read_kept(project: &str, key: &str) -> Option<Kept> {
    serde_json::from_value(crate::settings::side_preference("cellMaps")[project][key].clone()).ok()
}

fn write_kept(project: &str, key: &str, kept: &Kept, save: fn(&str, serde_json::Value)) {
    use serde_json::{Value, json};
    let mut all = crate::settings::side_preference("cellMaps");
    if !all.is_object() {
        all = json!({});
    }
    if !all[project].is_object() {
        all[project] = json!({});
    }
    if let Some(maps) = all[project].as_object_mut() {
        maps.insert(
            key.into(),
            serde_json::to_value(kept).unwrap_or(Value::Null),
        );
    }
    save("cellMaps", all);
}

/// The palette the dots' keys point into, for the colouring `values`
/// (`given`: the object's own colours), with hidden values see-through and
/// all but the `pointed` value dimmed.
fn palette(
    values: Option<&Values>,
    given: Option<&[String]>,
    hidden: &BTreeSet<String>,
    pointed: Option<u32>,
    dark: bool,
) -> Vec<colour::Colour> {
    /// What a dimmed value keeps of its opacity.
    const DIM: f32 = 0.12;
    match values {
        None => colour::categories(1, None, dark)[..1].to_vec(),
        Some(Values::Category(c)) => {
            let mut colours = colour::categories(c.labels.len(), given, dark);
            for (i, colour) in colours.iter_mut().enumerate() {
                let label = c.labels.get(i);
                if label.is_some_and(|l| hidden.contains(l)) {
                    colour[3] = 0.0;
                } else if pointed.is_some_and(|p| p as usize != i) {
                    colour[3] *= DIM;
                }
            }
            colours
        }
        Some(Values::Number(_)) => colour::scale(cells::STEPS, dark),
    }
}

/// Each value's count and colour, for a category's legend.
fn legend_of(
    values: &Values,
    given: Option<&[String]>,
    dark: bool,
) -> Vec<(String, u64, colour::Colour)> {
    match values {
        Values::Category(c) => {
            let colours = colour::categories(c.labels.len(), given, dark);
            c.labels
                .iter()
                .zip(&c.counts)
                .zip(colours)
                .map(|((l, n), c)| (l.clone(), *n, c))
                .collect()
        }
        Values::Number(_) => Vec::new(),
    }
}

/// Each map's kept view, by key, for the tests.
#[cfg(test)]
fn kept_round_trip(kept: &Kept) -> Option<Kept> {
    serde_json::from_value(serde_json::to_value(kept).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::CellMapColumnKind;

    #[test]
    fn a_maps_view_is_kept_as_json() {
        let kept = Kept {
            embedding: Some("X_umap".into()),
            components: Some([2, 3]),
            colour: Some("leiden".into()),
            hidden: vec!["3".into()],
            view: Some([1.0, -2.0, 30.0]),
            positions: Some(format!("{:016x}", u64::MAX - 7)),
        };
        assert_eq!(kept_round_trip(&kept), Some(kept.clone()));
        assert_eq!(kept.saved_positions(), Some(u64::MAX - 7));
        // Older or partial entries read with what they have.
        let partial: Kept = serde_json::from_str(r#"{"colour":"cell_type"}"#).unwrap();
        assert_eq!(partial.colour.as_deref(), Some("cell_type"));
        assert_eq!(partial.view, None);
    }

    /// An object as `cellmap_describe` says it: its kind, cells, embeddings
    /// (name, components, sample hash) and columns.
    fn described(
        kind: sandhill_proto::CellMapObject,
        cells: u64,
        embeddings: &[(&str, u32, &str)],
        columns: &[(&str, CellMapColumnKind, u64)],
    ) -> CellMapDescription {
        CellMapDescription {
            kind,
            cells,
            too_large: false,
            embeddings: embeddings
                .iter()
                .map(
                    |(name, components, hash)| sandhill_proto::CellMapEmbedding {
                        name: name.to_string(),
                        components: *components,
                        fingerprint: CellMapFingerprint {
                            cells,
                            shape: [cells, u64::from(*components)],
                            sample_hash: hash.to_string(),
                        },
                    },
                )
                .collect(),
            columns: columns
                .iter()
                .map(|(name, kind, values)| CellMapColumn {
                    name: name.to_string(),
                    kind: *kind,
                    values: *values,
                    colors: None,
                })
                .collect(),
            has_genes: true,
        }
    }

    #[test]
    fn a_map_reads_again_only_what_a_run_changed_for_each_kind_of_object() {
        use CellMapColumnKind::{Category, Number};
        use sandhill_proto::CellMapObject::{AnnData, Seurat, SingleCellExperiment};
        // Each kind as its own tools name things, and the map it opens on.
        let objects = [
            (
                described(
                    AnnData,
                    2_638,
                    &[("X_pca", 50, "a1"), ("X_umap", 2, "a2")],
                    &[("n_genes", Number, 2_638), ("leiden", Category, 8)],
                ),
                "X_umap",
                "leiden",
            ),
            (
                described(
                    Seurat,
                    2_638,
                    &[("pca", 50, "s1"), ("umap", 2, "s2")],
                    &[
                        ("nCount_RNA", Number, 2_638),
                        ("seurat_clusters", Category, 9),
                    ],
                ),
                "umap",
                "seurat_clusters",
            ),
            (
                described(
                    SingleCellExperiment,
                    2_000_000,
                    &[("PCA", 50, "e1"), ("TSNE", 2, "e2")],
                    &[("sum", Number, 2_000_000), ("label", Category, 12)],
                ),
                "TSNE",
                "label",
            ),
        ];
        for (d, embedding, colour) in objects {
            let names = d.embeddings.iter().map(|e| e.name.as_str());
            assert_eq!(cells::default_embedding(names), Some(embedding));
            let columns = d.columns.iter().map(|c| (c.name.as_str(), c.kind));
            assert_eq!(cells::default_colour(columns), Some(colour));
            let entry = d.embeddings.iter().find(|e| e.name == embedding).unwrap();
            let shown = Shown {
                embedding: embedding.into(),
                components: [1, 2],
                fingerprint: entry.fingerprint.clone(),
            };
            // A run that left the embedding alone: nothing to read but
            // Read Again's.
            assert!(!positions_changed(Some(&shown), &shown.clone(), false));
            assert!(positions_changed(Some(&shown), &shown.clone(), true));
            // UMAP run again: the sampled positions differ.
            let mut again = shown.clone();
            again.fingerprint.sample_hash.push('*');
            assert!(positions_changed(Some(&shown), &again, false));
            // Fewer cells after a filter.
            let mut fewer = shown.clone();
            fewer.fingerprint.cells -= 10;
            assert!(positions_changed(Some(&shown), &fewer, false));
            // Other components, or nothing shown yet.
            let other = Shown {
                components: [2, 3],
                ..shown.clone()
            };
            assert!(positions_changed(Some(&shown), &other, false));
            assert!(positions_changed(None, &shown, false));
            // The colouring: read again when its column says something new
            // (a clustering run again into more clusters), and after every
            // run for a small object.
            let column = d.columns.iter().find(|c| c.name == colour).unwrap();
            let mut reclustered = column.clone();
            reclustered.values += 3;
            assert!(colouring_changed(Some(column), Some(&reclustered), d.cells));
            assert_eq!(
                colouring_changed(Some(column), Some(column), d.cells),
                d.cells <= ALWAYS_READ
            );
            assert!(colouring_changed(None, Some(column), d.cells));
        }
    }

    #[test]
    fn a_map_fits_again_whenever_its_positions_change() {
        use CellMapColumnKind::{Category, Number};
        // Made-up human cells: two in place, one without a position.
        let umap = |dx: f32| Points::new(vec![[-4.0 + dx, 3.0], [6.0 + dx, -2.0], [f32::NAN; 2]]);
        let shown = Some(umap(0.0).fingerprint);
        // A UMAP run again, under the same name and for as many cells,
        // even one that moved them a little: the whole new layout, whatever
        // the zoom was (Juanjose, Q630).
        assert!(fits_again(shown, &umap(0.5)));
        assert!(fits_again(shown, &umap(50.0)));
        // Fewer cells after a filter, or another embedding read.
        assert!(fits_again(shown, &Points::new(vec![[-4.0, 3.0]])));
        // Read Again, or a run that left every position as it was.
        assert!(!fits_again(shown, &umap(0.0)));

        // A new column, or a category's values renamed: the embedding's
        // fingerprint is the same, so its positions are not read again and
        // the view is not touched.
        let before = described(
            sandhill_proto::CellMapObject::AnnData,
            2_638,
            &[("X_umap", 2, "a2")],
            &[("leiden", Category, 8)],
        );
        let after = described(
            sandhill_proto::CellMapObject::AnnData,
            2_638,
            &[("X_umap", 2, "a2")],
            &[("leiden", Category, 9), ("n_genes", Number, 2_638)],
        );
        let shown_of = |d: &CellMapDescription| Shown {
            embedding: "X_umap".into(),
            components: [1, 2],
            fingerprint: d.embeddings[0].fingerprint.clone(),
        };
        assert!(!positions_changed(
            Some(&shown_of(&before)),
            &shown_of(&after),
            false
        ));
    }

    #[test]
    fn a_reopened_map_keeps_its_saved_view_only_for_the_same_positions() {
        // Made-up human cells, as a project kept their map: zoomed in, with
        // the fingerprint of the positions it was saved with.
        let umap = |dx: f32| Points::new(vec![[-4.0 + dx, 3.0], [6.0 + dx, -2.0], [f32::NAN; 2]]);
        let zoomed = Some([1.0, 2.5, 120.0]);
        let kept = Kept {
            view: zoomed,
            positions: Some(format!("{:016x}", umap(0.0).fingerprint)),
            ..Kept::default()
        };
        let reopened = kept_round_trip(&kept).unwrap();
        assert_eq!(reopened.view, zoomed);
        let saved = reopened.saved_positions();
        // The same positions on reopening: the saved view is kept.
        assert!(!fits_again(saved, &umap(0.0)));
        // A UMAP run again while the map was closed: every cell fits
        // (Juanjose, Q631).
        assert!(fits_again(saved, &umap(0.5)));
        assert!(fits_again(saved, &Points::new(vec![[-4.0, 3.0]])));
        // A view saved before fingerprints were kept: it fits.
        let older: Kept = serde_json::from_str(r#"{"view":[1.0,2.5,120.0]}"#).unwrap();
        assert_eq!(older.view, zoomed);
        assert_eq!(older.saved_positions(), None);
        assert!(fits_again(older.saved_positions(), &umap(0.0)));
        // A fingerprint that cannot be read counts as none.
        let garbled = Kept {
            positions: Some("not hex".into()),
            ..kept
        };
        assert!(fits_again(garbled.saved_positions(), &umap(0.0)));
    }

    #[test]
    fn positions_fingerprints_tell_any_move_apart_and_stay_the_same() {
        let xy = vec![[-4.0, 3.0], [6.0, -2.0], [f32::NAN; 2]];
        assert_eq!(
            super::cells::fingerprint(&xy),
            super::cells::fingerprint(&xy.clone())
        );
        // Saved with a view, so the same in every run of Sandhill.
        assert_eq!(
            format!("{:016x}", super::cells::fingerprint(&xy)),
            "19149cfdee808f42"
        );
        let mut moved = xy.clone();
        moved[1][0] += 1e-3;
        assert_ne!(
            super::cells::fingerprint(&xy),
            super::cells::fingerprint(&moved)
        );
        let mut swapped = xy.clone();
        swapped.swap(0, 1);
        assert_ne!(
            super::cells::fingerprint(&xy),
            super::cells::fingerprint(&swapped)
        );
        assert_ne!(
            super::cells::fingerprint(&xy),
            super::cells::fingerprint(&xy[..2])
        );
    }

    #[test]
    fn hidden_values_go_and_the_pointed_one_stands_out() {
        let n = 2_638;
        let (kind, bytes) = made_up::values(n, "cell_type").unwrap();
        assert_eq!(kind, CellMapColumnKind::Category);
        let values = Values::decode(&bytes, n as u64, kind).unwrap();
        let Values::Category(c) = &values else {
            panic!("a category")
        };
        let nk = c.labels.iter().position(|l| l == "NK cells").unwrap();
        let hidden: BTreeSet<String> = ["NK cells".to_string()].into();
        let p = palette(Some(&values), None, &hidden, None, false);
        assert_eq!(p.len(), c.labels.len() + 1, "and one for missing values");
        assert_eq!(p[nk][3], 0.0);
        assert!(p.iter().enumerate().all(|(i, c)| i == nk || c[3] > 0.5));
        let pointed = palette(Some(&values), None, &BTreeSet::new(), Some(0), false);
        assert!(pointed[0][3] > 0.9 && pointed[1][3] < 0.2);
        let legend = legend_of(&values, None, true);
        assert_eq!(legend.iter().map(|l| l.1).sum::<u64>(), n as u64);
        // Numbers: the scale and one for missing.
        let (kind, bytes) = made_up::values(n, "pct_counts_mt").unwrap();
        let numbers = Values::decode(&bytes, n as u64, kind).unwrap();
        let scale = palette(Some(&numbers), None, &BTreeSet::new(), None, true);
        assert_eq!(scale.len(), cells::STEPS as usize + 1);
    }

    mod fitting {
        use super::super::cells::MapView;
        use super::*;
        use proptest::prelude::*;

        /// Positions as an embedding gives them: most placed, a few without
        /// one (NaN), at any scale.
        fn positions() -> impl Strategy<Value = Vec<[f32; 2]>> {
            let placed = (-1e4f32..1e4, -1e4f32..1e4).prop_map(|(x, y)| [x, y]);
            let cell = prop_oneof![9 => placed, 1 => Just([f32::NAN; 2])];
            prop::collection::vec(cell, 1..60)
        }

        /// A change a run can make: one cell moved by any amount, a cell
        /// gained or lost, a position lost.
        #[derive(Clone, Debug)]
        enum Change {
            Moved(prop::sample::Index, f32, f32),
            Gained([f32; 2]),
            Lost(prop::sample::Index),
            Unplaced(prop::sample::Index),
        }

        fn change() -> impl Strategy<Value = Change> {
            let shift = prop_oneof![-1e3f32..1e3, Just(1e-3f32), Just(-1e-3f32)];
            prop_oneof![
                (any::<prop::sample::Index>(), shift.clone(), shift)
                    .prop_filter("moved", |(_, dx, dy)| *dx != 0.0 || *dy != 0.0)
                    .prop_map(|(at, dx, dy)| Change::Moved(at, dx, dy)),
                (-1e4f32..1e4, -1e4f32..1e4).prop_map(|(x, y)| Change::Gained([x, y])),
                any::<prop::sample::Index>().prop_map(Change::Lost),
                any::<prop::sample::Index>().prop_map(Change::Unplaced),
            ]
        }

        fn changed(xy: &[[f32; 2]], change: &Change) -> Option<Vec<[f32; 2]>> {
            let mut xy = xy.to_vec();
            match change {
                Change::Moved(at, dx, dy) => {
                    let at = at.index(xy.len());
                    let p = &mut xy[at];
                    let moved = [p[0] + dx, p[1] + dy];
                    // Too small to change an f32 this large, or a cell
                    // without a position: nothing moved.
                    if moved == *p || p[0].is_nan() {
                        return None;
                    }
                    *p = moved;
                }
                Change::Gained(p) => xy.push(*p),
                Change::Lost(at) => {
                    xy.remove(at.index(xy.len()));
                }
                Change::Unplaced(at) => {
                    let at = at.index(xy.len());
                    let p = &mut xy[at];
                    if p[0].is_nan() {
                        return None;
                    }
                    *p = [f32::NAN; 2];
                }
            }
            Some(xy)
        }

        proptest! {
            /// Whenever the positions change, the view fits the whole new
            /// map; when nothing changes, the view stays (bc77716c,
            /// 94386249: a zoomed map went empty after a run moved it).
            #[test]
            fn a_map_fits_again_exactly_when_its_positions_change(
                xy in positions(),
                change in change(),
            ) {
                let shown = Some(Points::new(xy.clone()).fingerprint);
                prop_assert!(!fits_again(shown, &Points::new(xy.clone())));
                if let Some(moved) = changed(&xy, &change) {
                    prop_assert!(fits_again(shown, &Points::new(moved)), "{change:?}");
                }
            }

            /// And the view it fits shows every cell that has a position.
            #[test]
            fn the_fitted_view_shows_every_placed_cell(
                xy in positions(),
                size in (1.0..3000.0f64, 1.0..3000.0f64),
            ) {
                let points = Points::new(xy.clone());
                let view = MapView::fit(points.bounds, size);
                for [x, y] in xy.into_iter().filter(|p| p[0].is_finite()) {
                    let (sx, sy) = view.to_screen((f64::from(x), f64::from(y)), size);
                    let slack = 1e-6 * size.0.max(size.1);
                    prop_assert!((-slack..=size.0 + slack).contains(&sx), "{x} at {sx} of {}", size.0);
                    prop_assert!((-slack..=size.1 + slack).contains(&sy), "{y} at {sy} of {}", size.1);
                }
            }
        }
    }
}
