//! The cell map: a UMAP (or another embedding) of a single-cell object in
//! a session, drawn by the Mac's graphics card in a tab beside the
//! documents, as a table's tab is (`docs/design/done/cell-map-plan.md`, steps 1
//! to 4: the map, its colours by a column or a gene, picking cells,
//! [`picking`], and saving what it shows as a figure, [`saving`]).
//!
//! The tabs share the data explorer's row and its numbering
//! (`data::Explorer`): a map's tab and a table's tab are one list to the
//! window. A map reads its object through the daemon's quiet `cellmap_*`
//! calls ([`fetch`]), one after another in the order [`reads`] says, looks
//! again after each run in its session, and the project keeps its
//! embedding, colouring and zoom.

mod cells;
pub(crate) mod checks;
mod colour;
mod fetch;
mod genes;
mod gpu;
mod lasso;
mod made_up;
mod pick_ui;
mod picking;
mod reads;
mod saving;
mod saving_ui;
#[cfg(test)]
mod screen_tests;
mod ui;

use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use nsh_core::prelude::*;
use sandhill_proto::{CellMapColumnKind, CellMapDescription, CellMapMatrix, CellMapPlace};
use serde::{Deserialize, Serialize};

use crate::{layout::Panel, workbench::Workbench};
use cells::{MapView, Points, Values};
pub use fetch::Source;
use fetch::{Failure, Held, Names, Placed, Reader};
use genes::Genes;
use gpu::{Look, Scene};
use picking::Picking;
use reads::{Came, Colouring, Hold, Next, Reads, Refusal};

pub(crate) use ui::{pane as map_pane, tabs as map_tabs};

/// A gene of a larger object than this that took longer than [`LONG`] to
/// read isn't read again after every run: the map says that its colours
/// are from before the run, and Read Again reads them.
const ALWAYS_READ: u64 = 500_000;
const LONG: Duration = Duration::from_secs(1);

/// A read that takes longer than this is said to (a quick one would only
/// flicker).
const SAID_AFTER: Duration = Duration::from_millis(600);

/// How soon a busy session is asked again. The end of its run is heard at
/// once; this is for a session that was busy with something else.
const ASK_AGAIN: Duration = Duration::from_secs(3);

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

/// What the dots on the map are coloured by.
#[derive(Clone, Debug, PartialEq)]
struct Shade {
    colouring: Colouring,
    /// Its name as people know it: a column's, or a gene's symbol.
    said: String,
    /// The object's own colours for a category's values.
    colours: Option<Vec<String>>,
}

/// Something asked for that the map doesn't show yet, or can't.
#[derive(Clone, Debug, PartialEq)]
struct Pending {
    /// The colouring asked for; `None` for another embedding.
    colouring: Option<Colouring>,
    words: String,
    /// It won't come by itself.
    failed: bool,
    /// It may come at any moment, so the map doesn't speak of it yet.
    brief: bool,
}

/// A category's names to write on the map, each where the middle of its
/// cells is.
#[derive(Clone, PartialEq)]
struct Written {
    column: String,
    /// The hash of the values the names were read from.
    hash: String,
    names: Arc<Vec<(String, u64, Option<cells::Middle>)>>,
}

/// Values as they were read, and how long that took.
#[derive(Clone)]
struct Took {
    values: Held<Values>,
    time: Duration,
}

