//! The Signal tab: a genome browser drawn by Sandhill for a Bulk ATAC-seq
//! analysis, in the title bar beside the Guide (Juanjose, 2026-12-07,
//! Q940–Q947, `docs/design/done/genome-browser-plan.md`; phase 1, "See the
//! signal").
//!
//! - The daemon reads the bigWig tracks beside the files (`signal_read`,
//!   `signal_describe`, `signal_genes`, `signal_find_gene`,
//!   `signal_regions`); the Mac keeps what it read in pieces of 1,024
//!   columns at powers of two bases a column, a screen fetched ahead on
//!   each side, at most 64 MB, nothing on disk (section 3).
//! - One track for each group in the order of Your samples' Levels, in
//!   the project's colours, all on one scale; Every sample adds each
//!   sample's track under its group. Open regions and the genes of the
//!   run's own annotation under them (sections 4 and 5).
//! - Dragging, two fingers, a pinch, ⌘-scroll and − and + move and zoom;
//!   ← and → move a third of a screen; ⌘F goes to the field.
//! - What is drawn stays while new pieces come, stretched when zoomed;
//!   the running mark shows after a third of a second of waiting, its
//!   time from 3 seconds (Q1294); with
//!   the server away the footer says so and places read before can still
//!   be looked at.
//! - Phase 2, "Step through the changed regions": the Changed regions
//!   row, the list under the tracks with its order and filter, ↑ and ↓,
//!   the band on the region chosen, and the Guide's short table
//!   (`changed`, `list`).
//! - `place`: the arithmetic, with no screen; `ui`: the views; `colour`:
//!   the groups' colours; `checks`: the check aid's `signal` commands.

pub mod changed;
pub(crate) mod checks;
pub mod colour;
pub mod copy;
mod list;
pub mod place;
mod ui;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, SignalChangedPage, SignalColumns, SignalDescription, SignalFound, SignalGene,
    SignalGenes, SignalRegions, decode_signal,
};

use crate::layout::Panel;
use crate::workbench::Workbench;
use place::{Piece, Typed, Window};

pub use list::change_colours;
pub use ui::{tab, view_in_editor};

/// What the Mac keeps of the tracks, at most (section 3).
const KEPT_BYTES: usize = 64 * 1024 * 1024;
/// The wait before the running mark shows (section 3, "Slow").
const SPINNER_AFTER: Duration = Duration::from_millis(333);
/// A drag asks for what it shows once it rests this long, so a fast drag
/// asks only for where it ends (section 3).
const DRAG_REST: Duration = Duration::from_millis(120);
/// Going to a place takes this long (section 5, "The look").
const GO_SECONDS: f64 = 0.2;

/// What the daemon said the analysis has.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Described {
    #[default]
    Idle,
    Reading,
    Ready(Rc<SignalDescription>),
    Failed(String),
}

/// One drawn track: a group's, or a sample's under it.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: String,
    /// Under the name: "3 samples together", "mean of 3 samples", "left
    /// out".
    pub under: Option<String>,
    pub group: String,
    pub colour: AdaptiveColor,
    /// Its files: one, or its samples' when the run has no group track
    /// (the daemon's answers are averaged here).
    pub paths: Vec<String>,
    /// A group's row (taller, bolder).
    pub group_row: bool,
    /// A sample left out in Read quality: drawn faint.
    pub faint: bool,
    /// A ChIP-seq control's row: grey, under the group it serves, never in
    /// the group's mean (`docs/design/chip-cut-plan.md`, section 11).
    pub control: bool,
    /// What its values are multiplied by: 2 for a CUT&RUN or CUT&Tag IgG
    /// nf-core halved, drawn at its own size (Q1188); else 1.
    pub scale: f32,
}

/// The controls' grey, in Light and Dark alike.
const CONTROL_GREY: &str = "#8c8c8c";

/// A piece of one track as the daemon answered it.
struct Kept {
    start: u32,
    end: u32,
    columns: u32,
    mean: Vec<f32>,
    max: Vec<f32>,
    used: Cell<u64>,
}

impl Kept {
    fn bytes(&self) -> usize {
        (self.mean.len() + self.max.len()) * 4 + 64
    }
}

/// The pieces kept on the Mac, those asked for, and the tracks that
/// can't be read.
#[derive(Default)]
struct Cache {
    pieces: HashMap<(String, Piece), Kept>,
    asked: HashSet<(String, Piece)>,
    failed: HashMap<String, String>,
    /// Each file's size and date when last read: a change drops its
    /// pieces (a run done again).
    files: HashMap<String, (u64, i64)>,
    clock: u64,
    bytes: usize,
}

impl Cache {
    fn get(&self, path: &str, piece: Piece) -> Option<&Kept> {
        let kept = self.pieces.get(&(path.to_owned(), piece))?;
        kept.used.set(self.clock);
        Some(kept)
    }

    fn has(&self, path: &str, piece: Piece) -> bool {
        self.pieces.contains_key(&(path.to_owned(), piece))
    }

    fn keep(&mut self, path: &str, piece: Piece, answer: &SignalColumns, at: usize) {
        let track = &answer.tracks[at];
        self.asked.remove(&(path.to_owned(), piece));
        if let Some(error) = &track.error {
            self.failed.insert(path.to_owned(), error.clone());
            return;
        }
        self.failed.remove(path);
        let stamp = (track.size, track.mtime_ms);
        if self
            .files
            .insert(path.to_owned(), stamp)
            .is_some_and(|was| was != stamp)
        {
            let gone: Vec<_> = self
                .pieces
                .keys()
                .filter(|(p, _)| p == path)
                .cloned()
                .collect();
            for key in gone {
                if let Some(kept) = self.pieces.remove(&key) {
                    self.bytes -= kept.bytes();
                }
            }
        }
        let (Ok(mean), Ok(max)) = (decode_signal(&track.mean), decode_signal(&track.max)) else {
            return;
        };
        self.clock += 1;
        let kept = Kept {
            start: answer.start,
            end: answer.end,
            columns: answer.columns,
            mean,
            max,
            used: Cell::new(self.clock),
        };
        self.bytes += kept.bytes();
        if let Some(old) = self.pieces.insert((path.to_owned(), piece), kept) {
            self.bytes -= old.bytes();
        }
        while self.bytes > KEPT_BYTES && self.pieces.len() > 1 {
            let Some(oldest) = self
                .pieces
                .iter()
                .min_by_key(|(_, kept)| kept.used.get())
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            if let Some(kept) = self.pieces.remove(&oldest) {
                self.bytes -= kept.bytes();
            }
        }
    }
}

/// A stretch of one row's signal ready to draw: bases `from..to` at
/// `mean`, its highest `max`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    pub from: f64,
    pub to: f64,
    pub mean: f32,
    pub max: f32,
}

/// The genes or regions last answered, with the stretch they cover.
#[derive(Clone, Debug, PartialEq)]
pub struct Answered<T> {
    pub chromosome: String,
    pub start: f64,
    pub end: f64,
    /// The view's width when asked: regions are joined by it, genes are
    /// plain bars far out.
    pub width: f64,
    pub value: Rc<T>,
}

