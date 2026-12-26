//! Quarto and R Markdown documents as one page
//! (`docs/design/done/quarto-page-plan.md`, approved by Juanjose on 2026-12-04;
//! this is its phase 1, "Read and run").
//!
//! One editor holds the whole `.qmd` or `.Rmd` as it is on disk: the YAML
//! header, the text and the chunks, with line numbers, coloured as today's
//! Source view coloured it (Markdown, each chunk in its own language), long
//! lines wrapped by default. Each chunk's lines sit on the chunk colour,
//! and under its closing fence come its run line and its results, each in
//! an nsh editor block of its own (`results`), which move with their lines
//! as the text is edited.
//!
//! The document stays `Format::Quarto` in its Source form
//! (`Notebook::quarto_source`): one text, saved as it is, and it runs with
//! the notebook's kernel, session and run code (`Workbench::run_cell`), each
//! chunk under its id from `qmd::parse_chunks`. Results live in
//! `Workbench::cell_runs` under those ids, as
//! in today's cell view, so ⋯ "Show as Cells" (kept until phase 4) shows
//! the same results.
//!
//! A moment after typing stops the chunks are read again ([`Page::reread`])
//! and each result follows its chunk (`chunks::tie`); a chunk's id can
//! change with its place, and its results are moved to its new id
//! (`Workbench::rename_cells`).

pub mod agent;
pub(crate) mod attributes;
pub mod chunks;
#[cfg(test)]
mod chunks_edit_tests;
pub mod code;
pub mod kept;
pub mod language;
pub(crate) mod links;
pub mod live;
mod pictures;
#[cfg(test)]
mod reopen_tests;
mod results;
pub mod shape;
pub mod stored;
#[cfg(test)]
mod stored_tests;
mod web;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use nsh_base::editor::{EditorDefinitionRequest, EditorTextPressEvent};
use nsh_base::{
    EditorApi, EditorBlock, EditorCommand, EditorDecoration, EditorFoldRange, EditorPosition,
    EditorRange,
};
use nsh_core::element::{Style, StyleRefinement, after_render};
use nsh_core::geometry::Point;
use nsh_core::prelude::*;
use sandhill_proto::Call;

pub use chunks::Chunk;
use chunks::{Changed, Grave, Tie};
pub(crate) use sandhill_daemon::line_ends as endings;

use crate::look::{self, palette};
use crate::notebook::{self, Notebook};
use crate::workbench::{RunView, Session, Workbench};

/// The id the page's one text is kept under among the document's
/// (`Workbench::edited`).
pub const PAGE_CELL: &str = "quarto-page";

/// Insert Chunk's key, RStudio's.
pub const INSERT_CHUNK: &str = "alt+mod+i";

/// How strongly the lines the agent just changed light up.
const LIT: f32 = 0.16;

/// How long typing pauses before the chunks are read again.
const PAUSE: Duration = Duration::from_millis(400);

/// The open page's chunks and blocks. One per window: the page view
/// starts it again from its text whenever it is made.
#[derive(Clone)]
pub struct Page {
    /// The chunks as last read, each with its key.
    pub chunks: Signal<Vec<Chunk>>,
    /// Each block's height as drawn, by block id (`results`).
    heights: Signal<HashMap<SharedString, f32>>,
    /// The chunks whose results are folded to their run line, by key.
    folded: Signal<HashSet<u64>>,
    /// Where the text folds, as last read ([`shape::folds`]).
    folds: Signal<Vec<(u32, u32)>>,
    /// What the agent changed in each chunk, by key, until kept or undone.
    cards: Signal<HashMap<u64, agent::Card>>,
    /// Its web pages that are alive.
    live: live::Live,
    /// The pictures written in its text.
    pictures: pictures::Pictures,
    inner: Rc<Inner>,
}

