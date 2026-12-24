//! Picking cells on a map (`docs/design/done/cell-map-plan.md`, 5.5): the loop
//! being drawn, the cells picked, copying their names and sending them to
//! the session as code.
//!
//! What the map read may be old by the time someone copies or sends. So
//! the names are read again first, with the positions' hash of the same
//! moment, and nothing is copied or sent unless both are what the cells
//! were picked by. The daemon looks once more right before the code runs.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use nsh_core::prelude::*;
use sandhill_daemon::cellmap::pick::{self, Listed, What, Why};
use sandhill_proto::{CellMapInSession, CellMapObject, CellMapPickFile, CellMapPlace, CellMapSend};

use super::{
    Map, SAID_AFTER, Source, cells,
    fetch::{Failure, Seen},
    lasso::{How, Loop, Pick, Same, Shape},
    reads::Picture,
    saving::Popup,
};
use crate::{
    layout::{ConsoleTab, Panel},
    panes::side::variables::import_code::valid_variable,
    workbench::Workbench,
};

/// How long the map says that something was done.
const SAID_FOR: Duration = Duration::from_secs(5);

/// Said at the foot of the map about the cells picked.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub words: String,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Under way; the × stops it.
    Working,
    /// A run under way in the Console; the × only stops waiting for it.
    Running,
    Done,
    Trouble,
}

pub struct Picking {
    /// The lasso's button: a drag draws around cells.
    pub lasso: Signal<bool>,
    pub drawing: Signal<Option<Loop>>,
    pub pick: Signal<Option<Pick>>,
    pub said: Signal<Option<Said>>,
    /// The Send popup, and Save as Figure's: one of them at most.
    pub sending: Signal<Option<Rc<Sending>>>,
    pub figure: Signal<Option<Rc<Popup>>>,
    /// Goes up whenever other cells are picked, or none: what was begun for
    /// those before is let go of.
    pub turn: Cell<u64>,
    /// Goes up with each thing asked for (a copy, a popup), so that only
    /// the last one is done.
    asked: Cell<u64>,
    /// The one of those that is under way.
    working: Cell<Option<u64>>,
    /// What the last read of positions says of those shown.
    pub same: RefCell<Option<Same>>,
    /// The dots on the map, in their order without a pick.
    pub dots: RefCell<Option<Arc<cells::Dots>>>,
    /// The loops the pick was made with (the check aid's).
    pub loops: RefCell<Vec<Loop>>,
    /// The map's own view, which hears Escape and the arrows.
    pub view: Cell<Option<ElementRef>>,
}

impl Picking {
    pub fn new() -> Self {
        Picking {
            lasso: signal(false),
            drawing: signal(None),
            pick: signal(None),
            said: signal(None),
            sending: signal(None),
            figure: signal(None),
            turn: Cell::new(0),
            asked: Cell::new(0),
            working: Cell::new(None),
            same: RefCell::new(None),
            dots: RefCell::new(None),
            loops: RefCell::new(Vec::new()),
            view: Cell::new(None),
        }
    }

    /// Something new is asked for: its number. What was under way is let go
    /// of.
    pub(super) fn ask(&self) -> u64 {
        self.asked.set(self.asked.get() + 1);
        self.finish();
        self.asked.get()
    }

    /// The number of what was asked for last.
    pub(super) fn asked(&self) -> u64 {
        self.asked.get()
    }

    /// Closes the popups.
    pub(super) fn close_popups(&self) {
        batch(|| {
            self.sending.set(None);
            self.figure.set(None);
        });
    }

    /// Nothing is under way any more.
    pub(super) fn finish(&self) {
        self.working.set(None);
        let working = |s: &Option<Said>| s.as_ref().is_some_and(|s| s.kind == Kind::Working);
        if self.said.with_untracked(working) {
            self.said.set(None);
        }
    }

    /// Another pick, or none.
    fn set(&self, pick: Option<Pick>) {
        self.turn.set(self.turn.get() + 1);
        self.ask();
        if pick.is_none() {
            self.loops.borrow_mut().clear();
        }
        batch(|| {
            self.pick.set(pick);
            self.close_popups();
            self.said.set(None);
        });
    }
}