impl<T> Answered<T> {
    fn covers(&self, w: &Window, same_width: bool) -> bool {
        self.chromosome == w.chromosome
            && self.start <= w.start
            && self.end >= w.end()
            && (!same_width || (w.width / self.width).log2().abs() < 1.0)
    }
}

/// One project's Signal tab. Cheap to copy around.
#[derive(Clone)]
pub struct SignalTab(Rc<Inner>);

pub struct Inner {
    /// The tab is in the title bar.
    pub open: Signal<bool>,
    /// It is in front, in the editor's place.
    pub shown: Signal<bool>,
    pub described: Signal<Described>,
    pub window: Signal<Option<Window>>,
    /// Every sample, else one track for each group.
    pub every: Signal<bool>,
    /// The tracks' area: its width for the signal and its height.
    pub area: Signal<(f64, f64)>,
    /// The pointer's place across the signal, in points.
    pub pointer: Signal<Option<f64>>,
    /// The field's text, what it found, and what it says under it.
    pub text: Signal<String>,
    pub found: Signal<Vec<SignalFound>>,
    pub field_note: Signal<Option<String>>,
    /// After a gene search that left some of its changed regions out of
    /// view: the window it went to and the bar's line, "2 more changed
    /// regions of KLK3 lie farther away" (Juanjose, 2026-12-14), said while
    /// that window is in view.
    pub gene_more: Signal<Option<(Window, String)>>,
    /// The latest gene search, so an answer for an earlier one is dropped.
    gene_asked: Cell<u64>,
    pub editing: Signal<bool>,
    pub field: ElementRef,
    cache: RefCell<Cache>,
    /// Bumped as pieces come, so what draws them draws again.
    pub arrived: Signal<u64>,
    pub genes: Signal<Option<Answered<SignalGenes>>>,
    pub regions: Signal<Option<Answered<SignalRegions>>>,
    genes_asked: RefCell<Option<(String, f64, f64, bool)>>,
    regions_asked: RefCell<Option<(String, f64, f64, f64)>>,
    pub genes_failed: Signal<Option<String>>,
    /// The genes are being made or read the first time.
    pub genes_reading: Signal<bool>,
    /// A read for what is in view has waited past a third of a second.
    pub waiting: Signal<bool>,
    /// The last read failed for want of the connection.
    pub away: Signal<bool>,
    /// A drag is moving the view.
    pub dragging: Signal<bool>,
    moved_at: Cell<u64>,
    /// The project the tab belongs to, as last opened.
    project: RefCell<Option<String>>,
    /// A place asked for before the tracks were described.
    pending: RefCell<Option<String>>,
    pub detached: Signal<bool>,
    window_handle: RefCell<Option<nsh_core::element::desktop::WindowRef>>,
    /// The check aid's count of track pictures drawn, and of tracks.
    pub drawn: Cell<u64>,
    pub rows_shown: Cell<usize>,
    /// The changed regions: the list, the region chosen, the Changed
    /// regions row and the Guide's short table (phase 2).
    pub changes: changed::Changes,
    /// Save as Figure's drawing, or why it didn't draw (phase 3).
    pub saving: Signal<Option<crate::quick::guided::signal_figures::Saving>>,
    /// Copy the Tracks to This Mac's review, while it shows (phase 4).
    pub copy_review: Signal<Option<copy::Review>>,
    /// A copy is under way, and how the last one ended.
    pub copying: Signal<bool>,
    pub copied: RefCell<Option<copy::Copied>>,
    /// The copy's card in the window's stack, while it is under way.
    pub copy_card: Cell<Option<u64>>,
}

impl Inner {
    /// Nothing is asked of the daemon for the tracks.
    pub fn cache_quiet(&self) -> bool {
        self.cache.borrow().asked.is_empty()
    }

    /// The pieces kept on the Mac.
    pub fn kept_count(&self) -> usize {
        self.cache.borrow().pieces.len()
    }

    /// The tracks drawn.
    pub fn rows_drawn(&self) -> usize {
        self.rows_shown.get()
    }
}

impl Default for SignalTab {
    fn default() -> Self {
        Self::new()
    }
}

impl SignalTab {
    pub fn new() -> Self {
        SignalTab(Rc::new(Inner {
            open: signal(false),
            shown: signal(false),
            described: signal(Described::Idle),
            window: signal(None),
            every: signal(false),
            area: signal((0.0, 0.0)),
            pointer: signal(None),
            text: signal(String::new()),
            found: signal(Vec::new()),
            field_note: signal(None),
            gene_more: signal(None),
            gene_asked: Cell::new(0),
            editing: signal(false),
            field: element_ref(),
            cache: RefCell::default(),
            arrived: signal(0),
            genes: signal(None),
            regions: signal(None),
            genes_asked: RefCell::default(),
            regions_asked: RefCell::default(),
            genes_failed: signal(None),
            genes_reading: signal(false),
            waiting: signal(false),
            away: signal(false),
            dragging: signal(false),
            moved_at: Cell::new(0),
            project: RefCell::default(),
            pending: RefCell::default(),
            detached: signal(false),
            window_handle: RefCell::default(),
            drawn: Cell::new(0),
            rows_shown: Cell::new(0),
            changes: changed::Changes::default(),
            saving: signal(None),
            copy_review: signal(None),
            copying: signal(false),
            copied: RefCell::default(),
            copy_card: Cell::new(None),
        }))
    }

    pub fn inner(&self) -> &Inner {
        &self.0
    }

    /// What Save as Figure saves (phase 3): the stretch on screen in whole
    /// bases, its columns' width, Groups or Every sample, and the genes
    /// whose lines are in view (far out, the protein-coding ones the tab
    /// draws as bars), named after the gene in view or the place.
    pub fn saved_view(
        &self,
        _wb: &Workbench,
    ) -> Option<crate::quick::guided::signal_figures::SavedView> {
        let w = self.0.window.get_untracked()?;
        let d = self.description_untracked()?;
        let points = self.0.area.get_untracked().0.max(1.0);
        let (start, end) = w.bases();
        let far = w.width > place::GENES_AS_BARS;
        let genes: Vec<SignalGene> = self
            .genes_in_view(&w)
            .into_iter()
            .filter(|gene| {
                let (s, e) = place::drawn_span(gene);
                u64::from(e) > u64::from(start)
                    && u64::from(s) < u64::from(end)
                    && (!far || gene.kind == "protein_coding")
            })
            .take(500)
            .collect();
        let name = place::figure_name(&genes, &w, &self.0.text.get_untracked());
        Some(crate::quick::guided::signal_figures::SavedView {
            name,
            place: sandhill_proto::SignalPlace {
                chromosome: w.chromosome.clone(),
                start,
                end,
                detail: place::detail(w.width / points),
            },
            every: self.0.every.get_untracked(),
            genes,
            annotation: d.genes.annotation.clone(),
            genome: d.genome.clone(),
        })
    }