#[derive(Default)]
struct Inner {
    next_key: Cell<u64>,
    /// Counts the text's changes; `read` is the count the chunks were read
    /// at.
    typed: Cell<u64>,
    read: Cell<u64>,
    /// Chunks deleted from the text: ⌘Z (or typing them again) brings them
    /// back with their results, which wait in `Workbench::cell_runs` under
    /// a key of their own.
    graves: RefCell<Vec<Grave>>,
    /// Where the page about to be made was left ([`Page::come_back`]).
    place: RefCell<Option<Place>>,
    /// The text is becoming what its file holds now ([`Page::take_up`]).
    from_disk: Cell<bool>,
    /// The chunks that went that way once: their results wait for them,
    /// also when ⌘Z and ⇧⌘Z bring them back and take them away again.
    went: RefCell<HashSet<u64>>,
    /// The text last asked about, with its chunks ([`Page::parsed`]).
    parsed: RefCell<Option<Rc<code::Parsed>>>,
    code_folds: RefCell<shape::CodeFolds>,
    /// The chunk an agent added last where the caret was, and the chunk
    /// above the caret then: its next one goes under it.
    added: Cell<Option<(Option<u64>, u64)>>,
    /// The text without each chunk the agent deleted, as last read.
    left: RefCell<HashMap<u64, String>>,
}

/// What a page left when another file's tab was shown, so that it comes
/// back as it was (Juanjose, 2026-12-22): its chunks, its blocks'
/// heights, without which the results above the view would be guessed at
/// and the page would jump, the results folded, and the chunks deleted,
/// whose results ⌘Z still brings back. Its editor keeps the rest
/// (`Find::leave`).
pub struct Place {
    chunks: Vec<Chunk>,
    heights: HashMap<SharedString, f32>,
    folded: HashSet<u64>,
    graves: Vec<Grave>,
}

impl Place {
    pub(crate) fn shown<'a>(&'a self, results: &'a HashMap<String, RunView>) -> stored::Shown<'a> {
        stored::Shown {
            chunks: &self.chunks,
            graves: &self.graves,
            results,
        }
    }
}

impl Default for Page {
    fn default() -> Self {
        Self::new()
    }
}

impl Page {
    pub fn new() -> Page {
        Page {
            chunks: signal(Vec::new()),
            heights: signal(HashMap::new()),
            folded: signal(HashSet::new()),
            folds: signal(Vec::new()),
            cards: signal(HashMap::new()),
            live: live::Live::new(),
            pictures: pictures::Pictures::new(),
            inner: Rc::new(Inner::default()),
        }
    }

    /// The web pages in view have loaded, and how many have yet to settle:
    /// for the check aid ([`live::Live::all_loaded`]).
    pub fn pages_loaded(&self) {
        self.live.all_loaded();
    }

    pub fn pages_to_settle(&self) -> usize {
        self.live.unsettled()
    }

    fn fresh_key(&self) -> u64 {
        let key = self.inner.next_key.get() + 1;
        self.inner.next_key.set(key);
        key
    }

    /// Starts from `text`: its chunks, each with a new key, or with those
    /// it had where it was left (`place`), whose heights go by them.
    fn open(&self, wb: &Workbench, text: &str, place: Option<Place>) {
        let parsed = self.parsed(&endings::shown(text));
        let found = &parsed.chunks;
        let place = place.filter(|place| place.chunks.len() == found.len());
        let anew = place.is_none();
        let place = place.unwrap_or_else(|| Place {
            chunks: chunks::keyed(
                found,
                &found.iter().map(|_| self.fresh_key()).collect::<Vec<_>>(),
            ),
            heights: HashMap::new(),
            folded: HashSet::new(),
            graves: Vec::new(),
        });
        let keys: Vec<u64> = place.chunks.iter().map(|chunk| chunk.key).collect();
        *self.inner.graves.borrow_mut() = place.graves;
        self.inner.read.set(self.inner.typed.get());
        let mut chunks = chunks::keyed(found, &keys);
        for (chunk, left) in chunks.iter_mut().zip(place.chunks) {
            chunk.was = left.was;
        }
        if anew {
            let unsaved = wb.dirty.get_untracked();
            (wb.stored).update(|stored| stored.read_anew(&chunks, unsaved));
        }
        batch(|| {
            self.heights.set(place.heights);
            self.folded.set(place.folded);
            self.folds.set(self.folds_of(&parsed));
            self.pictures.open(parsed.pictures());
            self.chunks.set(chunks);
        });
    }

    fn folds_of(&self, parsed: &code::Parsed) -> Vec<(u32, u32)> {
        let mut known = self.inner.code_folds.borrow_mut();
        shape::folds(&parsed.text, &parsed.chunks, &mut known)
    }