/// What the Send popup shows and runs.
pub struct Sending {
    kind: CellMapObject,
    pick: Pick,
    /// How many cells the object has.
    cells: u64,
    /// Where they were picked, as people say it.
    on: String,
    /// What the session had when it was asked last.
    session: Signal<Rc<InSession>>,
    pub what: Signal<What>,
    pub name: Signal<String>,
    /// The name's old value may go.
    pub replace: Signal<bool>,
    pub running: Signal<bool>,
    pub error: Signal<Option<String>>,
}

/// The picked cells and the names in use, of one moment.
struct InSession {
    object: CellMapInSession,
    /// The hash of the cells' names.
    names: String,
    listed: Listed,
    /// The files in the session's folder.
    files: Vec<String>,
}

/// Popups are told apart by which one they are (a map's signal holds one),
/// as is what each knows of the session.
impl PartialEq for Sending {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl PartialEq for InSession {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

/// Why a name can't be sent under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    NotAName,
    /// The language or the object has it for something else.
    Reserved,
    /// In use, and may be replaced.
    Used,
}

/// The code to show and run, for the names as they are now.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub code: String,
    /// The new file the cells go into.
    pub file: Option<String>,
    pub bad: Option<Bad>,
}

pub(super) fn language(kind: CellMapObject) -> &'static str {
    match kind {
        CellMapObject::AnnData => "Python",
        CellMapObject::Seurat | CellMapObject::SingleCellExperiment => "R",
    }
}

impl InSession {
    fn new(seen: Seen, pick: &Pick, files: Vec<String>) -> Self {
        InSession {
            object: seen.object,
            listed: Listed::new(&seen.names.data, &pick.cells),
            names: seen.names.hash,
            files,
        }
    }

    /// A name for any of the choices that nothing has, its file included.
    fn free_name(&self) -> String {
        let o = &self.object;
        let lists = [&o.variables, &o.reserved, &o.columns, &o.reserved_columns];
        pick::free_name("picked_cells", |name| {
            lists.iter().any(|l| l.iter().any(|n| n == name))
                || (self.listed.needs_file() && self.has_file(name))
        })
    }

    /// Whether the folder has `name`'s file, on a disk that may take
    /// `A.txt` and `a.txt` for the same.
    fn has_file(&self, name: &str) -> bool {
        let file = format!("{name}.txt");
        self.files.iter().any(|f| f.eq_ignore_ascii_case(&file))
    }

    /// The file for the cells of `name`: a new one.
    fn file(&self, name: &str) -> String {
        format!("{}.txt", pick::free_name(name, |n| self.has_file(n)))
    }

    fn bad(&self, kind: CellMapObject, what: What, name: &str) -> Option<Bad> {
        let o = &self.object;
        let (used, reserved) = if what == What::Column {
            (&o.columns, &o.reserved_columns)
        } else {
            (&o.variables, &o.reserved)
        };
        if !valid_variable(name, language(kind)) {
            Some(Bad::NotAName)
        } else if reserved.iter().any(|n| n == name) {
            Some(Bad::Reserved)
        } else {
            used.iter().any(|n| n == name).then_some(Bad::Used)
        }
    }
}

impl Sending {
    /// How many cells are sent.
    pub fn count(&self) -> u64 {
        self.pick.cells.len()
    }

    pub fn language(&self) -> &'static str {
        language(self.kind)
    }

    /// The object as code writes it.
    pub fn object(&self) -> String {
        self.session.with(|s| s.object.code.clone())
    }

    /// The choices, as the popup says them, each with a line about it.
    pub fn choices(&self) -> [(What, String, String); 3] {
        let object = self.object();
        let by_name = self.session.with(|s| s.listed.by == pick::By::Name);
        let names = if by_name { "Names" } else { "Cell numbers" };
        const EVERY: &str = "Each cell gets \"yes\" or \"no\"";
        let (list, column, about) = match self.kind {
            CellMapObject::AnnData => (
                format!("{names} as a list"),
                format!("A column of {object}.obs"),
                format!("{EVERY}, ready for sc.tl.rank_genes_groups"),
            ),
            CellMapObject::Seurat => (
                format!("{names} as a vector"),
                format!("A column of {object}'s metadata"),
                format!("{EVERY}, ready for FindMarkers"),
            ),
            CellMapObject::SingleCellExperiment => (
                format!("{names} as a vector"),
                format!("A column of {object}'s colData"),
                EVERY.into(),
            ),
        };
        [
            (What::List, list, format!("{object} stays as it is")),
            (What::Column, column, about),
            (
                What::Object,
                "A new object with only these cells".into(),
                format!("A copy; {object} stays as it is"),
            ),
        ]
    }

    /// The code for what is chosen, as it runs.
    pub fn plan(&self) -> Plan {
        let (what, name) = (self.what.get(), self.name.get());
        let name = name.trim();
        self.session.with(|s| {
            let file = s.file(name);
            let code = pick::code(
                &s.listed,
                &pick::Asked {
                    kind: self.kind,
                    object: &s.object,
                    cells: self.cells,
                    on: &self.on,
                    what,
                    name,
                    file: &file,
                },
            );
            Plan {
                code,
                file: s.listed.needs_file().then_some(file),
                bad: s.bad(self.kind, what, name),
            }
        })
    }

    /// The session's folder, where a file goes.
    pub fn folder(&self) -> String {
        self.session.with(|s| s.object.folder.clone())
    }
}