    /// The description, once read.
    pub fn description(&self) -> Option<Rc<SignalDescription>> {
        match self.0.described.get() {
            Described::Ready(d) => Some(d),
            _ => None,
        }
    }

    fn description_untracked(&self) -> Option<Rc<SignalDescription>> {
        match self.0.described.get_untracked() {
            Described::Ready(d) => Some(d),
            _ => None,
        }
    }

    /// The length of `chromosome`, as the tracks' headers give it.
    pub fn length_of(&self, chromosome: &str) -> Option<f64> {
        let d = self.description_untracked()?;
        d.chromosomes
            .iter()
            .find(|c| c.name == chromosome)
            .map(|c| f64::from(c.length))
    }

    fn chromosome_names(&self) -> Vec<String> {
        self.description_untracked()
            .map(|d| d.chromosomes.iter().map(|c| c.name.clone()).collect())
            .unwrap_or_default()
    }

    /// Shows `w`, kept inside its chromosome.
    pub fn go(&self, w: Window) {
        let Some(length) = self.length_of(&w.chromosome) else {
            return;
        };
        let to = w.clamped(length);
        let mark = self.0.moved_at.get() + 1;
        self.0.moved_at.set(mark);
        // Along the same chromosome the view moves there in about 0.2 s,
        // easing out with no bounce; at once under Reduce Motion or to
        // another chromosome (section 5, "The look").
        let from = self
            .0
            .window
            .get_untracked()
            .filter(|f| f.chromosome == to.chromosome && *f != to);
        let Some(from) = from.filter(|_| crate::look::motion::moves()) else {
            self.0.window.set(Some(to));
            return;
        };
        let tab = self.clone();
        // Reads wait for the view to rest, as during a drag.
        self.0.dragging.set(true);
        drop(spawn(async move {
            let started = std::time::Instant::now();
            loop {
                next_frame().await;
                if tab.0.moved_at.get() != mark {
                    // Another move took over (a drag, another place).
                    return;
                }
                let t = (started.elapsed().as_secs_f64() / GO_SECONDS).min(1.0);
                tab.0.window.set(Some(place::between(&from, &to, t)));
                if t >= 1.0 {
                    break;
                }
            }
            tab.0.dragging.set(false);
        }));
    }

    /// Zoomed by `factor` about the point at `fraction` of the width.
    pub fn zoom(&self, factor: f64, fraction: f64) {
        let Some(w) = self.0.window.get_untracked() else {
            return;
        };
        let Some(length) = self.length_of(&w.chromosome) else {
            return;
        };
        self.0.window.set(Some(w.zoomed(factor, fraction, length)));
    }

    /// Moved by `points` of the signal's width (positive shows what is
    /// to the right).
    pub fn pan_points(&self, points: f64) {
        let Some(w) = self.0.window.get_untracked() else {
            return;
        };
        let width = self.0.area.get_untracked().0.max(1.0);
        self.pan_from(&w, points * w.width / width);
    }

    fn pan_from(&self, from: &Window, bases: f64) {
        let Some(length) = self.length_of(&from.chromosome) else {
            return;
        };
        self.0.window.set(Some(from.moved(bases, length)));
        self.0.moved_at.set(self.0.moved_at.get() + 1);
    }

    /// The rows drawn now, in order (tracked).
    pub fn rows(&self, wb: &Workbench) -> Vec<Row> {
        let Some(d) = self.description() else {
            return Vec::new();
        };
        let every = self.0.every.get();
        let (levels, colours) = levels_and_colours(wb, &d);
        rows_of(&d, &levels, &colours, every)
    }

    /// What `row` shows over the view, from the pieces kept: at the
    /// view's detail where read, else a finer or coarser piece read
    /// before, stretched (tracked by `arrived`).
    pub fn columns(&self, row: &Row, w: &Window, points: f64) -> Vec<Column> {
        let mut out = self.read_columns(row, w, points);
        if (row.scale - 1.0).abs() > f32::EPSILON {
            for column in &mut out {
                column.mean *= row.scale;
                column.max *= row.scale;
            }
        }
        out
    }

    fn read_columns(&self, row: &Row, w: &Window, points: f64) -> Vec<Column> {
        let _ = self.0.arrived.get();
        let Some(length) = self.length_of(&w.chromosome) else {
            return Vec::new();
        };
        let length = length as u32;
        let detail = place::detail(w.width / points.max(1.0));
        let cache = self.0.cache.borrow();
        let mut out = Vec::new();
        for piece in place::pieces(w.start, w.end(), 0.0, detail, length) {
            let Some((ps, pe, _)) = piece.span(length) else {
                continue;
            };
            if let Some(columns) = piece_columns(&cache, &row.paths, piece) {
                out.extend(columns);
                continue;
            }
            // Read before at another detail: coarser first (whole), then
            // finer.
            let mut others: Vec<u32> = (1..=6).map(|k| detail << k).collect();
            others.extend(
                (1..=6)
                    .filter_map(|k| detail.checked_shr(k))
                    .filter(|d| *d >= 1),
            );
            for other in others {
                let found: Vec<Column> =
                    place::pieces(f64::from(ps), f64::from(pe), 0.0, other, length)
                        .into_iter()
                        .filter_map(|p| piece_columns(&cache, &row.paths, p))
                        .flatten()
                        .filter(|c| c.to > f64::from(ps) && c.from < f64::from(pe))
                        .map(|c| Column {
                            from: c.from.max(f64::from(ps)),
                            to: c.to.min(f64::from(pe)),
                            ..c
                        })
                        .collect();
                if !found.is_empty() {
                    out.extend(found);
                    break;
                }
            }
        }
        out
    }

    /// Why `row` can't be drawn: its file is gone or isn't a track.
    pub fn row_failure(&self, row: &Row) -> Option<String> {
        let _ = self.0.arrived.get();
        let cache = self.0.cache.borrow();
        row.paths.iter().find_map(|p| cache.failed.get(p).cloned())
    }