    /// Where the page shown is left, before another file's tab takes its
    /// editor. What was typed a moment ago is read first, so each result
    /// goes with its chunk.
    pub(crate) fn leave(&self, wb: &Workbench) -> Option<Place> {
        // Left again before it was drawn: as it was left.
        let waiting = self.inner.place.take();
        if waiting.is_some() {
            return waiting;
        }
        if !self.drawn(wb) {
            return None;
        }
        self.reread(wb);
        Some(Place {
            chunks: self.chunks.get_untracked(),
            heights: self.heights.get_untracked(),
            folded: self.folded.get_untracked(),
            graves: self.inner.graves.take(),
        })
    }

    /// The document shown is a page, and this one is it: not still the last
    /// one's.
    fn drawn(&self, wb: &Workbench) -> bool {
        let page = |nb: &Option<Notebook>| nb.as_ref().is_some_and(Notebook::quarto_source);
        wb.notebook.with_untracked(page)
            && self.inner.place.borrow().is_none()
            && wb.find.editor(0).is_some()
    }

    /// `with` on the open page as it was last read, once it is drawn.
    pub(crate) fn shown<T>(
        &self,
        wb: &Workbench,
        with: impl FnOnce(&stored::Shown) -> T,
    ) -> Option<T> {
        wb.cell_runs.with_untracked(|results| {
            if let Some(place) = &*self.inner.place.borrow() {
                return Some(with(&place.shown(results)));
            }
            let graves = self.inner.graves.borrow();
            self.drawn(wb).then(|| {
                self.chunks.with_untracked(|chunks| {
                    with(&stored::Shown {
                        chunks,
                        graves: &graves,
                        results,
                    })
                })
            })
        })
    }

    /// The page's text as a save writes it now, and its chunks in it, just
    /// read.
    pub(crate) fn written(&self, wb: &Workbench) -> Option<stored::Written> {
        let chunks = &self.chunks;
        let written = || chunks.with_untracked(|chunks| stored::Written::new(&text(wb), chunks));
        self.drawn(wb).then(written)
    }

    /// The page made next is one that was left at `place`.
    pub(crate) fn come_back(&self, place: Option<Place>) {
        *self.inner.place.borrow_mut() = place;
    }

    /// The editor's text is `now`. It says so a moment after an edit; one
    /// made here (an agent's) is taken at once, so that what comes next
    /// works on the text as it is.
    fn edited(&self, wb: &Workbench, now: &str) {
        wb.typed(PAGE_CELL, now);
        wb.find.refresh();
        wb.outline.edits.update(|n| *n += 1);
        self.typed(wb);
        language::edited(wb);
    }

    /// The text changed: the chunks are read again once typing pauses.
    fn typed(&self, wb: &Workbench) {
        let now = self.inner.typed.get() + 1;
        self.inner.typed.set(now);
        self.follow_changes(wb);
        let (page, wb) = (self.clone(), wb.clone());
        spawn(async move {
            timer(PAUSE).await;
            if page.inner.typed.get() == now {
                page.reread(&wb);
            }
        });
    }

    /// Reads the chunks again from the page's text, if it changed since
    /// they were last read: each keeps its key (and its results follow it
    /// to its new id), deleted ones are kept aside, and ones typed back
    /// take theirs again.
    pub fn reread(&self, wb: &Workbench) {
        if self.inner.read.get() == self.inner.typed.get() || !self.drawn(wb) {
            return;
        }
        self.inner.read.set(self.inner.typed.get());
        let parsed = self.now(wb);
        let found = &parsed.chunks;
        let on_disk = self.inner.from_disk.get();
        let aside = |key| {
            let mut went = self.inner.went.borrow_mut();
            if on_disk {
                went.insert(key);
            }
            match went.contains(&key) {
                true => stored::away(key),
                false => stored::aside(key),
            }
        };
        let again = chunks::read_again(
            &self.chunks.get_untracked(),
            self.inner.graves.take(),
            found,
            &results::carried_closing_lines(wb),
            if on_disk {
                Changed::OnDisk
            } else {
                Changed::Here
            },
            || self.fresh_key(),
            aside,
        );
        let now = again.chunks(found);
        self.inner.graves.replace(again.graves);
        batch(|| {
            wb.rename_cells(&again.renames);
            self.pictures.read(parsed.pictures());
            self.chunks.set(now);
        });
        // One edit over several chunks (the file's new text, the whole text
        // pasted) left their blocks where it began. When the chunks are on
        // the lines they were on before, nothing else sets the blocks again.
        if let Some((api, _)) = wb.find.editor(0) {
            api.put_blocks_back();
        }
        let folds = self.folds_of(&parsed);
        if self.folds.with_untracked(|known| *known != folds) {
            self.folds.set(folds);
        }
        self.show_cards(wb);
    }