/// A click that moves a little is no loop.
const LEAST_CORNERS: usize = 3;

impl Map {
    // ---- Drawing ----

    /// A drag began at `at` with these keys held: whether it draws a loop.
    pub(super) fn begin_loop(&self, at: (f64, f64), shift: bool, option: bool) -> bool {
        let p = &self.0.picking;
        let picked = p.pick.with_untracked(Option::is_some);
        let how = How::of(p.lasso.get_untracked(), picked, shift, option);
        let (Some(how), Some((_, view))) = (how, self.fitted(false)) else {
            return false;
        };
        let new = Loop::new(how, at, view, self.0.canvas.get_untracked());
        batch(|| {
            self.0.hover.set(None);
            p.close_popups();
            p.drawing.set(Some(new));
        });
        self.focus();
        true
    }

    /// The pointer moved on to `at`.
    pub(super) fn draw_loop(&self, at: (f64, f64)) {
        let Some((_, view)) = self.fitted(false) else {
            return;
        };
        let size = self.0.canvas.get_untracked();
        self.0.picking.drawing.update(|l| {
            if let Some(l) = l {
                l.to(at, view, size);
            }
        });
    }

    /// The loop was let go of: finds its cells off the main thread, among
    /// those whose dots are drawn now.
    pub(super) fn end_loop(&self, wb: &Workbench) {
        let map = self.clone();
        wb.task(async move { map.close_loop().await });
    }

    pub(super) async fn close_loop(&self) {
        let s = &self.0;
        let p = &s.picking;
        let open = |l: &Loop| !l.closed;
        let Some(mut drawn) = p.drawing.get_untracked().filter(open) else {
            return;
        };
        let picture = s.reads.borrow().painted().cloned();
        let (Some(points), Some(picture)) = (s.points.get_untracked(), picture) else {
            p.drawing.set(None);
            return;
        };
        if drawn.points.len() < LEAST_CORNERS {
            p.drawing.set(None);
            return;
        }
        drawn.closed = true;
        p.drawing.set(Some(drawn.clone()));
        let (values, hidden) = (s.values.get_untracked(), s.hidden.get_untracked());
        let turn = p.turn.get();
        let corners = drawn.points.clone();
        let found = crate::daemon::runtime()
            .spawn_blocking(move || {
                let shown = cells::on_map(values.as_deref(), &hidden);
                Shape::new(&corners).cells(&points.xy, shown)
            })
            .await;
        // Escape, or cells that changed, came first.
        if p.drawing.with_untracked(|l| l.as_ref() != Some(&drawn)) || p.turn.get() != turn {
            return;
        }
        p.drawing.set(None);
        let same = |now: &Picture| now.place == picture.place && now.hash == picture.hash;
        let still = s.reads.borrow().painted().is_some_and(same);
        let Some(found) = found.ok().filter(|_| still) else {
            self.say(Kind::Trouble, "The cells changed meanwhile. Draw again");
            return;
        };
        let before = p.pick.get_untracked();
        let cells = (drawn.how).with(before.as_ref().map(|b| &*b.cells), found);
        let names = s.names_held.borrow().as_ref().map(|n| n.hash.clone());
        let pick = cells.map(|cells| Pick {
            cells: Arc::new(cells),
            place: picture.place,
            hash: picture.hash,
            // Cells added to a pick are known by what it is known by.
            names: match before.filter(|_| drawn.how != How::New) {
                Some(before) => before.names,
                None => names,
            },
        });
        if drawn.how == How::New {
            p.loops.borrow_mut().clear();
        }
        p.loops.borrow_mut().push(drawn);
        p.set(pick);
        self.arrange().await;
    }