    /// Asks the daemon for the pieces the view needs that aren't kept or
    /// asked for yet, a screen ahead on each side.
    fn want(&self, wb: &Workbench, rows: &[Row]) {
        let Some(w) = self.0.window.get_untracked() else {
            return;
        };
        let Some(length) = self.length_of(&w.chromosome) else {
            return;
        };
        let length = length as u32;
        let points = self.0.area.get_untracked().0;
        if points < 1.0 {
            return;
        }
        let Some(daemon) = wb.daemon() else {
            self.0.away.set(true);
            return;
        };
        let detail = place::detail(w.width / points);
        let paths: Vec<String> = {
            let mut seen = HashSet::new();
            rows.iter()
                .flat_map(|r| r.paths.iter().cloned())
                .filter(|p| seen.insert(p.clone()))
                .collect()
        };
        // What is in view first, then the margins.
        let mut list = place::pieces(w.start, w.end(), 0.0, detail, length);
        for piece in place::pieces(w.start, w.end(), w.width, detail, length) {
            if !list.contains(&piece) {
                list.push(piece);
            }
        }
        for piece in list {
            let missing: Vec<String> = {
                let cache = self.0.cache.borrow();
                paths
                    .iter()
                    .filter(|p| {
                        !cache.has(p, piece)
                            && !cache.asked.contains(&((*p).clone(), piece))
                            && !cache.failed.contains_key(*p)
                    })
                    .cloned()
                    .collect()
            };
            if missing.is_empty() {
                continue;
            }
            let Some((start, end, columns)) = piece.span(length) else {
                continue;
            };
            {
                let mut cache = self.0.cache.borrow_mut();
                for p in &missing {
                    cache.asked.insert((p.clone(), piece));
                }
            }
            let call = daemon.call::<SignalColumns>(Call::SignalRead {
                tracks: missing.clone(),
                chromosome: w.chromosome.clone(),
                start,
                end,
                columns,
            });
            let tab = self.clone();
            wb.task(async move {
                match call.await {
                    Ok(answer) => {
                        {
                            let mut cache = tab.0.cache.borrow_mut();
                            for (at, p) in missing.iter().enumerate() {
                                if at < answer.tracks.len() {
                                    cache.keep(p, piece, &answer, at);
                                }
                            }
                        }
                        tab.0.away.set(false);
                    }
                    Err(_) => {
                        let mut cache = tab.0.cache.borrow_mut();
                        for p in &missing {
                            cache.asked.remove(&(p.clone(), piece));
                        }
                        drop(cache);
                        tab.0.away.set(true);
                    }
                }
                tab.0.arrived.set(tab.0.arrived.get_untracked() + 1);
                tab.check_waiting(&rows_paths(&missing));
            });
        }
        // The running mark shows if what is in view still waits after a
        // third of a second.
        let tab = self.clone();
        let in_view = place::pieces(w.start, w.end(), 0.0, detail, length);
        wb.task(async move {
            timer(SPINNER_AFTER).await;
            let still = {
                let cache = tab.0.cache.borrow();
                in_view.iter().any(|piece| {
                    paths
                        .iter()
                        .any(|p| cache.asked.contains(&(p.clone(), *piece)))
                })
            };
            if still {
                tab.0.waiting.set(true);
            }
        });
    }

    fn check_waiting(&self, _paths: &[String]) {
        let still = !self.0.cache.borrow().asked.is_empty();
        if !still && self.0.waiting.get_untracked() {
            self.0.waiting.set(false);
        }
    }

    /// Asks for the genes and the open regions of the view and a screen
    /// on each side, unless the last answers cover it.
    fn want_annotations(&self, wb: &Workbench) {
        let Some(w) = self.0.window.get_untracked() else {
            return;
        };
        let Some(d) = self.description_untracked() else {
            return;
        };
        let Some(daemon) = wb.daemon() else {
            return;
        };
        let Some(project) = self.0.project.borrow().clone() else {
            return;
        };
        let Some(length) = self.length_of(&w.chromosome) else {
            return;
        };
        let (from, to) = (
            (w.start - w.width).max(0.0).floor(),
            (w.end() + w.width).min(length).ceil(),
        );
        // Genes.
        let coding_only = w.width > place::GENES_AS_BARS;
        let covered = self.0.genes.with_untracked(|g| {
            g.as_ref().is_some_and(|g| {
                g.covers(&w, false) && (g.width > place::GENES_AS_BARS) == coding_only
            })
        });
        let asked = self.0.genes_asked.borrow().clone();
        let same_ask = asked.is_some_and(|(c, s, e, only)| {
            c == w.chromosome && s <= w.start && e >= w.end() && only == coding_only
        });
        if !covered && !same_ask && d.genes.error.is_none() {
            *self.0.genes_asked.borrow_mut() = Some((w.chromosome.clone(), from, to, coding_only));
            if !d.genes.ready && self.0.genes.with_untracked(Option::is_none) {
                self.0.genes_reading.set(true);
            }
            let call = daemon.call::<SignalGenes>(Call::SignalGenes {
                project: project.clone(),
                chromosome: w.chromosome.clone(),
                start: from as u32,
                end: to as u32,
                coding_only,
            });
            let (tab, chromosome, width) = (self.clone(), w.chromosome.clone(), w.width);
            wb.task(async move {
                let answer = call.await;
                tab.0.genes_reading.set(false);
                match answer {
                    Ok(genes) => {
                        tab.0.genes_failed.set(None);
                        tab.0.genes.set(Some(Answered {
                            chromosome,
                            start: from,
                            end: to,
                            width,
                            value: Rc::new(genes),
                        }));
                    }
                    Err(error) => {
                        *tab.0.genes_asked.borrow_mut() = None;
                        let said = format!("{error:#}");
                        if !said.contains("connection") {
                            tab.0.genes_failed.set(Some(said));
                        }
                    }
                }
            });
        }
        // Changed regions.
        self.want_bars(wb, &w, from, to);
        // Open regions.
        let Some(regions) = d.regions.clone() else {
            return;
        };
        let covered = self
            .0
            .regions
            .with_untracked(|r| r.as_ref().is_some_and(|r| r.covers(&w, true)));
        let asked = self.0.regions_asked.borrow().clone();
        let same_ask = asked.is_some_and(|(c, s, e, width)| {
            c == w.chromosome
                && s <= w.start
                && e >= w.end()
                && (w.width / width).log2().abs() < 1.0
        });
        if !covered && !same_ask {
            *self.0.regions_asked.borrow_mut() = Some((w.chromosome.clone(), from, to, w.width));
            let points = self.0.area.get_untracked().0.max(100.0);
            let columns = ((to - from) / w.width * points).clamp(1.0, 30_000.0) as u32;
            let call = daemon.call::<SignalRegions>(Call::SignalRegions {
                path: regions,
                chromosome: w.chromosome.clone(),
                start: from as u32,
                end: to as u32,
                columns,
            });
            let (tab, chromosome, width) = (self.clone(), w.chromosome.clone(), w.width);
            wb.task(async move {
                match call.await {
                    Ok(found) => tab.0.regions.set(Some(Answered {
                        chromosome,
                        start: from,
                        end: to,
                        width,
                        value: Rc::new(found),
                    })),
                    Err(_) => *tab.0.regions_asked.borrow_mut() = None,
                }
            });
        }
    }