    /// Each chunk's key and the line its results stand under now: from
    /// the text as it is when it changed since the chunks were read (so
    /// blocks set again while typing stand where their chunks are), else
    /// as read. Reads no signal but the chunks.
    fn closing_lines(&self, wb: &Workbench) -> Vec<(u64, u32)> {
        let known = self.chunks.get();
        if self.inner.read.get() == self.inner.typed.get() {
            return known.iter().map(|c| (c.key, c.close)).collect();
        }
        let parsed = untracked(|| self.now(wb));
        let found = &parsed.chunks;
        let graves = self.inner.graves.borrow();
        let carried = results::carried_closing_lines(wb);
        let tied = chunks::tie(&known, &graves, found, &carried, Changed::Here);
        known
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let now = tied
                    .iter()
                    .position(|t| *t == Some(Tie::Chunk(i)))
                    .map_or(c.close, |j| found[j].close_line.saturating_sub(1) as u32);
                (c.key, now)
            })
            .collect()
    }

    /// The chunk with `key`, as last read.
    pub fn chunk(&self, key: u64) -> Option<Chunk> {
        self.chunks
            .with_untracked(|c| c.iter().find(|c| c.key == key).cloned())
    }
}

/// The first line in view of the page's editor and where it stands, so that
/// it stands there again after lines come or go above it.
struct Held {
    line: u32,
    top: Option<Points>,
    scroll: Point<Points>,
}

impl Held {
    fn of(api: &EditorApi) -> Held {
        let first = api.visible_range().start;
        Held {
            line: first.line,
            top: Held::top(api, first),
            scroll: api.scroll_offset(),
        }
    }

    fn top(api: &EditorApi, at: EditorPosition) -> Option<Points> {
        let bounds = api.range_bounds(EditorRange::new(at, at));
        bounds.first().map(|bounds| bounds.bounds.origin.y)
    }

    fn back(mut self, api: &EditorApi) {
        let now = Held::top(api, EditorPosition::new(self.line, 0));
        if let (Some(was), Some(now)) = (self.top, now) {
            self.scroll.y = api.scroll_offset().y + (now - was);
        }
        api.set_scroll_offset(self.scroll);
    }
}

/// Does `change`, after which blocks above the view may have another
/// height; the lines in view stay where they are. Nothing is scrolled when
/// they do anyway: that would stop a scroll in progress.
fn steady(wb: &Workbench, change: impl FnOnce()) {
    let editor = wb.find.editor(0).filter(|_| wb.page.drawn(wb));
    let held = editor.map(|(api, _)| (Held::of(&api), api));
    change();
    if let Some((held, api)) = held
        && Held::top(&api, EditorPosition::new(held.line, 0)) != held.top
    {
        held.back(&api);
    }
}

/// The page's text now (its editor's, else as read).
pub fn text(wb: &Workbench) -> String {
    wb.source_text(PAGE_CELL).unwrap_or_else(|| {
        wb.notebook
            .with_untracked(|n| {
                n.as_ref()
                    .and_then(|n| n.cells.first().map(|c| c.source.clone()))
            })
            .unwrap_or_default()
    })
}

/// The document as a page: a Quarto document read as cells (with its
/// cells' text now), else as it is.
pub fn as_page(nb: &Notebook, sources: &[String]) -> Notebook {
    if nb.format != notebook::Format::Quarto || nb.quarto_source() {
        return nb.clone();
    }
    nb.as_quarto_source(sources).unwrap_or_else(|_| nb.clone())
}

/// Runs the chunks with `keys`, in order, after reading the chunks again
/// (so each runs under its id now): each chunk's code goes to the
/// document's kernel, started if need be.
pub fn run_keys(wb: &Workbench, keys: &[u64]) {
    let page = &wb.page;
    page.reread(wb);
    let chunks = keys.iter().filter_map(|key| page.chunk(*key));
    for (i, chunk) in chunks.enumerate() {
        wb.set_run_code(&chunk.id, &chunk.code);
        wb.run_in_turn(chunk.id, i > 0);
    }
}