    /// Escape: closes the popup, else lets go of the loop being drawn, else
    /// of the pick, else puts the lasso away.
    pub(super) fn step_back(&self, wb: &Workbench) {
        let p = &self.0.picking;
        if p.sending.with_untracked(Option::is_some) {
            self.close_send();
        } else if p.figure.with_untracked(Option::is_some) {
            self.close_figure();
        } else if p.drawing.with_untracked(Option::is_some) {
            p.drawing.set(None);
        } else if p.pick.with_untracked(Option::is_some) {
            self.unpick(wb);
        } else {
            p.lasso.set(false);
        }
    }

    pub(super) fn unpick(&self, wb: &Workbench) {
        self.0.picking.set(None);
        let map = self.clone();
        wb.task(async move { map.arrange().await });
    }

    /// A loop is being drawn: the map stays where it is.
    pub(super) fn is_drawing(&self) -> bool {
        let open = |l: &Option<Loop>| l.as_ref().is_some_and(|l| !l.closed);
        self.0.picking.drawing.with_untracked(open)
    }

    /// Gives the map the keyboard: Escape and the arrows.
    pub(super) fn focus(&self) {
        if let Some(view) = self.0.picking.view.get() {
            view.focus();
        }
    }

    /// Draws the dots again for the cells picked now: the others dimmed,
    /// under them.
    async fn arrange(&self) {
        let s = &self.0;
        let turn = s.picking.turn.get();
        let dots = s.picking.dots.borrow().clone();
        let (Some(dots), Some(points)) = (dots, s.points.get_untracked()) else {
            return;
        };
        let picked = s
            .picking
            .pick
            .with_untracked(|p| p.as_ref().map(|p| p.cells.clone()));
        let of = dots.clone();
        let given = crate::daemon::runtime()
            .spawn_blocking(move || of.given(&points, picked.as_deref()))
            .await;
        // A newer pick or picture draws them itself.
        let now = s.picking.dots.borrow().clone();
        let still = now.is_some_and(|now| Arc::ptr_eq(&now, &dots));
        if let (Ok((xy, keys)), true) = (given, still && s.picking.turn.get() == turn) {
            s.scene.arrange(xy, keys);
            s.drawn.update(|n| *n += 1);
        }
    }

    // ---- What becomes of a pick ----

    /// The pick once the map shows `picture`: none when its cells aren't
    /// known to be the same.
    pub(super) fn pick_on(&self, picture: &Picture) -> Option<Pick> {
        let p = &self.0.picking;
        let same = p.same.borrow();
        p.pick.with_untracked(|pick| {
            let pick = pick.as_ref()?;
            pick.on(&picture.place, &picture.hash, same.as_ref())
        })
    }

    /// The map shows a new picture, on which the pick is `after`.
    pub(super) fn carry_pick(&self, after: Option<Pick>) {
        let p = &self.0.picking;
        let before = p.pick.get_untracked();
        if before.is_some() && after.is_none() {
            self.lose_pick();
        } else if before != after {
            // The same cells in another embedding: the popup is about the
            // one before.
            p.ask();
            p.pick.set(after);
            p.close_popups();
        }
    }

    /// Lets go of a pick whose cells the object doesn't have as they were.
    pub(super) fn lose_pick(&self) {
        let p = &self.0.picking;
        p.drawing.set(None);
        if p.pick.with_untracked(Option::is_none) {
            return;
        }
        p.set(None);
        let words = format!(
            "The cells of {} changed, so none are picked now",
            self.name()
        );
        self.say(Kind::Trouble, words);
    }

    /// The cells' names came, of hash `hash`: others than the picked cells
    /// had are other cells.
    pub(super) fn names_came(&self, hash: &str) {
        let p = &self.0.picking;
        let known = p
            .pick
            .with_untracked(|p| p.as_ref().map(|p| p.names.clone()));
        match known {
            Some(None) => p.pick.update(|p| {
                if let Some(p) = p {
                    p.names = Some(hash.into());
                }
            }),
            Some(Some(names)) if names != hash => {
                self.lose_pick();
                let map = self.clone();
                spawn(async move { map.arrange().await });
            }
            _ => {}
        }
    }