pub(crate) struct State {
    id: u64,
    source: Source,
    path: Vec<String>,
    project: Option<String>,
    /// Where the project keeps this map's view (`cellMaps`).
    key: String,
    description: Signal<Option<CellMapDescription>>,
    /// What to read next and what may be shown.
    reads: RefCell<Reads<Took>>,
    /// The reads are under way, one after another.
    reading: Cell<bool>,
    /// They have been for a moment ([`SAID_AFTER`]).
    lasting: Cell<bool>,
    /// What was read last, for the daemon to send only what changed.
    points_held: RefCell<Option<(CellMapPlace, Held<Points>)>>,
    values_held: RefCell<Option<(Colouring, Held<Values>)>>,
    names_held: RefCell<Option<Held<Names>>>,
    genes_held: RefCell<Option<Held<Genes>>>,
    /// The colouring the project kept, until the first picture.
    kept_colouring: RefCell<Option<Colouring>>,
    /// The embedding and components shown (before the first picture, those
    /// asked for).
    embedding: Signal<Option<String>>,
    components: Signal<[u32; 2]>,
    /// The picture: the cells' places, their values, and what those are of.
    /// All three change together, with the dots.
    points: Signal<Option<Arc<Points>>>,
    values: Signal<Option<Arc<Values>>>,
    coloured: Signal<Option<Shade>>,
    /// What was asked for and isn't shown.
    pending: Signal<Option<Pending>>,
    names: Signal<Option<Arc<Names>>>,
    /// The lasso and the cells picked with it.
    picking: Picking,
    /// The figures being drawn of it.
    saving: saving::Saving,
    /// The matrix genes are read from, and its genes' names.
    matrix: Signal<Option<CellMapMatrix>>,
    genes: Signal<Option<Arc<Genes>>>,
    /// The genes shown last, the newest first, and their names as said.
    recent: Signal<Vec<(Colouring, String)>>,
    /// Labels: a category's names are written on the map. It is the
    /// category shown last, so they stay while a gene colours the cells.
    labels: Signal<bool>,
    labelled: RefCell<Option<String>>,
    written: Signal<Option<Written>>,
    /// A category's values whose cells are hidden, by label.
    hidden: Signal<BTreeSet<String>>,
    /// The legend's value under the pointer: every other cell dims.
    pointed: Signal<Option<u32>>,
    /// The colouring's column or gene opened in the panel (its legend).
    legend: Signal<bool>,
    /// Where the map looks; `None` fits every cell.
    view: Signal<Option<MapView>>,
    /// Fit's short move: the view and dot size it moves from, and a
    /// number that changes with each move.
    motion: Signal<Option<(MapView, f64, u64)>>,
    /// Fit is moving there: the names on the map wait for it.
    moving: Signal<bool>,
    /// The map's size in points.
    canvas: Signal<(f64, f64)>,
    /// The cell under the pointer and where the pointer is.
    hover: Signal<Option<(u32, (f64, f64))>>,
    status: Signal<Status>,
    /// Reading again while the map shows.
    loading: Signal<bool>,
    /// Whether what shows is old because it couldn't be read again.
    trouble: Signal<bool>,
    /// What the footer says beside the map: waiting, ended, a failure.
    note: Signal<Option<String>>,
    ended: Signal<bool>,
    closed: Cell<bool>,
    /// Each picture's number: a newer one takes an older one's place.
    painting: Cell<u64>,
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
    /// The column it is coloured by, or the gene.
    colour: Option<String>,
    gene: Option<Colouring>,
    /// Where genes are read from.
    matrix: Option<CellMapMatrix>,
    /// Names are written on the map, and those of which column.
    labels: bool,
    labelled: Option<String>,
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
            Source::MadeUp(m) => format!("made-up {}", m.cells),
        };
        let key = format!("{}:{}", language.to_lowercase(), path.join("\u{1f}"));
        let project = wb.project_path();
        let kept = project
            .as_deref()
            .and_then(|p| read_kept(p, &key))
            .unwrap_or_default();
        let make = || {
            Map(Rc::new(State::new(
                id, source, path, project, key, embedding, kept,
            )))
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
        map.read_on(wb);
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
            map.look_again(wb, false);
        }
    }

    /// `run` ended with `status`: a map whose figure it drew opens it.
    pub fn run_ended(&self, wb: &Workbench, run: &str, status: &str) {
        for map in self.tabs.get_untracked() {
            map.figure_ended(wb, run, status);
        }
    }

    /// `session` ended: its maps stay as they are, saying so.
    pub fn ended(&self, session: &str) {
        for map in self.of(session) {
            map.session_ended();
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

impl State {
    fn new(
        id: u64,
        source: Source,
        path: Vec<String>,
        project: Option<String>,
        key: String,
        embedding: Option<String>,
        kept: Kept,
    ) -> Self {
        let saved_positions = kept.saved_positions();
        let colouring = kept.gene.or(kept.colour.map(Colouring::column));
        State {
            id,
            source,
            path,
            project,
            key,
            description: signal(None),
            reads: RefCell::default(),
            reading: Cell::new(false),
            lasting: Cell::new(false),
            points_held: RefCell::new(None),
            values_held: RefCell::new(None),
            names_held: RefCell::new(None),
            genes_held: RefCell::new(None),
            kept_colouring: RefCell::new(colouring),
            embedding: signal(embedding.or(kept.embedding)),
            components: signal(kept.components.unwrap_or([1, 2])),
            points: signal(None),
            values: signal(None),
            coloured: signal(None),
            pending: signal(None),
            names: signal(None),
            picking: Picking::new(),
            saving: saving::Saving::default(),
            matrix: signal(kept.matrix),
            genes: signal(None),
            recent: signal(Vec::new()),
            labels: signal(kept.labels),
            labelled: RefCell::new(kept.labelled),
            written: signal(None),
            hidden: signal(kept.hidden.into_iter().collect()),
            pointed: signal(None),
            legend: signal(true),
            view: signal(kept.view.map(|[cx, cy, scale]| MapView { cx, cy, scale })),
            motion: signal(None),
            moving: signal(false),
            canvas: signal((0.0, 0.0)),
            hover: signal(None),
            status: signal(Status::Reading(None)),
            loading: signal(false),
            trouble: signal(false),
            note: signal(None),
            ended: signal(false),
            closed: Cell::new(false),
            painting: Cell::new(0),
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
        }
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
        // An unfinished read stops at its next piece and lets it go.
        s.closed.set(true);
        s.picking.close_popups();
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

    /// Looks at the object again after a run, or for Read Again (`all`:
    /// also what takes long to read).
    pub(crate) fn look_again(&self, wb: &Workbench, all: bool) {
        self.0.reads.borrow_mut().begin(all);
        self.read_on(wb);
    }

    fn session_ended(&self) {
        let s = &self.0;
        s.reads.borrow_mut().end();
        s.ended.set(true);
        self.figures_lost();
        self.tell();
    }

    /// Reads whatever is missing, one after another, until the map has all
    /// it wants or has to wait.
    fn read_on(&self, wb: &Workbench) {
        let s = &self.0;
        if s.closed.get() || s.reading.replace(true) {
            // What is under way goes on to it.
            self.tell();
            return;
        }
        let map = self.clone();
        let lasting = Rc::downgrade(&self.0);
        let round = s.reads.borrow().round();
        set_timeout(SAID_AFTER, move || {
            if let Some(s) = lasting.upgrade()
                && s.reading.get()
                && s.reads.borrow().round() == round
            {
                s.lasting.set(true);
                Map(s).tell();
            }
        });
        let (daemon, again) = (wb.daemon(), wb.clone());
        wb.task(async move {
            loop {
                map.paint().await;
                let next = map.0.reads.borrow().next();
                let Some(next) = next.filter(|_| !map.0.closed.get()) else {
                    break;
                };
                map.tell();
                map.read(daemon.clone(), next).await;
            }
            let s = &map.0;
            s.reading.set(false);
            s.lasting.set(false);
            map.tell();
            if s.reads.borrow().hold() == Some(&Hold::Waiting) {
                let state = Rc::downgrade(&map.0);
                set_timeout(ASK_AGAIN, move || {
                    if let Some(s) = state.upgrade()
                        && s.reads.borrow().hold() == Some(&Hold::Waiting)
                        && !s.closed.get()
                    {
                        s.reads.borrow_mut().probe();
                        Map(s).read_on(&again);
                    }
                });
            }
        });
    }

    /// What reads the map's object, for as long as `wanted` says yes.
    fn reader(
        &self,
        daemon: Option<Rc<crate::daemon::Daemon>>,
        wanted: impl Fn(&State) -> bool + 'static,
    ) -> Reader {
        let state = Rc::downgrade(&self.0);
        Reader {
            daemon,
            source: self.0.source.clone(),
            path: self.0.path.clone(),
            current: Box::new(move || {
                let state = state.upgrade();
                state.is_some_and(|s| !s.closed.get() && wanted(&s))
            }),
        }
    }

    /// Does one read and takes in what came.
    async fn read(&self, daemon: Option<Rc<crate::daemon::Daemon>>, next: Next) {
        let s = &self.0;
        let round = s.reads.borrow().round();
        let reader = self.reader(daemon, move |s| s.reads.borrow().round() == round);
        let current = || !s.closed.get() && s.reads.borrow().round() == round;
        let failure = match next {
            Next::Describe => match reader.describe().await {
                Ok(d) => {
                    if current() {
                        self.described(round, d);
                    }
                    None
                }
                Err(failure) => Some(failure),
            },
            Next::Points(place) => {
                let have = s.points_held.borrow().clone();
                let have = have.filter(|(p, _)| *p == place).map(|(_, held)| held);
                // Beside another embedding's positions, those shown: the
                // same as they were, the cells picked on them are the same
                // cells here.
                let shown = s.reads.borrow().painted().map(|p| p.place.clone());
                let shown = shown.filter(|shown| *shown != place);
                match reader.points(&place, shown.as_ref(), have.as_ref()).await {
                    Ok(Placed { points, beside }) => {
                        if current() {
                            let to = (place.clone(), points.hash.clone());
                            let from = shown.zip(beside);
                            *s.picking.same.borrow_mut() =
                                from.map(|from| lasso::Same { from, to });
                            let new =
                                s.reads
                                    .borrow_mut()
                                    .points(round, place.clone(), &points.hash);
                            if new {
                                *s.names_held.borrow_mut() = None;
                            }
                            *s.points_held.borrow_mut() = Some((place, points));
                        }
                        None
                    }
                    Err(failure) => Some(failure),
                }
            }
            Next::Values(colouring, place) => {
                let have = s.values_held.borrow().clone();
                let have = have.filter(|(c, _)| *c == colouring).map(|(_, held)| held);
                let started = Instant::now();
                match reader.values(&colouring, &place, have.as_ref()).await {
                    Ok(read) => {
                        let took = Took {
                            time: started.elapsed(),
                            values: read.values,
                        };
                        let bytes = took.values.data.bytes();
                        let mut reads = s.reads.borrow_mut();
                        let positions = read.positions.as_deref();
                        match reads.values(round, colouring, took, bytes, positions) {
                            Came::Kept | Came::Moved | Came::Late => None,
                        }
                    }
                    Err(Failure::Absent) => {
                        s.reads.borrow_mut().refuse(round, colouring, Refusal::Gone);
                        None
                    }
                    Err(Failure::Other(why)) => {
                        let why = Refusal::Other(why);
                        s.reads.borrow_mut().refuse(round, colouring, why);
                        None
                    }
                    Err(failure) => Some(failure),
                }
            }
            Next::Genes(matrix) => {
                let have = s.genes_held.borrow().clone();
                match reader.genes(&matrix, have.as_ref()).await {
                    Err(Failure::Busy) => Some(Failure::Busy),
                    Err(Failure::Cancelled) => None,
                    read => {
                        if current() {
                            // Without names the field finds columns alone.
                            let genes = read.ok();
                            s.reads.borrow_mut().genes(round, matrix.clone());
                            if s.matrix.get_untracked().as_ref() == Some(&matrix) {
                                s.genes.set(genes.as_ref().map(|g| g.data.clone()));
                            }
                            *s.genes_held.borrow_mut() = genes;
                        }
                        None
                    }
                }
            }
            Next::Names => {
                let have = s.names_held.borrow().clone();
                let cells = s
                    .points
                    .with_untracked(|p| p.as_ref().map_or(0, |p| p.len() as u64));
                if have.is_some() && cells > ALWAYS_READ {
                    s.reads.borrow_mut().names(round);
                    return;
                }
                match reader.names(have.as_ref()).await {
                    Err(Failure::Busy) => Some(Failure::Busy),
                    Err(Failure::Cancelled) => None,
                    read => {
                        if current() {
                            // Without names the tooltip keeps the numbers.
                            let names = read.ok();
                            if let Some(names) = &names {
                                self.names_came(&names.hash);
                            }
                            s.reads.borrow_mut().names(round);
                            s.names.set(names.as_ref().map(|n| n.data.clone()));
                            *s.names_held.borrow_mut() = names;
                        }
                        None
                    }
                }
            }
        };
        if !current() {
            return;
        }
        let hold = match failure {
            None => return s.reads.borrow_mut().answered(),
            Some(Failure::Cancelled) => return,
            Some(Failure::Busy) => Hold::Waiting,
            Some(Failure::Removed) => Hold::Removed,
            Some(Failure::Absent | Failure::Changed | Failure::Recoloured | Failure::Used) => {
                Hold::Trouble("it has nothing to show".into())
            }
            Some(Failure::Other(why)) => Hold::Trouble(why),
        };
        s.reads.borrow_mut().stop(hold);
    }

    /// The object was described: chooses what to show of it. What was asked
    /// for stays while the object has it.
    fn described(&self, round: u64, description: CellMapDescription) {
        let s = &self.0;
        let mut reads = s.reads.borrow_mut();
        if description.too_large {
            reads.described(round, None, None);
            drop(reads);
            s.status.set(Status::TooLarge(description.cells));
            s.description.set(Some(description));
            self.lose_pick();
            return;
        }
        let place = {
            let asked = reads.place().cloned();
            let (embedding, components) = match asked {
                Some(place) => (Some(place.embedding), place.components),
                None => (s.embedding.get_untracked(), s.components.get_untracked()),
            };
            chosen_place(&description, embedding.as_deref(), components)
        };
        let Some(place) = place else {
            reads.described(round, None, None);
            reads.cleared();
            drop(reads);
            *s.points_held.borrow_mut() = None;
            self.lose_pick();
            batch(|| {
                s.description.set(Some(description));
                s.points.set(None);
                s.written.set(None);
                s.status.set(Status::NoEmbedding);
            });
            return;
        };
        let has = |name: &str| description.columns.iter().any(|c| c.name == name);
        let category = |name: &str| {
            let kind = CellMapColumnKind::Category;
            (description.columns.iter()).any(|c| c.name == name && c.kind == kind)
        };
        let default = || {
            let columns = description.columns.iter();
            cells::default_colour(columns.map(|c| (c.name.as_str(), c.kind))).map(Colouring::column)
        };
        let wanted = reads
            .wanted()
            .cloned()
            .or_else(|| s.kept_colouring.borrow().clone())
            .filter(|c| c.is_gene() || has(c.name()))
            .or_else(default);
        let mut labelled = s.labelled.borrow_mut();
        if labelled.as_deref().is_none_or(|l| !category(l)) {
            *labelled = wanted
                .iter()
                .chain(default().iter())
                .find(|c| !c.is_gene() && category(c.name()))
                .map(|c| c.name().to_string());
        }
        let matrices = &description.matrices;
        let matrix = s
            .matrix
            .get_untracked()
            .filter(|m| matrices.iter().any(|i| i.matrix == *m))
            .or_else(|| matrices.first().map(|m| m.matrix.clone()));
        reads.write_names_of(labelled.clone().filter(|_| s.labels.get_untracked()));
        reads.offer_genes_of(matrix.clone());
        reads.described(round, Some(place), wanted);
        drop((reads, labelled));
        batch(|| {
            self.offer(matrix);
            if s.points.with_untracked(Option::is_none) {
                s.status.set(Status::Reading(Some(description.cells)));
            }
            s.description.set(Some(description));
        });
    }

    /// The genes offered are those of `matrix`.
    fn offer(&self, matrix: Option<CellMapMatrix>) {
        let s = &self.0;
        let held = s.genes_held.borrow();
        let of = held
            .as_ref()
            .filter(|g| Some(&g.data.matrix) == matrix.as_ref());
        s.genes.set(of.map(|g| g.data.clone()));
        if s.matrix.get_untracked() != matrix {
            s.matrix.set(matrix);
        }
    }

    /// Puts the picture that is due on the map: the dots in drawing order
    /// with their colours, made off the main thread, then everything that
    /// says what they are, in one step.
    async fn paint(&self) {
        let s = &self.0;
        loop {
            let due = s.reads.borrow().due();
            let Some(picture) = due else { break };
            let read = {
                let reads = s.reads.borrow();
                picture.colouring.as_ref().and_then(|c| reads.kept(c))
            };
            let points = s.points_held.borrow().clone();
            let Some((_, points)) = points.filter(|(_, p)| p.hash == picture.hash) else {
                return;
            };
            let points = points.data;
            let values = read.as_ref().map(|r| r.values.data.clone());
            // Read again and unchanged: the dots are right as they are.
            let same = |a: Option<*const ()>, b: Option<*const ()>| a == b;
            let shown = s
                .points
                .with_untracked(|p| p.as_ref().map(|p| Arc::as_ptr(p).cast()));
            let shown_values = s
                .values
                .with_untracked(|v| v.as_ref().map(|v| Arc::as_ptr(v).cast()));
            let unchanged = same(shown, Some(Arc::as_ptr(&points).cast()))
                && same(shown_values, values.as_ref().map(|v| Arc::as_ptr(v).cast()));
            let turn = s.painting.get() + 1;
            s.painting.set(turn);
            let picks = s.picking.turn.get();
            let mut dots = None;
            if !unchanged {
                let (points, values) = (points.clone(), values.clone());
                let picked = self.pick_on(&picture).map(|p| p.cells);
                dots = crate::daemon::runtime()
                    .spawn_blocking(move || {
                        let dots = Arc::new(cells::Dots::new(&points, values.as_deref()));
                        let given = dots.given(&points, picked.as_deref());
                        (dots, given)
                    })
                    .await
                    .ok();
                if s.painting.get() != turn || s.closed.get() {
                    return;
                }
                // Something else is wanted by now, or other cells picked.
                if s.reads.borrow().due().as_ref() != Some(&picture)
                    || s.picking.turn.get() != picks
                {
                    continue;
                }
            }
            self.show(picture, points, read, dots);
        }
        self.write_names().await;
    }

    fn show(
        &self,
        picture: reads::Picture,
        points: Arc<Points>,
        read: Option<Took>,
        dots: Option<(Arc<cells::Dots>, cells::Given)>,
    ) {
        let s = &self.0;
        let shade = picture.colouring.as_ref().map(|c| Shade {
            colouring: c.clone(),
            said: self.said_of(c),
            colours: s.description.with_untracked(|d| {
                let columns = d.iter().flat_map(|d| &d.columns);
                let mut columns = columns.filter(|k| !c.is_gene() && k.name == c.name());
                columns.next().and_then(|k| k.colors.clone())
            }),
        });
        // The colouring before: the one shown, or the one the project kept
        // with the values hidden in it.
        let first = s.kept_colouring.borrow_mut().take();
        let before = s
            .coloured
            .with_untracked(|c| c.as_ref().map(|c| c.colouring.clone()))
            .or(first);
        let recoloured = before != picture.colouring;
        // The positions the view was of: those shown, or, for a map just
        // reopened, those its kept view was saved with.
        let saved = s.saved_positions.take();
        let was = s
            .points
            .with_untracked(|shown| shown.as_ref().map(|p| p.fingerprint))
            .or(saved);
        let refit = fits_again(was, &points);
        let slow = read
            .as_ref()
            .is_some_and(|r| r.time > LONG && points.len() as u64 > ALWAYS_READ)
            && picture.colouring.as_ref().is_some_and(Colouring::is_gene);
        let values = read.as_ref().map(|r| r.values.data.clone());
        if let (Some(c), Some(read)) = (&picture.colouring, read) {
            *s.values_held.borrow_mut() = Some((c.clone(), read.values));
            if matches!(values.as_deref(), Some(Values::Category(_))) {
                *s.labelled.borrow_mut() = Some(c.name().to_string());
                if s.labels.get_untracked() {
                    let named = Some(c.name().to_string());
                    s.reads.borrow_mut().write_names_of(named);
                }
            }
        }
        let pick = self.pick_on(&picture);
        batch(|| {
            self.carry_pick(pick);
            if recoloured {
                s.hidden.set(BTreeSet::new());
                s.pointed.set(None);
                s.legend.set(true);
            }
            if refit {
                s.view.set(None);
                s.motion.set(None);
                s.written.set(None);
            }
            if let Some((dots, (xy, keys))) = dots {
                *s.picking.dots.borrow_mut() = Some(dots);
                let palette = palette(
                    values.as_deref(),
                    shade.as_ref().and_then(|c| c.colours.as_deref()),
                    &s.hidden.get_untracked(),
                    None,
                    dark(),
                );
                s.scene.set_dots(xy, keys, palette);
                s.drawn.update(|n| *n += 1);
                s.hover.set(None);
                s.pointed.set(None);
            }
            if let Some(shade) = shade.as_ref().filter(|c| c.colouring.is_gene()) {
                s.recent.update(|recent| {
                    if !recent.iter().any(|(c, _)| *c == shade.colouring) {
                        recent.insert(0, (shade.colouring.clone(), shade.said.clone()));
                        recent.truncate(reads::KEPT_GENES);
                    }
                });
            }
            s.points.set(Some(points));
            s.values.set(values);
            s.coloured.set(shade);
            s.embedding.set(Some(picture.place.embedding.clone()));
            s.components.set(picture.place.components);
            s.status.set(Status::Shown);
        });
        s.reads.borrow_mut().painted_now(picture, slow);
        self.tell();
        self.save_soon();
    }

    /// Finds where the names of the column whose names are written go, when
    /// its values are at hand.
    async fn write_names(&self) {
        let s = &self.0;
        let column = s.labelled.borrow().clone();
        let Some(column) = column.filter(|_| s.labels.get_untracked()) else {
            s.written.set(None);
            return;
        };
        let read = s.reads.borrow().kept(&Colouring::column(&column));
        let Some(points) = s.points.get_untracked() else {
            return;
        };
        let Some(Held { hash, data: values }) = read.map(|r| r.values) else {
            // Its names went with it; or they are on their way.
            let gone = s
                .reads
                .borrow()
                .refusal(&Colouring::column(&column))
                .is_some();
            if gone {
                s.written.set(None);
            }
            return;
        };
        let at = points.clone();
        let names = crate::daemon::runtime()
            .spawn_blocking(move || match &*values {
                Values::Number(_) => None,
                Values::Category(c) => {
                    let middles = cells::middles(&at, c);
                    let counts = c.counts.iter().copied();
                    let names = c.labels.iter().cloned().zip(counts).zip(middles);
                    Some(names.map(|((l, n), m)| (l, n, m)).collect::<Vec<_>>())
                }
            })
            .await
            .ok()
            .flatten();
        let still = s
            .points
            .with_untracked(|p| p.as_ref().is_some_and(|p| Arc::ptr_eq(p, &points)));
        if still && s.labels.get_untracked() && *s.labelled.borrow() == Some(column.clone()) {
            let written = names.map(|names| Written {
                column,
                hash,
                names: Arc::new(names),
            });
            s.written.set(written);
        }
    }

    /// A colouring's name as people know it.
    fn said_of(&self, colouring: &Colouring) -> String {
        let s = &self.0;
        let known = s.genes.with_untracked(|genes| {
            let gene = genes.as_ref()?.of(colouring)?;
            Some(match gene.twin {
                Some((nth, of)) => format!("{} ({nth} of {of})", gene.said()),
                None => gene.said().to_string(),
            })
        });
        // From another matrix the same gene is said the same.
        let same = |c: &Colouring| match (c, colouring) {
            (
                Colouring::Gene { name, nth, .. },
                Colouring::Gene {
                    name: n, nth: k, ..
                },
            ) => (name, nth) == (n, k),
            _ => false,
        };
        let shown = || {
            s.recent.with_untracked(|recent| {
                let mut recent = recent.iter().filter(|(c, _)| same(c));
                recent.next().map(|(_, said)| said.clone())
            })
        };
        known
            .or_else(shown)
            .unwrap_or_else(|| colouring.name().to_string())
    }

    /// Says what the map waits for, what it could not read, and whether
    /// what it shows is from before the last run.
    fn tell(&self) {
        let s = &self.0;
        let reads = s.reads.borrow();
        let shown = reads.painted().is_some();
        let hold = reads.hold();
        let wanted = reads.wanted();
        let refusal = wanted.and_then(|w| reads.refusal(w));
        let pending = reads.painted().and_then(|painted| {
            let colouring = wanted.filter(|w| !reads.shows(w));
            let place = reads.place().filter(|p| **p != painted.place);
            let said = match (colouring, place) {
                (Some(w), _) => self.said_of(w),
                (None, Some(p)) => cells::embedding_said(&p.embedding),
                (None, None) => return None,
            };
            let gene_of = colouring.and_then(|c| match c {
                Colouring::Gene { matrix, .. } => Some(genes::matrix_said(matrix)),
                Colouring::Column { .. } => None,
            });
            let (words, failed) = match (refusal, hold) {
                (Some(Refusal::Gone), _) => (
                    match gene_of {
                        Some(matrix) => format!("{said} is not in {matrix}"),
                        None => format!("{said} is not in the object"),
                    },
                    true,
                ),
                (Some(Refusal::Other(why)), _) => (format!("Could not read {said}: {why}"), true),
                (None, Some(Hold::Waiting)) => {
                    (format!("Waiting for the session to read {said}"), false)
                }
                (None, Some(Hold::Ended)) => {
                    (format!("The session ended before {said} was read"), true)
                }
                (None, Some(Hold::Removed)) => (
                    format!(
                        "{} is no longer in the session, so {said} can't be read",
                        self.name()
                    ),
                    true,
                ),
                (None, Some(Hold::Trouble(_))) => (format!("Could not read {said}"), true),
                (None, None) => (format!("Reading {said}…"), false),
            };
            Some(Pending {
                colouring: colouring.cloned(),
                words,
                failed,
                brief: hold.is_none() && !failed && !s.lasting.get(),
            })
        });
        // A colouring shown that couldn't be read again is an old one.
        let kept_old = shown && reads.old();
        let note = match hold {
            Some(Hold::Ended) if kept_old => {
                Some("The session has ended. This is from before its last run".to_string())
            }
            Some(Hold::Ended) if shown => Some("The session has ended".into()),
            Some(Hold::Waiting) if kept_old => {
                Some("From before the last run. Waiting for the session".into())
            }
            // What waits is said on the map.
            Some(Hold::Waiting) if shown && pending.is_none() => {
                Some("Waiting for the session".into())
            }
            Some(Hold::Removed) if shown => Some(format!(
                "{} is no longer in the session. This is from before the last run",
                self.name()
            )),
            Some(Hold::Trouble(why)) if shown => {
                Some(format!("Could not read the object again: {why}"))
            }
            None if kept_old && reads.left_old() => {
                Some("The colours are from before the last run. Read again to see them now".into())
            }
            None if kept_old => match refusal {
                Some(Refusal::Other(why)) => {
                    Some(format!("Could not read the colours again: {why}"))
                }
                _ if s.lasting.get() => Some("From before the last run. Reading it again…".into()),
                _ => s.note.get_untracked(),
            },
            _ => None,
        };
        let status = if shown {
            None
        } else {
            match (hold, refusal) {
                (Some(Hold::Ended), _) => Some(Status::Ended),
                (Some(Hold::Waiting), _) => Some(Status::Waiting),
                (Some(Hold::Removed), _) => Some(Status::Failed(format!(
                    "{} is no longer in the session.",
                    self.name()
                ))),
                (Some(Hold::Trouble(why)), _) => Some(Status::Failed(why.clone())),
                (None, _) => match s.status.get_untracked() {
                    Status::Waiting | Status::Failed(_) => Some(Status::Reading(None)),
                    _ => None,
                },
            }
        };
        let loading = shown && s.reading.get() && hold.is_none();
        let trouble = shown
            && match hold {
                Some(Hold::Removed | Hold::Trouble(_)) => true,
                None => kept_old && matches!(refusal, Some(Refusal::Other(_))),
                Some(Hold::Waiting | Hold::Ended) => false,
            };
        drop(reads);
        batch(|| {
            if s.pending.with_untracked(|p| *p != pending) {
                s.pending.set(pending);
            }
            if s.note.with_untracked(|n| *n != note) {
                s.note.set(note);
            }
            if s.loading.get_untracked() != loading {
                s.loading.set(loading);
            }
            if s.trouble.get_untracked() != trouble {
                s.trouble.set(trouble);
            }
            if let Some(status) = status.filter(|n| s.status.with_untracked(|s| s != n)) {
                s.status.set(status);
            }
        });
    }

    /// Shows embedding `name`'s components `components`.
    fn set_embedding(&self, wb: &Workbench, name: String, components: [u32; 2]) {
        let s = &self.0;
        let place = CellMapPlace {
            embedding: name,
            components,
        };
        let shown = |p: &reads::Picture| p.place == place;
        if s.ended.get_untracked() && !s.reads.borrow().painted().is_some_and(shown) {
            let said = cells::embedding_said(&place.embedding);
            self.cannot_read(&said);
            return;
        }
        s.reads.borrow_mut().show_place(place);
        self.read_on(wb);
    }

    /// Colours the cells by `colouring`: at once when it was read since the
    /// last run, else as soon as the session has sent it. The one shown
    /// folds its legend, or opens it.
    fn colour_by(&self, wb: &Workbench, colouring: Colouring) {
        let s = &self.0;
        let (shown, asked) = {
            let reads = s.reads.borrow();
            (reads.shows(&colouring), reads.wanted() == Some(&colouring))
        };
        if shown && asked {
            s.legend.update(|open| *open = !*open);
            return;
        }
        if !s.reads.borrow_mut().pick(colouring.clone()) {
            self.cannot_read(&self.said_of(&colouring));
            return;
        }
        self.tell();
        // While something else is being read, a colouring at hand doesn't
        // wait for it.
        let map = self.clone();
        wb.task(async move { map.paint().await });
        self.read_on(wb);
    }

    /// Takes back what was asked for and hasn't come.
    fn give_up(&self) {
        self.0.reads.borrow_mut().give_up();
        self.0.pending.set(None);
        self.tell();
    }

    /// The session has ended: what it hasn't sent can't be shown, and the
    /// map stays as it is.
    fn cannot_read(&self, said: &str) {
        self.0.pending.set(Some(Pending {
            colouring: None,
            words: format!("The session has ended, so {said} can't be read"),
            failed: true,
            brief: false,
        }));
    }

    /// Genes are read from `matrix`: the gene shown too, at once.
    fn set_matrix(&self, wb: &Workbench, matrix: CellMapMatrix) {
        let s = &self.0;
        if s.ended.get_untracked() {
            self.cannot_read(&genes::matrix_said(&matrix));
            return;
        }
        s.reads.borrow_mut().offer_genes_of(Some(matrix.clone()));
        self.offer(Some(matrix.clone()));
        let wanted = s.reads.borrow().wanted().cloned();
        if let Some(Colouring::Gene { name, nth, .. }) = wanted {
            self.colour_by(wb, Colouring::Gene { name, nth, matrix });
        }
        self.save_soon();
        self.read_on(wb);
    }

    /// Labels: writes a category's names on the map, or takes them off.
    fn set_labels(&self, wb: &Workbench, on: bool) {
        let s = &self.0;
        s.labels.set(on);
        let named = s.labelled.borrow().clone().filter(|_| on);
        s.reads.borrow_mut().write_names_of(named);
        let map = self.clone();
        wb.task(async move { map.write_names().await });
        self.save_soon();
        self.read_on(wb);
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
        if s.view.get_untracked().is_none() || self.is_drawing() {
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
                s.moving.set(true);
                let state = Rc::downgrade(&self.0);
                set_timeout(gpu::MOTION, move || {
                    let last = |s: &State| {
                        s.motion
                            .with_untracked(|m| m.is_none_or(|(_, _, k)| k == number))
                    };
                    if let Some(s) = state.upgrade().filter(|s| last(s)) {
                        s.moving.set(false);
                    }
                });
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
        if !factor.is_finite() || factor <= 0.0 || self.is_drawing() {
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
        if self.is_drawing() {
            return;
        }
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
        if self.is_drawing() {
            return;
        }
        let found = (|| {
            let (fit, view) = self.fitted(false)?;
            let points = s.points.get_untracked()?;
            let canvas = s.canvas.get_untracked();
            let (dot, _) = cells::dots(points.drawn(), view.scale / fit.scale);
            let reach = (dot / 2.0 + 4.0) / view.scale;
            let values = s.values.get_untracked();
            let hidden = s.hidden.get_untracked();
            let shown = cells::on_map(values.as_deref(), &hidden);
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
        let gene = s.coloured.with_untracked(|c| {
            let shade = c.as_ref().filter(|c| c.colouring.is_gene());
            shade.map(|c| c.said.clone())
        });
        let value = s
            .values
            .with_untracked(|v| v.as_ref().and_then(|v| v.said(cell as usize)))
            .map(|value| match gene {
                Some(gene) => format!("{gene} {value}"),
                None => value,
            });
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
        let colouring = s
            .coloured
            .with_untracked(|c| c.as_ref().map(|c| c.colouring.clone()))
            .or_else(|| s.kept_colouring.borrow().clone());
        let (gene, column) = match colouring {
            Some(gene) if gene.is_gene() => (Some(gene), None),
            column => (None, column),
        };
        Kept {
            embedding: s.embedding.get_untracked(),
            components: Some(s.components.get_untracked()),
            colour: column.map(|c| c.name().to_string()),
            gene,
            matrix: s.matrix.get_untracked(),
            labels: s.labels.get_untracked(),
            labelled: s.labelled.borrow().clone(),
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

/// The embedding and components to show of an object: those `asked` for
/// while it has them, else its UMAP or the next best.
fn chosen_place(
    description: &CellMapDescription,
    asked: Option<&str>,
    components: [u32; 2],
) -> Option<CellMapPlace> {
    let entry = |name: &str| description.embeddings.iter().find(|e| e.name == name);
    let entry = asked.and_then(entry).or_else(|| {
        let names = description.embeddings.iter().map(|e| e.name.as_str());
        cells::default_embedding(names).and_then(entry)
    })?;
    let [a, b] = components;
    let fits = a != b && [a, b].iter().all(|c| (1..=entry.components).contains(c));
    Some(CellMapPlace {
        embedding: entry.name.clone(),
        components: if fits { components } else { [1, 2] },
    })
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
    match values {
        None => colour::categories(1, None, dark)[..1].to_vec(),
        Some(Values::Category(c)) => {
            let mut colours = colour::categories(c.labels.len(), given, dark);
            for (i, colour) in colours.iter_mut().enumerate() {
                let label = c.labels.get(i);
                if label.is_some_and(|l| hidden.contains(l)) {
                    colour[3] = 0.0;
                } else if pointed.is_some_and(|p| p as usize != i) {
                    colour[3] *= colour::DIM;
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
    use sandhill_proto::{CellMapColumn, CellMapFingerprint};

    #[test]
    fn a_maps_view_is_kept_as_json() {
        let raw = CellMapMatrix::Raw;
        let kept = Kept {
            embedding: Some("X_umap".into()),
            components: Some([2, 3]),
            colour: None,
            gene: Some(Colouring::Gene {
                name: "TBCE".into(),
                nth: Some(2),
                matrix: raw.clone(),
            }),
            matrix: Some(raw),
            labels: true,
            labelled: Some("leiden".into()),
            hidden: vec!["3".into()],
            view: Some([1.0, -2.0, 30.0]),
            positions: Some(format!("{:016x}", u64::MAX - 7)),
        };
        assert_eq!(kept_round_trip(&kept), Some(kept.clone()));
        assert_eq!(kept.saved_positions(), Some(u64::MAX - 7));
        // Older or partial entries read with what they have.
        let partial: Kept = serde_json::from_str(r#"{"colour":"cell_type"}"#).unwrap();
        assert_eq!(partial.colour.as_deref(), Some("cell_type"));
        assert_eq!(
            (partial.view, partial.gene, partial.labels),
            (None, None, false)
        );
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
            matrices: Vec::new(),
        }
    }

    #[test]
    fn a_map_opens_on_the_embedding_people_look_at_for_each_kind_of_object() {
        use CellMapColumnKind::{Category, Number};
        use sandhill_proto::CellMapObject::{AnnData, Seurat, SingleCellExperiment};
        // Each kind as its own tools name things, and the map it opens on.
        let objects = [
            (
                AnnData,
                [("X_pca", 50, "a1"), ("X_umap", 2, "a2")],
                [("n_genes", Number, 2_638), ("leiden", Category, 8)],
            ),
            (
                Seurat,
                [("pca", 50, "s1"), ("umap", 2, "s2")],
                [
                    ("nCount_RNA", Number, 2_638),
                    ("seurat_clusters", Category, 9),
                ],
            ),
            (
                SingleCellExperiment,
                [("PCA", 50, "e1"), ("TSNE", 2, "e2")],
                [("sum", Number, 2_638), ("label", Category, 12)],
            ),
        ];
        for (kind, embeddings, columns) in objects {
            let d = described(kind, 2_638, &embeddings, &columns);
            let place = |asked, components| {
                let place = chosen_place(&d, asked, components).unwrap();
                (place.embedding, place.components)
            };
            let (linear, map) = (embeddings[0].0, embeddings[1].0);
            assert_eq!(place(None, [1, 2]), (map.to_string(), [1, 2]));
            assert_eq!(place(Some(linear), [2, 3]), (linear.to_string(), [2, 3]));
            // Gone after a run, or with fewer components than were shown.
            assert_eq!(place(Some("X_tsne"), [1, 2]).0, map);
            assert_eq!(place(Some(map), [2, 3]), (map.to_string(), [1, 2]));
            assert_eq!(place(Some(linear), [4, 4]).1, [1, 2]);
            let names = d.columns.iter().map(|c| (c.name.as_str(), c.kind));
            assert_eq!(cells::default_colour(names), Some(columns[1].0));
        }
        let none = described(AnnData, 2_638, &[], &[]);
        assert_eq!(chosen_place(&none, None, [1, 2]), None);
    }

    #[test]
    fn a_map_fits_again_whenever_its_positions_change() {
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