/// Run All: every chunk, top to bottom.
pub fn run_all(wb: &Workbench) {
    wb.page.reread(wb);
    let keys: Vec<u64> = wb
        .page
        .chunks
        .with_untracked(|c| c.iter().map(|c| c.key).collect());
    crate::quick::guided::ai_work::notebook_run_all(wb);
    run_keys(wb, &keys);
}

/// Which chunks ⋯ runs, from the one it is under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    /// Those above it.
    Above,
    /// It, and those below.
    Below,
}

/// Run Chunks Above, or Run This Chunk and Below, for the chunk with `key`.
pub fn run_span(wb: &Workbench, key: u64, span: Span) {
    wb.page.reread(wb);
    let keys: Vec<u64> = wb.page.chunks.with_untracked(|chunks| {
        let Some(at) = chunks.iter().position(|chunk| chunk.key == key) else {
            return Vec::new();
        };
        let chunks = match span {
            Span::Above => &chunks[..at],
            Span::Below => &chunks[at..],
        };
        chunks.iter().map(|chunk| chunk.key).collect()
    });
    run_keys(wb, &keys);
}

/// Fold Result: the results of the chunk with `key` shrink to its run line,
/// or show again.
pub fn fold_result(wb: &Workbench, key: u64) {
    wb.page.folded.update(|folded| {
        if !folded.remove(&key) {
            folded.insert(key);
        }
    });
}

/// ⇧↵ in the page's editor: in a chunk (its fences included), runs it and
/// the caret stays; in the text between chunks, a new line, as typed.
pub fn shift_return(wb: &Workbench, api: &EditorApi) {
    // A template's blank nobody typed into is selected, and nothing runs
    // (2026-12-04).
    if crate::editor::language::blanks::select_untouched(api) {
        return;
    }
    wb.page.reread(wb);
    let line = api.selections().last().map_or(0, |s| s.head.line);
    let key = wb.page.chunks.with_untracked(|c| {
        c.iter()
            .find(|c| c.open <= line && line <= c.close)
            .map(|c| c.key)
    });
    match key {
        Some(key) => run_keys(wb, &[key]),
        None => api.run(EditorCommand::Newline),
    }
}

/// Stop: interrupts the document's kernel (a chunk running).
pub fn stop(wb: &Workbench) {
    if let (Some(daemon), Session::Ready(session)) = (wb.daemon(), wb.session.get_untracked()) {
        daemon.fire(Call::Interrupt { session });
    }
}

/// Clears the results of chunks `ids`, in the daemon too, so they stay
/// cleared when the document opens again.
pub fn clear(wb: &Workbench, ids: Vec<String>) {
    let Some(path) = wb
        .notebook
        .with_untracked(|n| n.as_ref().map(|n| n.path.clone()))
    else {
        return;
    };
    let busy = wb
        .cell_runs
        .with_untracked(|r| ids.iter().any(|id| r.get(id).is_some_and(|r| !r.finished)));
    if busy {
        wb.notice
            .notice("Wait for the chunk to finish, or stop it, before clearing its result.");
        return;
    }
    wb.settle_results();
    wb.cell_runs.update(|r| {
        for id in &ids {
            r.remove(id);
        }
    });
    if let Some(daemon) = wb.daemon() {
        let in_use = wb.page.chunks.with_untracked(|chunks| {
            let ids = chunks.iter().map(|chunk| chunk.id.clone());
            ids.collect::<HashSet<_>>()
        });
        let cell_ids = (wb.stored).with_untracked(|stored| stored.clear_ids(&ids, &in_use));
        wb.stored.update(|stored| stored.cleared(&ids));
        let cleared = daemon.call_in_order::<usize>(Call::ClearCellOutputs {
            file: path,
            cell_ids,
        });
        let notice = wb.notice;
        wb.task(async move {
            if let Err(err) = cleared.await {
                notice.problem(format!("The result could not be cleared: {err:#}"));
            }
        });
    }
}

/// Clear All Results.
pub fn clear_all(wb: &Workbench) {
    wb.page.reread(wb);
    let ids: Vec<String> = wb
        .page
        .chunks
        .with_untracked(|c| c.iter().map(|c| c.id.clone()).collect());
    clear(wb, ids);
}