    /// The picked cells whose dots are hidden now.
    pub(super) fn picked_hidden(&self) -> u64 {
        let s = &self.0;
        let hidden = s.hidden.get();
        if hidden.is_empty() {
            return 0;
        }
        let values = s.values.get();
        let shown = cells::on_map(values.as_deref(), &hidden);
        s.picking.pick.with(|p| {
            let cells = p.iter().flat_map(|p| p.cells.iter());
            cells.filter(|c| !shown(*c as u32)).count() as u64
        })
    }

    // ---- Saying ----

    pub(super) fn say(&self, kind: Kind, words: impl Into<String>) {
        let said = Said {
            words: words.into(),
            kind,
        };
        if kind != Kind::Working {
            self.0.picking.working.set(None);
        }
        if kind == Kind::Done {
            let (map, said) = (Rc::downgrade(&self.0), said.clone());
            set_timeout(SAID_FOR, move || {
                if let Some(s) = map.upgrade()
                    && s.picking
                        .said
                        .with_untracked(|now| now.as_ref() == Some(&said))
                {
                    s.picking.said.set(None);
                }
            });
        }
        self.0.picking.said.set(Some(said));
    }

    /// What is being done takes a while: said once it has.
    pub(super) fn say_later(&self, asked: u64, words: String) {
        self.0.picking.working.set(Some(asked));
        let map = Rc::downgrade(&self.0);
        set_timeout(SAID_AFTER, move || {
            if let Some(map) = map.upgrade().map(Map)
                && map.0.picking.working.get() == Some(asked)
                && !map.0.closed.get()
            {
                map.say(Kind::Working, words);
            }
        });
    }

    /// The × beside what was said: stops what is under way.
    pub(super) fn hush(&self) {
        let p = &self.0.picking;
        p.ask();
        // Letting go of other words leaves a figure being drawn alone.
        if (p.said).with_untracked(|s| s.as_ref().is_some_and(|s| s.kind == Kind::Running)) {
            self.leave_figures();
        }
        p.said.set(None);
    }

    // ---- Copying and sending ----

    /// The names and what the session has now, if the object still has the
    /// picked cells; else lets go of them and says so. `done` is what now
    /// isn't: "copied", "sent".
    pub(super) async fn still(
        &self,
        wb: &Workbench,
        pick: &Pick,
        asked: u64,
        done: &str,
    ) -> Option<Seen> {
        match self.look_at(wb, &pick.place, asked, done).await? {
            Ok(seen) if pick.is_of(seen.positions.as_deref(), &seen.names.hash) => Some(seen),
            Ok(_) | Err(Failure::Changed) => {
                self.changed(done).await;
                None
            }
            Err(failure) => {
                self.say(Kind::Trouble, session_words(&failure, &self.name(), done)?);
                None
            }
        }
    }

    /// The names of the cells, their places in `place` and what the session
    /// has, all of this moment; `None`, having said why, when the session
    /// has ended, and when something else was asked for meanwhile.
    pub(super) async fn look_at(
        &self,
        wb: &Workbench,
        place: &CellMapPlace,
        asked: u64,
        done: &str,
    ) -> Option<Result<Seen, Failure>> {
        let s = &self.0;
        if s.ended.get_untracked() {
            let why = "The session has ended, so the cells can't be checked. Nothing was";
            self.say(Kind::Trouble, format!("{why} {done}"));
            return None;
        }
        let reader = self.reader(wb.daemon(), move |s| s.picking.asked.get() == asked);
        let have = s.names_held.borrow().clone();
        let read = reader.seen(place, have.as_ref()).await;
        (s.picking.asked.get() == asked && !s.closed.get()).then_some(read)
    }

    pub(super) async fn changed(&self, done: &str) {
        self.0.picking.set(None);
        self.say(
            Kind::Trouble,
            format!(
                "The cells of {} changed since they were picked. Nothing was {done}, and none are picked now",
                self.name()
            ),
        );
        self.arrange().await;
    }