    /// The genes in view to draw, from the last answer (tracked).
    pub fn genes_in_view(&self, w: &Window) -> Vec<SignalGene> {
        self.0.genes.with(|g| {
            g.as_ref()
                .filter(|g| g.chromosome == w.chromosome)
                .map(|g| {
                    g.value
                        .genes
                        .iter()
                        .filter(|gene| {
                            f64::from(gene.end) > w.start && f64::from(gene.start) < w.end()
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default()
        })
    }

    /// The open regions in view, from the last answer (tracked).
    pub fn regions_in_view(&self, w: &Window) -> Vec<(u32, u32)> {
        self.0.regions.with(|r| {
            r.as_ref()
                .filter(|r| r.chromosome == w.chromosome)
                .map(|r| {
                    r.value
                        .regions
                        .iter()
                        .filter(|(s, e)| f64::from(*e) > w.start && f64::from(*s) < w.end())
                        .copied()
                        .collect()
                })
                .unwrap_or_default()
        })
    }

    /// Goes where the field says: a place, or the first gene found.
    pub fn go_to_typed(&self, wb: &Workbench) {
        let text = self.0.text.get_untracked();
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let names = self.chromosome_names();
        match place::parse_place(&text, &names) {
            Some(Typed::Stretch {
                chromosome,
                start,
                end,
            }) => {
                self.0.field_note.set(None);
                self.0.found.set(Vec::new());
                self.go(Window {
                    chromosome,
                    start: f64::from(start),
                    width: f64::from(end - start).max(place::LEAST_BASES),
                });
                return;
            }
            Some(Typed::Base { chromosome, at }) => {
                self.0.field_note.set(None);
                self.0.found.set(Vec::new());
                let width = place::LEAST_GENE_VIEW;
                self.go(Window {
                    chromosome,
                    start: f64::from(at) - width / 2.0,
                    width,
                });
                return;
            }
            None => {}
        }
        // The first gene found that the tracks have a chromosome for.
        let (Some(daemon), Some(project)) = (wb.daemon(), self.0.project.borrow().clone()) else {
            return;
        };
        let call = daemon.call::<Vec<SignalFound>>(Call::SignalFindGene {
            project,
            text: text.clone(),
        });
        let tab = self.clone();
        let wb = wb.clone();
        wb.clone().task(async move {
            match call.await {
                Ok(found) => match found
                    .iter()
                    .find(|f| tab.length_of(&f.chromosome).is_some())
                {
                    Some(gene) => tab.go_to_gene(&wb, gene),
                    None => tab.0.field_note.set(Some(format!("No gene named {text}"))),
                },
                Err(error) => tab.0.field_note.set(Some(format!("{error:#}"))),
            }
        });
    }

    /// Shows a gene whole, with room on each side, and the changed regions
    /// that belong to it (Juanjose, 2026-12-14): the daemon says which
    /// (`SignalChangedNear`), then the view moves once, to the gene and
    /// the nearest of them within 100 kb (`place::around_gene_and_regions`);
    /// the bar says how many more lie farther away. Without an answer, or
    /// before Find changed regions has run, the gene alone, as before.
    pub fn go_to_gene(&self, wb: &Workbench, gene: &SignalFound) {
        let Some(length) = self.length_of(&gene.chromosome) else {
            return;
        };
        self.0.field_note.set(None);
        self.0.found.set(Vec::new());
        self.0.gene_more.set(None);
        self.0.text.set(gene.name.clone());
        let alone = place::around_gene(&gene.chromosome, gene.start, gene.end, length);
        let (Some(daemon), Some(project)) = (wb.daemon(), self.0.project.borrow().clone()) else {
            self.go(alone);
            return;
        };
        let asked = self.0.gene_asked.get() + 1;
        self.0.gene_asked.set(asked);
        let call = daemon.call::<SignalChangedPage>(Call::SignalChangedNear {
            project,
            gene: gene.name.clone(),
            chromosome: gene.chromosome.clone(),
            start: gene.start,
            end: gene.end,
        });
        let (tab, gene) = (self.clone(), gene.clone());
        wb.task(async move {
            let answer = call.await;
            if tab.0.gene_asked.get() != asked {
                return;
            }
            let near = answer.ok().filter(|page| page.ran && page.total > 0);
            let Some(page) = near else {
                tab.go(alone);
                return;
            };
            let regions: Vec<(u32, u32)> = page
                .rows
                .iter()
                .filter(|r| r.chromosome == gene.chromosome)
                .map(|r| (r.start, r.end))
                .collect();
            let (window, more) = place::around_gene_and_regions(
                &gene.chromosome,
                gene.start,
                gene.end,
                &regions,
                page.total as usize,
                length,
            );
            if more > 0 {
                tab.0.gene_more.set(Some((
                    window.clone().clamped(length),
                    place::more_regions_said(more, &gene.name, page.chip),
                )));
            }
            tab.go(window);
        });
    }

    /// The field's suggestions for what is typed.
    pub fn suggest(&self, wb: &Workbench, text: String) {
        let names = self.chromosome_names();
        if text.trim().is_empty() || place::parse_place(&text, &names).is_some() {
            self.0.found.set(Vec::new());
            return;
        }
        let (Some(daemon), Some(project)) = (wb.daemon(), self.0.project.borrow().clone()) else {
            return;
        };
        let call = daemon.call::<Vec<SignalFound>>(Call::SignalFindGene {
            project,
            text: text.clone(),
        });
        let tab = self.clone();
        wb.task(async move {
            if let Ok(found) = call.await
                && tab.0.text.get_untracked() == text
            {
                let found: Vec<SignalFound> = found
                    .into_iter()
                    .filter(|f| tab.length_of(&f.chromosome).is_some())
                    .collect();
                tab.0.found.set(found);
            }
        });
    }

    /// Reads what the analysis has, then shows the place saved for it,
    /// else GAPDH, else the first chromosome's second megabase.
    fn describe(&self, wb: &Workbench, project: String) {
        let Some(daemon) = wb.daemon() else {
            self.0.described.set(Described::Failed(format!(
                "Not connected to {}.",
                device_said(&wb.host)
            )));
            return;
        };
        self.0.described.set(Described::Reading);
        let call = daemon.call::<SignalDescription>(Call::SignalDescribe {
            project: project.clone(),
        });
        let tab = self.clone();
        let wb = wb.clone();
        wb.clone().task(async move {
            let answer = match call.await {
                Ok(d) => d,
                Err(error) => {
                    tab.0.described.set(Described::Failed(format!("{error:#}")));
                    return;
                }
            };
            tab.0.described.set(Described::Ready(Rc::new(answer)));
            // The changed regions are listed under the tracks.
            tab.load_list(&wb);
            // A region asked for from the Guide decides the first place.
            if tab.0.changes.finding() {
                return;
            }
            if let Some(place) = tab.0.pending.borrow_mut().take() {
                tab.0.text.set(place);
                tab.go_to_typed(&wb);
                return;
            }
            if tab.0.window.get_untracked().is_some() {
                return;
            }
            tab.first_place(&wb);
        });
    }

    /// The place saved for this analysis, else GAPDH, else the first
    /// chromosome's second megabase.
    fn first_place(&self, wb: &Workbench) {
        let Some(project) = self.0.project.borrow().clone() else {
            return;
        };
        let saved = crate::settings::project_signal(&wb.host, &project);
        if let Some(said) = saved["place"].as_str()
            && let Some(Typed::Stretch {
                chromosome,
                start,
                end,
            }) = place::parse_place(said, &self.chromosome_names())
        {
            self.go(Window {
                chromosome,
                start: f64::from(start),
                width: f64::from(end - start),
            });
            return;
        }
        self.0.text.set("GAPDH".into());
        self.go_to_typed(wb);
        self.0.text.set(String::new());
        if self.0.window.get_untracked().is_none()
            && let Some(first) = self.chromosome_names().first().cloned()
        {
            self.go(Window {
                chromosome: first,
                start: 1_000_000.0,
                width: 100_000.0,
            });
        }
    }

    /// Saves where the tab is and how it shows, for this analysis.
    fn remember(&self, wb: &Workbench) {
        let Some(project) = self.0.project.borrow().clone() else {
            return;
        };
        // Before anything is in view, the place saved stays.
        let saved = crate::settings::project_signal(&wb.host, &project);
        let place = self
            .0
            .window
            .get_untracked()
            .map(|w| w.said())
            .or_else(|| saved["place"].as_str().map(str::to_owned));
        crate::settings::save_project_signal(
            &wb.host,
            &project,
            serde_json::json!({
                "open": self.0.open.get_untracked(),
                "place": place,
                "every": self.0.every.get_untracked(),
                "list": self.0.changes.height.get_untracked(),
            }),
        );
    }

    /// The list's height as it was left for this analysis.
    fn restore_list_height(&self, saved: &serde_json::Value) {
        if let Some(h) = saved["list"].as_f64().filter(|h| h.is_finite()) {
            self.0.changes.height.set(h.max(changed::LIST_LEAST));
        }
    }

    /// Forgets what was read for another project.
    fn reset(&self) {
        batch(|| {
            self.0.open.set(false);
            self.0.shown.set(false);
            self.0.described.set(Described::Idle);
            self.0.window.set(None);
            self.0.genes.set(None);
            self.0.regions.set(None);
            self.0.found.set(Vec::new());
            self.0.field_note.set(None);
            self.0.text.set(String::new());
            self.0.waiting.set(false);
            self.0.away.set(false);
        });
        *self.0.cache.borrow_mut() = Cache::default();
        *self.0.genes_asked.borrow_mut() = None;
        *self.0.regions_asked.borrow_mut() = None;
        self.0.changes.reset();
        self.0.copy_review.set(None);
    }
}

/// The rows of `d` in the order of `levels` (then any other group, in the
/// tracks' order), coloured by `colours`; each group's samples under it
/// with `every`.
pub fn rows_of(
    d: &SignalDescription,
    levels: &[String],
    colours: &sandhill_proto::QuickColours,
    every: bool,
) -> Vec<Row> {
    let groups = group_order(d, levels);
    let mut rows = Vec::new();
    for (at, group) in groups.iter().enumerate() {
        let colour = colour::group(&colours.group(group, at, groups.len()));
        let samples: Vec<_> = d
            .tracks
            .iter()
            .filter(|t| &t.group == group && t.sample.is_some() && t.control.is_none())
            .collect();
        let controls: Vec<_> = d
            .tracks
            .iter()
            .filter(|t| &t.group == group && t.control.is_some())
            .collect();
        let kept: Vec<_> = samples
            .iter()
            .filter(|t| {
                !d.left_out
                    .iter()
                    .any(|left| Some(left) == t.sample.as_ref())
            })
            .collect();
        let group_track = d
            .tracks
            .iter()
            .find(|t| &t.group == group && t.sample.is_none() && t.control.is_none());
        let n = samples.len();
        let (paths, under) = match group_track {
            Some(t) => (
                vec![t.path.clone()],
                (n > 0)
                    .then(|| format!("{n} {} together", if n == 1 { "sample" } else { "samples" })),
            ),
            None => (
                kept.iter().map(|t| t.path.clone()).collect(),
                Some(format!(
                    "mean of {} {}",
                    kept.len(),
                    if kept.len() == 1 { "sample" } else { "samples" }
                )),
            ),
        };
        if !paths.is_empty() {
            rows.push(Row {
                name: group.clone(),
                under,
                group: group.clone(),
                colour,
                paths,
                group_row: true,
                faint: false,
                control: false,
                scale: 1.0,
            });
        }
        if every {
            for t in samples {
                let name = t.sample.clone().unwrap_or_default();
                let left = d.left_out.contains(&name);
                rows.push(Row {
                    name,
                    under: left.then(|| "left out".to_string()),
                    group: group.clone(),
                    colour,
                    paths: vec![t.path.clone()],
                    group_row: false,
                    faint: left,
                    control: false,
                    scale: 1.0,
                });
            }
        }
        // The group's controls, grey under it: together in Groups, one by
        // one in Every sample.
        if let Some(kind) = controls.first().and_then(|t| t.control) {
            let grey = colour::group(CONTROL_GREY);
            let word = match kind {
                sandhill_proto::ChipControlKind::InputDna => "input",
                sandhill_proto::ChipControlKind::Igg => "IgG",
            };
            let n = controls.len();
            rows.push(Row {
                name: format!("{group} {word}"),
                under: Some(format!(
                    "{n} {} together",
                    if n == 1 { "control" } else { "controls" }
                )),
                group: group.clone(),
                colour: grey,
                paths: controls.iter().map(|t| t.path.clone()).collect(),
                group_row: true,
                faint: false,
                control: true,
                scale: controls
                    .first()
                    .and_then(|t| t.scale)
                    .map_or(1.0, |n| n as f32),
            });
            if every {
                for t in &controls {
                    rows.push(Row {
                        name: t.sample.clone().unwrap_or_default(),
                        under: None,
                        group: group.clone(),
                        colour: grey,
                        paths: vec![t.path.clone()],
                        group_row: false,
                        faint: false,
                        control: true,
                        scale: t.scale.map_or(1.0, |n| n as f32),
                    });
                }
            }
        }
    }
    rows
}

/// Your samples' Levels for the tracks' groups, and the project's colours
/// (tracked).
pub fn levels_and_colours(
    wb: &Workbench,
    d: &SignalDescription,
) -> (Vec<String>, sandhill_proto::QuickColours) {
    wb.with_quick(|q| {
        let levels = crate::quick::factors(&q.card)
            .iter()
            .map(|f| f.levels.clone())
            .find(|levels| d.tracks.iter().all(|t| levels.contains(&t.group)))
            .unwrap_or_default();
        let colours = q
            .analysis
            .as_ref()
            .and_then(|a| a.figure_colours.clone())
            .unwrap_or_default();
        (levels, colours)
    })
    .unwrap_or_default()
}

/// The groups of `d` in the order of `levels`, then any other group in
/// the tracks' order: the order of the rows and of their colours.
pub fn group_order(d: &SignalDescription, levels: &[String]) -> Vec<String> {
    let mut groups: Vec<String> = levels
        .iter()
        .filter(|l| d.tracks.iter().any(|t| &t.group == *l))
        .cloned()
        .collect();
    for t in &d.tracks {
        if !groups.contains(&t.group) {
            groups.push(t.group.clone());
        }
    }
    groups
}

/// A piece's columns for a row: one file's as kept, or several files'
/// means averaged (a group without its own track); none unless every
/// file's piece is kept.
fn piece_columns(cache: &Cache, paths: &[String], piece: Piece) -> Option<Vec<Column>> {
    let kept: Vec<&Kept> = paths
        .iter()
        .map(|p| cache.get(p, piece))
        .collect::<Option<_>>()?;
    let first = kept.first()?;
    let mut out = Vec::with_capacity(first.columns as usize);
    for i in 0..first.columns {
        let from = place::column_edge(first.start, first.end, first.columns, i);
        let to = place::column_edge(first.start, first.end, first.columns, i + 1);
        let (mut sum, mut n, mut max) = (0.0f32, 0u32, f32::NAN);
        for k in &kept {
            let (m, x) = (
                k.mean.get(i as usize).copied().unwrap_or(f32::NAN),
                k.max.get(i as usize).copied().unwrap_or(f32::NAN),
            );
            if !m.is_nan() {
                sum += m;
                n += 1;
            }
            if !x.is_nan() {
                max = if max.is_nan() { x } else { max.max(x) };
            }
        }
        out.push(Column {
            from: f64::from(from),
            to: f64::from(to),
            mean: if n == 0 { f32::NAN } else { sum / n as f32 },
            max,
        });
    }
    Some(out)
}

fn rows_paths(paths: &[String]) -> Vec<String> {
    paths.to_vec()
}

/// "lab-server", or "this Mac".
pub fn device_said(host: &str) -> String {
    if host == sandhill_link::LOCAL {
        "this Mac".into()
    } else {
        host.to_string()
    }
}

impl Workbench {
    /// The Signal tab can open: a Bulk ATAC-seq analysis whose peaks were
    /// found, with tracks on record (tracked).
    pub fn signal_possible(&self) -> bool {
        self.with_quick(|q| {
            q.analysis.as_ref().is_some_and(|a| {
                a.kind.peaks()
                    && a.reads
                        .as_ref()
                        .and_then(|r| r.pipeline.as_deref())
                        .and_then(|p| p.atac.as_ref())
                        .is_some_and(|atac| !atac.outputs.tracks.is_empty())
            })
        })
        .unwrap_or(false)
    }

    /// Opens the Signal tab in front, at `place` when given (a typed
    /// place or a gene's name).
    pub fn show_signal(&self, place: Option<String>) {
        let Some(project) = self.project_path() else {
            return;
        };
        let tab = self.signal.clone();
        let l = self.layout;
        let same = tab.0.project.borrow().as_deref() == Some(project.as_str());
        if !same {
            tab.reset();
            *tab.0.project.borrow_mut() = Some(project.clone());
            let saved = crate::settings::project_signal(&self.host, &project);
            tab.0.every.set(saved["every"].as_bool().unwrap_or(false));
            tab.restore_list_height(&saved);
        }
        batch(|| {
            l.show_middle.set(true);
            l.reveal(Panel::Editor);
            self.guide.selected.set(false);
            self.git.diff_shown.set(false);
            self.pipeline_map.shown.set(false);
            self.side.data.document();
            tab.0.open.set(true);
            tab.0.shown.set(true);
        });
        if matches!(
            tab.0.described.get_untracked(),
            Described::Idle | Described::Failed(_)
        ) {
            tab.describe(self, project);
        }
        if let Some(place) = place {
            tab.0.text.set(place.clone());
            if tab.description_untracked().is_some() {
                tab.go_to_typed(self);
            } else {
                // Gone to once the tracks are described.
                *tab.0.pending.borrow_mut() = Some(place);
            }
        }
        tab.remember(self);
    }

    /// The tab's ×: it goes from the title bar; the place stays saved.
    pub fn close_signal(&self) {
        let tab = &self.signal;
        batch(|| {
            tab.0.shown.set(false);
            tab.0.open.set(false);
        });
        tab.remember(self);
    }

    /// The Signal is in front in the editor (tracked).
    pub fn signal_shown(&self) -> bool {
        self.signal.0.shown.get()
    }

    /// Wires the tab to the window, once: another body coming up in the
    /// editor puts it behind; a project left forgets it; one reopened
    /// with its tab open brings it back; reads follow the view.
    pub fn watch_signal(&self) {
        let tab = self.signal.clone();
        // Another body coming up unpicks the Signal, as the Guide is.
        let bodies_wb = self.clone();
        let bodies = computed(move || {
            let wb = &bodies_wb;
            (
                wb.open_file.get(),
                wb.git.diff_shown.get(),
                wb.guide.selected.get(),
                wb.history.file.with(Option::is_some),
                wb.side.data.shown(),
            )
        });
        let before = Rc::new(RefCell::new(bodies.get_untracked()));
        let shown = tab.0.shown;
        effect(move || {
            let now = bodies.get();
            let was = before.replace(now.clone());
            let came = (now.0.is_some() && now.0 != was.0)
                || (now.1 && !was.1)
                || (now.2 && !was.2)
                || (now.3 && !was.3)
                || (now.4 && !was.4);
            if came {
                shown.set(false);
            }
        });
        // A project opened with its tab open last time gets it back.
        let open_wb = self.clone();
        let open_tab = tab.clone();
        let possible = computed({
            let wb = self.clone();
            move || wb.signal_possible()
        });
        effect(move || {
            let project = open_wb.project.with(|p| p.as_ref().map(|p| p.path.clone()));
            let possible = possible.get();
            untracked(|| {
                let known = open_tab.0.project.borrow().clone();
                if known.is_some() && known != project {
                    open_tab.reset();
                    *open_tab.0.project.borrow_mut() = None;
                }
                if let Some(project) = project
                    && possible
                    && open_tab.0.project.borrow().is_none()
                    && crate::settings::project_signal(&open_wb.host, &project)["open"].as_bool()
                        == Some(true)
                {
                    *open_tab.0.project.borrow_mut() = Some(project.clone());
                    let saved = crate::settings::project_signal(&open_wb.host, &project);
                    open_tab
                        .0
                        .every
                        .set(saved["every"].as_bool().unwrap_or(false));
                    open_tab.restore_list_height(&saved);
                    open_tab.0.open.set(true);
                    open_tab.describe(&open_wb, project);
                }
            });
        });
        // Reads follow the view, the rows and the connection; a drag asks
        // once it rests.
        let read_wb = self.clone();
        let read_tab = tab.clone();
        let link = self.link;
        effect(move || {
            let open = read_tab.0.open.get();
            let _ = read_tab.0.window.get();
            let _ = read_tab.0.area.get();
            let ready = link.get() == crate::workbench::Link::Ready;
            let dragging = read_tab.0.dragging.get();
            let rows = read_tab.rows(&read_wb);
            if !open || !ready {
                if !ready && open {
                    read_tab.0.away.set(true);
                }
                return;
            }
            let (tab, wb) = (read_tab.clone(), read_wb.clone());
            untracked(move || {
                if dragging {
                    let mark = tab.0.moved_at.get();
                    let (tab2, wb2) = (tab.clone(), wb.clone());
                    wb.task(async move {
                        timer(DRAG_REST).await;
                        if tab2.0.moved_at.get() == mark {
                            let rows = untracked(|| tab2.rows(&wb2));
                            tab2.want(&wb2, &rows);
                            tab2.want_annotations(&wb2);
                        }
                    });
                } else {
                    tab.want(&wb, &rows);
                    tab.want_annotations(&wb);
                }
            });
        });
        // Find changed regions run again: the list, the Changed regions
        // row and the Guide's short table follow.
        let step_wb = self.clone();
        let step_tab = tab.clone();
        effect(move || {
            let key = changed::step_key(&step_wb);
            let project = step_wb.project.with(|p| p.as_ref().map(|p| p.path.clone()));
            let ready = link.get() == crate::workbench::Link::Ready;
            untracked(|| {
                if ready {
                    step_tab.want_top(&step_wb, project, key.clone());
                }
                step_tab.step_ran(&step_wb, key);
            });
        });
        // The place is saved as it settles.
        let save_wb = self.clone();
        let save_tab = tab.clone();
        effect(move || {
            let _ = save_tab.0.window.get();
            let _ = save_tab.0.every.get();
            let _ = save_tab.0.changes.height.get();
            if save_tab.0.dragging.get() {
                return;
            }
            untracked(|| save_tab.remember(&save_wb));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::{QuickColours, SignalTrackInfo};

    fn track(group: &str, sample: Option<&str>) -> SignalTrackInfo {
        SignalTrackInfo {
            path: format!("/r/{}.bigWig", sample.unwrap_or(group)),
            group: group.into(),
            sample: sample.map(str::to_owned),
            bytes: 1,
            control: None,
            scale: None,
        }
    }

    fn lncap() -> SignalDescription {
        SignalDescription {
            tracks: vec![
                track("Vehicle", Some("Vehicle_1")),
                track("Vehicle", Some("Vehicle_2")),
                track("R1881", Some("R1881_1")),
                track("R1881", Some("R1881_2")),
                track("R1881", None),
                track("Vehicle", None),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn groups_follow_the_levels_with_their_samples_under_them() {
        let d = lncap();
        let levels = vec!["Vehicle".to_string(), "R1881".to_string()];
        let rows = rows_of(&d, &levels, &QuickColours::default(), false);
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Vehicle", "R1881"]);
        assert_eq!(rows[0].under.as_deref(), Some("2 samples together"));
        assert_eq!(rows[0].paths, ["/r/Vehicle.bigWig"]);
        let every = rows_of(&d, &levels, &QuickColours::default(), true);
        let names: Vec<&str> = every.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Vehicle",
                "Vehicle_1",
                "Vehicle_2",
                "R1881",
                "R1881_1",
                "R1881_2"
            ]
        );
        // Without levels, the tracks' own order.
        let rows = rows_of(&d, &[], &QuickColours::default(), false);
        assert_eq!(rows[0].name, "Vehicle");
    }

    #[test]
    fn chip_controls_are_grey_rows_under_their_group_and_never_in_its_mean() {
        let control = |group: &str, sample: &str| SignalTrackInfo {
            control: Some(sandhill_proto::ChipControlKind::InputDna),
            ..track(group, Some(sample))
        };
        let d = SignalDescription {
            tracks: vec![
                track("K562", Some("K562_CTCF_1")),
                track("K562", Some("K562_CTCF_2")),
                control("K562", "K562_input_1"),
                control("K562", "K562_input_2"),
                track("GM12878", Some("GM12878_CTCF_1")),
                control("GM12878", "GM12878_input_1"),
            ],
            ..Default::default()
        };
        let rows = rows_of(&d, &[], &QuickColours::default(), false);
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["K562", "K562 input", "GM12878", "GM12878 input"]);
        // nf-core/chipseq makes no group tracks: the group is its samples'
        // mean, without the controls.
        assert_eq!(rows[0].under.as_deref(), Some("mean of 2 samples"));
        assert_eq!(
            rows[0].paths,
            ["/r/K562_CTCF_1.bigWig", "/r/K562_CTCF_2.bigWig"]
        );
        assert!(!rows[0].control);
        assert!(rows[1].control && rows[1].group_row);
        assert_eq!(rows[1].under.as_deref(), Some("2 controls together"));
        assert_eq!(rows[1].colour, colour::group(CONTROL_GREY));
        let every = rows_of(&d, &[], &QuickColours::default(), true);
        let names: Vec<&str> = every.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "K562",
                "K562_CTCF_1",
                "K562_CTCF_2",
                "K562 input",
                "K562_input_1",
                "K562_input_2",
                "GM12878",
                "GM12878_CTCF_1",
                "GM12878 input",
                "GM12878_input_1"
            ]
        );
    }

    #[test]
    fn a_run_without_group_tracks_draws_the_mean_of_the_samples_kept() {
        let mut d = lncap();
        d.tracks.retain(|t| t.sample.is_some());
        d.left_out = vec!["R1881_2".into()];
        let rows = rows_of(&d, &[], &QuickColours::default(), true);
        let r1881 = rows.iter().find(|r| r.name == "R1881").unwrap();
        assert_eq!(r1881.under.as_deref(), Some("mean of 1 sample"));
        assert_eq!(r1881.paths, ["/r/R1881_1.bigWig"]);
        let left = rows.iter().find(|r| r.name == "R1881_2").unwrap();
        assert!(left.faint);
        assert_eq!(left.under.as_deref(), Some("left out"));
    }

    #[test]
    fn a_groups_mean_is_over_the_samples_with_data() {
        let mut cache = Cache::default();
        let piece = Piece {
            detail: 1,
            index: 0,
        };
        let answer = |mean: &[f32]| SignalColumns {
            chromosome: "chr1".into(),
            start: 0,
            end: 3,
            columns: 3,
            tracks: vec![sandhill_proto::SignalTrack {
                path: String::new(),
                size: 1,
                mtime_ms: 1,
                level: 0,
                mean: sandhill_proto::encode_signal(mean),
                max: sandhill_proto::encode_signal(mean),
                error: None,
            }],
        };
        cache.keep("a", piece, &answer(&[1.0, f32::NAN, 3.0]), 0);
        cache.keep("b", piece, &answer(&[3.0, f32::NAN, f32::NAN]), 0);
        let columns = piece_columns(&cache, &["a".into(), "b".into()], piece).unwrap();
        assert_eq!(columns[0].mean, 2.0);
        assert!(columns[1].mean.is_nan());
        assert_eq!(columns[2].mean, 3.0);
        assert_eq!(columns[0].max, 3.0);
        assert!(piece_columns(&cache, &["a".into(), "c".into()], piece).is_none());
        // A file read again with another size drops its pieces.
        let mut changed = answer(&[5.0, 5.0, 5.0]);
        changed.tracks[0].size = 2;
        cache.keep(
            "a",
            Piece {
                detail: 1,
                index: 1,
            },
            &changed,
            0,
        );
        assert!(!cache.has("a", piece));
    }
}