/// The chunk colour behind every chunk's lines, its fences included; the
/// accent behind those of chunk `lit`, which the agent just changed.
///
/// That is a mark of its own over the chunk's, after all the others: the
/// editor styles a line again only when other marks lie on it, not when
/// one of them changes its colour.
fn chunk_marks(chunks: &[Chunk], lit: Option<&str>) -> Vec<EditorDecoration> {
    let mark = |c: &Chunk, colour| {
        let mut d = EditorDecoration::default();
        d.range = EditorRange::new(
            EditorPosition::new(c.open, 0),
            EditorPosition::new(c.close, u32::MAX),
        );
        d.line_style = Some(Style::from(StyleRefinement::default().bg(colour)));
        d
    };
    let lit = chunks.iter().filter(|c| lit == Some(c.id.as_str()));
    (chunks.iter().map(|c| mark(c, palette().chunk)))
        .chain(lit.map(|c| mark(c, look::accent_mark_a(LIT))))
        .collect()
}

/// The editor pane with a Quarto page open.
pub fn page_view(wb: &Workbench) -> AnyElement {
    let empty = |nb: &Option<Notebook>| nb.as_ref().is_none_or(|nb| nb.cells.is_empty());
    if wb.notebook.with_untracked(empty) {
        return view().into_element();
    }
    let page = wb.page.clone();
    let start = text(wb);
    let place = page.inner.place.take();
    page.open(wb, &start, place);
    let edit_wb = wb.clone();
    let typed_page = page.clone();
    page.pictures.follow(wb);
    // Long lines wrap as Quarto's saved choice says (on by default, as
    // Markdown's).
    let wrap_changes = wb.wrap_changes;
    let wraps = Prop::bind(move || {
        wrap_changes.get();
        let _ = crate::settings::changed();
        crate::settings::editor_soft_wrap(crate::viewers::QUARTO_WRAP)
    });
    let marks_page = page.clone();
    let lit = wb.lit_cell;
    let marks = computed(move || {
        let lit = lit.get();
        marks_page.chunks.with(|c| chunk_marks(c, lit.as_deref()))
    });
    let marks = crate::editor::Marks {
        extra: marks,
        headings: |text| {
            let headings = shape::headings(text).into_iter();
            headings.map(|h| (h.line as u32, h.level)).collect()
        },
    };
    // Today's Source view colouring: Markdown, with the YAML header and
    // each chunk in its own language.
    let editor = crate::editor::code_editor_with("quarto", &start, Some(marks), move |now| {
        typed_page.edited(&edit_wb, now);
    });
    let api = editor.api;
    let focused = signal(false);
    crate::panes::side::help::bind_editor(wb, api, focused, code::caret_language);
    language::shown(wb);
    let (focus, blur) = (wb.clone(), wb.find.clone());
    let blocks_wb = wb.clone();
    let blocks_page = page.clone();
    let (render_wb, links_wb, press_wb) = (wb.clone(), wb.clone(), wb.clone());
    let folds = page.folds;
    let code = language::attach(wb, editor.element, api)
        .line_numbers(true)
        .fold_ranges(move || {
            let fold = |(from, to): &(u32, u32)| EditorFoldRange::new(*from, *to);
            Some(folds.with(|folds| folds.iter().map(fold).collect()))
        })
        .soft_wrap(wraps)
        .blocks(move || results::blocks(&blocks_wb, &blocks_page))
        .render_block(move |block: &EditorBlock| results::block(&render_wb, block))
        .on_definition_request(move |asked: &EditorDefinitionRequest| {
            links::asked(&links_wb, api, asked);
        })
        .on_text_press(move |press: &EditorTextPressEvent| links::pressed(&press_wb, press))
        .test_id("quarto-page")
        .flex_1()
        .min_h(px(0.0))
        .on_focus(move || {
            focused.set(true);
            focus.find.focused(0);
            // After the editor binds its own keys for the focus.
            let focuses = focus.focuses;
            spawn(async move {
                timer(Duration::ZERO).await;
                focuses.update(|n| *n += 1);
            });
        })
        .on_blur(move || {
            focused.set(false);
            blur.blurred(0);
        });
    let code = crate::editor::edit_menu::follow(wb, code, api, false);
    let code = wb.find.attach(code, api, 0);
    // The editor answers once it is made, after this view.
    let made = signal(false);
    let live = page.live.clone();
    let in_view = computed(move || {
        let editor = made.get().then(|| api.api::<EditorApi>()).flatten();
        editor.map_or_else(Vec::new, |editor| editor.blocks_in_view_tracked())
    });
    effect(move || {
        let blocks = in_view.get();
        untracked(|| live.sees(blocks));
    });
    let (changes, card_wb) = (wb.agents.cell_ai.changes(), wb.clone());
    effect(move || {
        changes.with(|_| ());
        untracked(|| card_wb.page.show_cards(&card_wb));
    });
    // The page can be read from here on: what the agent changed before the
    // document was closed, or its tab left, shows again.
    let card_wb = wb.clone();
    after_render(move || {
        made.set(true);
        card_wb.page.show_cards(&card_wb);
    });
    bind_keys(wb);
    // The page follows its file on disk, as every document does.
    let path = wb.page_path().unwrap_or_default();
    crate::on_disk::watch(wb, path.clone());
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(crate::on_disk::line(wb, path))
        .child(view().flex_1().min_h(px(0.0)).relative().child(code))
        .into_element()
}