    /// Copy Names: one a line, in the object's order.
    pub(super) fn copy_names(&self, wb: &Workbench) {
        let (map, wb) = (self.clone(), wb.clone());
        self.focus();
        wb.clone().task(async move {
            if let Some((text, words)) = map.names_to_copy(&wb).await {
                match set_clipboard_text(text).await {
                    ClipboardWrite::Failed => {
                        map.say(Kind::Trouble, "The clipboard did not take the names")
                    }
                    ClipboardWrite::Written | ClipboardWrite::Requested => {
                        map.say(Kind::Done, words)
                    }
                }
            }
        });
    }

    /// What Copy Names puts on the clipboard and says of it.
    pub(super) async fn names_to_copy(&self, wb: &Workbench) -> Option<(String, String)> {
        let p = &self.0.picking;
        let pick = p.pick.get_untracked()?;
        let asked = p.ask();
        p.said.set(None);
        self.say_later(asked, "Reading the cells' names…".into());
        let seen = self.still(wb, &pick, asked, "copied").await?;
        let made = crate::daemon::runtime()
            .spawn_blocking(move || names_text(&seen.names.data, &pick))
            .await
            .ok()?;
        if p.asked.get() != asked || self.0.closed.get() {
            return None;
        }
        p.finish();
        made.map_err(|why| self.say(Kind::Trouble, why)).ok()
    }

    /// Send to Python… or R…: looks at the session, then opens the popup.
    pub(super) fn open_send(&self, wb: &Workbench) {
        let (map, wb) = (self.clone(), wb.clone());
        wb.clone().task(async move { map.ask_send(&wb).await });
    }

    pub(super) async fn ask_send(&self, wb: &Workbench) {
        let s = &self.0;
        let p = &s.picking;
        let kind = s.description.with_untracked(|d| d.as_ref().map(|d| d.kind));
        let (Some(pick), Some(kind)) = (p.pick.get_untracked(), kind) else {
            return;
        };
        let asked = p.ask();
        p.figure.set(None);
        p.said.set(None);
        self.say_later(asked, "Looking at the session…".into());
        let Some(now) = self.in_session(wb, &pick, asked).await else {
            return;
        };
        p.finish();
        let cells = pick.cells.cells() as u64;
        let on = cells::embedding_said(&pick.place.embedding);
        let sending = wb.in_window(|| Sending {
            kind,
            cells,
            on,
            what: signal(What::List),
            name: signal(now.free_name()),
            session: signal(Rc::new(now)),
            pick,
            replace: signal(false),
            running: signal(false),
            error: signal(None),
        });
        p.sending.set(Some(Rc::new(sending)));
    }

    /// The picked cells and the session's names, of this moment.
    async fn in_session(&self, wb: &Workbench, pick: &Pick, asked: u64) -> Option<InSession> {
        let seen = self.still(wb, pick, asked, "sent").await?;
        let reader = self.reader(wb.daemon(), |_| true);
        let files = reader.files(&seen.object.folder).await;
        let of = pick.clone();
        let made = crate::daemon::runtime()
            .spawn_blocking(move || InSession::new(seen, &of, files))
            .await
            .ok()?;
        let p = &self.0.picking;
        (p.asked.get() == asked && !self.0.closed.get()).then_some(made)
    }

    /// Closes the popup, and gives the keyboard back to the map.
    pub(super) fn close_send(&self) {
        self.0.picking.ask();
        self.0.picking.sending.set(None);
        self.focus();
    }

    /// Send, in the popup: runs the code it shows, and nothing else.
    pub(super) fn send(&self, wb: &Workbench) {
        let (map, wb) = (self.clone(), wb.clone());
        wb.clone().task(async move { map.send_now(&wb).await });
    }

    pub(super) async fn send_now(&self, wb: &Workbench) {
        let p = &self.0.picking;
        let Some(sending) = p.sending.get_untracked() else {
            return;
        };
        if !wb.trusted() && matches!(self.0.source, Source::Session(_)) {
            let words = crate::window::restricted_text("run code");
            sending.error.set(Some(words));
            return;
        }
        let plan = untracked(|| sending.plan());
        let replace = plan.bad == Some(Bad::Used) && sending.replace.get_untracked();
        if sending.running.get_untracked() || (plan.bad.is_some() && !replace) {
            return;
        }
        batch(|| {
            sending.running.set(true);
            sending.error.set(None);
        });
        let asked = p.ask();
        let session = sending.session.get_untracked();
        let folder = session.object.folder.trim_end_matches('/');
        let send = CellMapSend {
            code: plan.code,
            name: sending.name.get_untracked().trim().into(),
            column: sending.what.get_untracked() == What::Column,
            replace,
            file: plan.file.map(|file| CellMapPickFile {
                path: format!("{folder}/{file}"),
                cells: sending.pick.cells.to_base64(),
                lines: session.listed.lines(),
            }),
            values: Vec::new(),
        };
        let reader = self.reader(wb.daemon(), |_| true);
        let pick = &sending.pick;
        let sent = reader.send(&pick.place, (&pick.hash, &session.names), send);
        let sent = sent.await;
        sending.running.set(false);
        // The popup closed, or other cells were picked: the run, if there
        // is one, is in the Console.
        let open = p
            .sending
            .with_untracked(|s| s.as_ref().is_some_and(|s| Rc::ptr_eq(s, &sending)));
        let why = match sent {
            Ok(_) => {
                if open {
                    p.sending.set(None);
                }
                self.show_run(wb);
                return;
            }
            Err(_) if !open => return,
            Err(Failure::Changed) => {
                self.changed("sent").await;
                return;
            }
            Err(Failure::Busy) => {
                "The session is running code. Nothing was sent; send again when it is done".into()
            }
            Err(Failure::Used) => "That name is in use by now. Nothing was sent".to_string(),
            Err(Failure::Recoloured) => "Nothing was sent".into(),
            Err(Failure::Removed | Failure::Absent) => {
                format!(
                    "{} is no longer in the session. Nothing was sent",
                    self.name()
                )
            }
            Err(Failure::Other(why)) => format!("Nothing was sent: {why}"),
            Err(Failure::Cancelled) => return,
        };
        // Its names may be others by now, and so the code.
        if let Some(now) = self.in_session(wb, pick, asked).await {
            sending.session.set(Rc::new(now));
        }
        // What else was found is said in the popup, while it is open.
        if p.sending.with_untracked(Option::is_some) {
            p.said.set(None);
            sending.error.set(Some(why));
        }
    }

    /// The Console, where the run shows as any other.
    pub(super) fn show_run(&self, wb: &Workbench) {
        let Source::Session(session) = &self.0.source else {
            return;
        };
        wb.layout.show_console.set(true);
        wb.layout.reveal(Panel::Console);
        wb.bottom.tab.set(ConsoleTab::Console);
        wb.bottom.console.follow_document(wb, session.clone());
    }
}

/// Why the session gave nothing of the object `name`, so that nothing was
/// `done`; none for what was let go of.
pub(super) fn session_words(failure: &Failure, name: &str, done: &str) -> Option<String> {
    Some(match failure {
        Failure::Cancelled => return None,
        Failure::Busy => {
            format!("The session is running code. Nothing was {done}; try again when it is done")
        }
        Failure::Removed | Failure::Absent => {
            format!("{name} is no longer in the session. Nothing was {done}")
        }
        Failure::Changed | Failure::Recoloured | Failure::Used => format!("Nothing was {done}"),
        Failure::Other(why) => {
            format!("Could not read the cells' names, so nothing was {done}: {why}")
        }
    })
}

/// The picked cells' names, one a line, and what to say of them; or why
/// there is nothing to copy.
fn names_text(names: &[Option<String>], pick: &Pick) -> Result<(String, String), String> {
    let grouped = crate::images::mix::grouped;
    let listed = Listed::new(names, &pick.cells);
    if listed.by == pick::By::Number(Why::Unwritable) {
        return Err(
            "Some of these names have a line break in them, so they can't be copied one a line"
                .into(),
        );
    }
    let mut text = String::new();
    let mut copied = 0;
    for cell in pick.cells.iter() {
        if let Some(name) = names.get(cell).and_then(Option::as_deref) {
            text.push_str(name);
            text.push('\n');
            copied += 1;
        }
    }
    if copied == 0 {
        return Err("These cells have no names to copy".into());
    }
    let word = if copied == 1 { "name" } else { "names" };
    let mut words = format!("Copied {} {word}, one a line", grouped(copied));
    let without = pick.cells.len() - copied;
    if without > 0 {
        words.push_str(&format!(". {} of the cells have none", grouped(without)));
    }
    if listed.shared > 0 {
        words.push_str(&format!(
            ". {} of them are other cells' names too",
            grouped(listed.shared)
        ));
    }
    Ok((text, words))
}