/// What a key does in the page's editor.
type Pressed = fn(&Workbench, &EditorApi);

/// ⇧↵, ⌘↵ and ⌥⌘I (Insert Chunk) while the page's editor has the keyboard,
/// bound again each time it takes it (after the editor binds its own Return
/// keys).
fn bind_keys(wb: &Workbench) {
    let wb = wb.clone();
    let ticks = wb.find.focus_ticks;
    effect(move || {
        ticks.get();
        if wb.find.focused_order().is_none() {
            return;
        }
        let options = KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        };
        let keys: [(&str, Pressed); 3] = [
            ("shift+enter", shift_return),
            ("mod+enter", code::run_statement),
            (INSERT_CHUNK, |wb, _| code::insert_chunk(wb)),
        ];
        for (key, pressed) in keys {
            let wb = wb.clone();
            on_key_with(key, options, move |_| {
                if let Some(api) = wb.find.focused_editor() {
                    pressed(&wb, &api);
                }
            });
        }
    });
}

/// Show as Cells (⋯, until phase 4): today's cell view of the document,
/// its text and results as they are.
pub fn show_as_cells(wb: &Workbench) {
    let Some(nb) = wb.notebook.get_untracked().filter(Notebook::quarto_source) else {
        return;
    };
    let text = text(wb);
    match notebook::parse_as(&nb.path, &text, notebook::Format::Quarto) {
        Ok(mut cells) => {
            wb.settle_results();
            cells.language = nb.language.clone().or(cells.language);
            cells.kernel = nb.kernel.clone().or(cells.kernel);
            wb.reshape(cells);
        }
        Err(err) => wb.notice.problem(format!("{err:#}")),
    }
}

/// Show as Page (in the cell view's ⋯): the document as one page again.
pub fn show_as_page(wb: &Workbench) {
    let Some(nb) = wb
        .notebook
        .get_untracked()
        .filter(|n| n.format == notebook::Format::Quarto && !n.quarto_source())
    else {
        return;
    };
    let sources: Vec<String> = nb
        .cells
        .iter()
        .map(|c| wb.source_text(&c.id).unwrap_or_else(|| c.source.clone()))
        .collect();
    match nb.as_quarto_source(&sources) {
        Ok(page) => wb.reshape(page),
        Err(err) => wb.notice.problem(format!("{err:#}")),
    }
}

/// How tall a run line is.
fn run_line_height() -> f32 {
    look::control_row() + 6.0
}

#[cfg(test)]
mod marks_tests {
    use super::{Chunk, chunk_marks};

    /// The editor styles a line anew only when other marks lie on it: a
    /// mark that only changed its colour left the light on the line the
    /// agent had just changed (2026-12-24).
    #[test]
    fn a_lit_chunk_gets_a_mark_of_its_own() {
        let chunk = |key, id: &str, open, close| Chunk {
            key,
            id: id.into(),
            label: None,
            language: "r".into(),
            open,
            close,
            code: String::new(),
            was: None,
        };
        let chunks = [chunk(1, "counts", 4, 8), chunk(2, "markers", 10, 15)];
        let plain = chunk_marks(&chunks, None);
        let lit = chunk_marks(&chunks, Some("markers"));
        assert_eq!(plain.len(), 2);
        assert_eq!(lit[..2], plain[..], "the chunks keep their own marks");
        assert_eq!(lit.len(), 3);
        assert_eq!(lit[2].range, plain[1].range);
        assert_ne!(lit[2].line_style, plain[1].line_style);
        assert_eq!(chunk_marks(&chunks, Some("gone")), plain);
    }
}
